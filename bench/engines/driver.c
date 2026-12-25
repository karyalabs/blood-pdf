/* Times one engine on one file, in a process of its own, and prints a line of JSON.
 *
 *   driver page FILE SCALE REDRAWS          open, first draw and redraws of page 1
 *   driver warm FILE SCALE OTHER            open and first draw, after drawing OTHER three times
 *   driver doc FILE SCALE WORKERS PAGES     open and draw the first PAGES pages once each
 *   driver check FILE SCALE PAGES DIR       write pages (1,5,9) as DIR/N.ppm; not timed
 *
 *   driver worker FILE SCALE PAGES SHARED   one worker of `doc` on a Mac
 *
 * The file is read into memory first, so no disk is timed. Bitmaps are hashed outside the timed part; the runner
 * compares the hash of page 1 with that of the checked picture, so what was timed is what was checked. */
#include "engine.h"
#include <fcntl.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#ifdef __APPLE__
#include <libproc.h>
#endif

/* Apple's frameworks, which PDFium uses for fonts on a Mac, don't work in a process that was forked and not started anew. */
#ifdef __APPLE__
#define EXEC_WORKERS
#endif

/* A page past this many pixels is drawn smaller, the same for everyone. */
#define MAX_PIXELS 24e6
#ifndef MAP_ANONYMOUS
#define MAP_ANONYMOUS MAP_ANON
#endif

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static double cpu_of(int who) {
    struct rusage r;
    getrusage(who, &r);
    return (r.ru_utime.tv_sec + r.ru_stime.tv_sec) * 1e3 + (r.ru_utime.tv_usec + r.ru_stime.tv_usec) / 1e3;
}

/* The most memory this process has used so far, in KB. */
static long peak_kb(void) {
#ifdef __APPLE__
    struct rusage_info_v4 info;
    if (proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&info) == 0) return info.ri_lifetime_max_phys_footprint / 1024;
    return -1;
#else
    /* Not getrusage's: that one remembers the process that started this one. */
    char line[256];
    long kb = -1;
    FILE *f = fopen("/proc/self/status", "r");
    while (f && fgets(line, sizeof line, f)) sscanf(line, "VmHWM: %ld", &kb);
    if (f) fclose(f);
    return kb;
#endif
}

static uint8_t *read_file(const char *path, size_t *len) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END);
    *len = ftell(f);
    rewind(f);
    uint8_t *bytes = malloc(*len + 1);
    if (fread(bytes, 1, *len, f) != *len) return NULL;
    fclose(f);
    return bytes;
}

static uint64_t hash(const Bitmap *b) {
    uint64_t h = 14695981039346656037ull;
    for (int y = 0; y < b->height; y++) {
        const uint8_t *row = b->data + y * b->stride;
        for (int x = 0; x < b->width; x++) {
            uint32_t p;
            memcpy(&p, row + x * 4, 4);
            /* The fourth byte is alpha or padding. */
            h = (h ^ (p & 0x00ffffffu)) * 1099511628211ull;
        }
    }
    return h;
}

static double scale_for(void *doc, int page, double scale) {
    double w, h;
    if (!engine_size(doc, page, &w, &h)) return 0;
    double pixels = w * h * scale * scale;
    return pixels > MAX_PIXELS ? scale * sqrt(MAX_PIXELS / pixels) : scale;
}

static int fail(const char *why) {
    printf("{\"ok\":false,\"why\":\"%s\"}\n", why);
    return 0;
}

static int time_page(const uint8_t *bytes, size_t len, double scale, int redraws) {
    double t0 = now();
    engine_init();
    double t1 = now(), cpu1 = cpu_of(RUSAGE_SELF);
    long before = peak_kb();
    void *doc = engine_open(bytes, len);
    int pages = doc ? engine_pages(doc) : 0;
    double s = pages > 0 ? scale_for(doc, 0, scale) : 0;
    double t2 = now();
    if (!doc || pages <= 0) return fail("open");
    if (s <= 0) return fail("size");
    Bitmap b = {0};
    int ok = engine_draw(doc, 0, s, &b);
    double t3 = now(), cpu3 = cpu_of(RUSAGE_SELF);
    long after = peak_kb();
    if (!ok) return fail("draw");
    uint64_t first = hash(&b);
    printf("{\"ok\":true,\"pages\":%d,\"width\":%d,\"height\":%d,\"init\":%.4f,\"open\":%.4f,\"first\":%.4f,\"cpu\":%.4f,"
           "\"base_kb\":%ld,\"peak_kb\":%ld,\"hash\":\"%016llx\",\"redraws\":[",
           pages, b.width, b.height, t1 - t0, t2 - t1, t3 - t2, cpu3 - cpu1, before, after, (unsigned long long)first);
    int same = 1;
    for (int i = 0; i < redraws; i++) {
        double start = now();
        ok = engine_draw(doc, 0, s, &b);
        double took = now() - start;
        if (!ok) break;
        same &= hash(&b) == first;
        printf("%s%.4f", i ? "," : "", took);
    }
    printf("],\"redraws_same\":%s}\n", same ? "true" : "false");
    return 0;
}

/* What a program that has been running for a while sees: the engine is loaded, and has drawn another file. */
static int time_warm(const uint8_t *bytes, size_t len, double scale, const char *other) {
    size_t other_len;
    uint8_t *other_bytes = read_file(other, &other_len);
    Bitmap b = {0};
    engine_init();
    for (int i = 0; other_bytes && i < 3; i++) {
        void *doc = engine_open(other_bytes, other_len);
        if (!doc || engine_pages(doc) <= 0 || !engine_draw(doc, 0, scale_for(doc, 0, scale), &b)) return fail("warm-up");
    }
    if (!other_bytes) return fail("read");
    double start = now();
    void *doc = engine_open(bytes, len);
    double s = doc && engine_pages(doc) > 0 ? scale_for(doc, 0, scale) : 0;
    double opened = now();
    if (s <= 0) return fail("open");
    int ok = engine_draw(doc, 0, s, &b);
    double drawn = now();
    if (!ok) return fail("draw");
    printf("{\"ok\":true,\"open\":%.4f,\"first\":%.4f,\"hash\":\"%016llx\"}\n", opened - start, drawn - opened, (unsigned long long)hash(&b));
    return 0;
}

typedef struct { atomic_int next, drawn, failed, pages; atomic_long peak; atomic_int opened; } Shared;
typedef struct { const uint8_t *bytes; size_t len; double scale; int limit; Shared *shared; } Job;

static void *work(void *arg) {
    Job *job = arg;
    Shared *sh = job->shared;
    void *doc = engine_open(job->bytes, job->len);
    int pages = doc ? engine_pages(doc) : 0;
    if (pages <= 0) return NULL;
    if (pages > job->limit) pages = job->limit;
    atomic_store(&sh->pages, pages);
    atomic_fetch_add(&sh->opened, 1);
    for (int i; (i = atomic_fetch_add(&sh->next, 1)) < pages;) {
        double s = scale_for(doc, i, job->scale);
        Bitmap b;
        int ok = s > 0 && engine_draw(doc, i, s, &b);
        atomic_fetch_add(ok ? &sh->drawn : &sh->failed, 1);
    }
    return NULL;
}

/* What the workers share is in a file on a Mac, and in memory alone elsewhere. */
static Shared *shared_file(const char *path) {
    int fd = open(path, O_RDWR);
    if (fd < 0 || ftruncate(fd, sizeof(Shared))) return NULL;
    Shared *sh = mmap(NULL, sizeof *sh, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    return sh == MAP_FAILED ? NULL : sh;
}

static int time_doc(char **argv, const uint8_t *bytes, size_t len, double scale, int workers, int limit) {
#ifdef EXEC_WORKERS
    char path[] = "/tmp/bench-XXXXXX";
    close(mkstemp(path));
    Shared *sh = shared_file(path);
    if (!sh) return fail("shared memory");
#else
    Shared *sh = mmap(NULL, sizeof *sh, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
#endif
    Job job = {bytes, len, scale, limit, sh};
    int threads = engine_wants_threads(), died = 0;
    double start = now(), cpu = cpu_of(RUSAGE_SELF) + cpu_of(RUSAGE_CHILDREN);
    /* A process loads the engine for itself, and that counts. */
    if (threads || workers == 1) engine_init();
    if (workers == 1) {
        work(&job);
        atomic_fetch_add(&sh->peak, peak_kb());
    } else if (threads) {
        pthread_t t[64];
        pthread_attr_t attr;
        pthread_attr_init(&attr);
        pthread_attr_setstacksize(&attr, 8 << 20);
        for (int i = 0; i < workers; i++) pthread_create(&t[i], &attr, work, &job);
        for (int i = 0; i < workers; i++) pthread_join(t[i], NULL);
        atomic_fetch_add(&sh->peak, peak_kb());
    } else {
        for (int i = 0; i < workers; i++) {
            if (fork() == 0) {
#ifdef EXEC_WORKERS
                execl(argv[0], argv[0], "worker", argv[2], argv[3], argv[5], path, NULL);
                _exit(1);
#endif
                engine_init();
                work(&job);
                atomic_fetch_add(&sh->peak, peak_kb());
                _exit(0);
            }
        }
        for (int i = 0, status; i < workers; i++) {
            wait(&status);
            died += status != 0;
        }
    }
    double took = now() - start;
#ifdef EXEC_WORKERS
    unlink(path);
#endif
    cpu = cpu_of(RUSAGE_SELF) + cpu_of(RUSAGE_CHILDREN) - cpu;
    if (!atomic_load(&sh->opened)) return fail("open");
    printf("{\"ok\":true,\"pages\":%d,\"drawn\":%d,\"failed\":%d,\"died\":%d,\"workers\":%d,\"ms\":%.4f,\"cpu\":%.4f,\"peak_kb\":%ld}\n",
           atomic_load(&sh->pages), atomic_load(&sh->drawn), atomic_load(&sh->failed), died, workers, took, cpu, atomic_load(&sh->peak));
    return 0;
}

static int worker(const uint8_t *bytes, size_t len, double scale, int limit, const char *path) {
    Shared *sh = shared_file(path);
    if (!sh) return 1;
    engine_init();
    work(&(Job){bytes, len, scale, limit, sh});
    atomic_fetch_add(&sh->peak, peak_kb());
    return 0;
}

static int check(const uint8_t *bytes, size_t len, double scale, const char *list, const char *dir) {
    engine_init();
    void *doc = engine_open(bytes, len);
    int pages = doc ? engine_pages(doc) : 0;
    if (pages <= 0) return fail("open");
    printf("{\"ok\":true,\"pages\":%d,\"drawn\":{", pages);
    int comma = 0;
    for (const char *p = list; *p;) {
        int page = strtol(p, (char **)&p, 10);
        if (*p == ',') p++;
        if (page < 1 || page > pages) continue;
        double s = scale_for(doc, page - 1, scale);
        Bitmap b;
        if (s <= 0 || !engine_draw(doc, page - 1, s, &b)) continue;
        char path[4096];
        snprintf(path, sizeof path, "%s/%d.ppm", dir, page);
        FILE *f = fopen(path, "wb");
        if (!f) return fail("write");
        fprintf(f, "P6\n%d %d\n255\n", b.width, b.height);
        uint8_t *row = malloc(b.width * 3);
        for (int y = 0; y < b.height; y++) {
            const uint8_t *in = b.data + y * b.stride;
            for (int x = 0; x < b.width; x++) {
                row[x * 3] = in[x * 4 + (b.bgr ? 2 : 0)];
                row[x * 3 + 1] = in[x * 4 + 1];
                row[x * 3 + 2] = in[x * 4 + (b.bgr ? 0 : 2)];
            }
            fwrite(row, 3, b.width, f);
        }
        free(row);
        fclose(f);
        printf("%s\"%d\":\"%016llx\"", comma++ ? "," : "", page, (unsigned long long)hash(&b));
        fflush(stdout);
    }
    printf("}}\n");
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "version")) {
        printf("%s %s\n", engine_name(), engine_version());
        return 0;
    }
    if (argc < 5) return fprintf(stderr, "see the top of driver.c\n"), 2;
    size_t len;
    uint8_t *bytes = read_file(argv[2], &len);
    if (!bytes) return fail("read");
    double scale = atof(argv[3]);
    /* Leaving without cleaning up keeps an engine's teardown out of the results. */
    int code = 2;
    if (!strcmp(argv[1], "page")) code = time_page(bytes, len, scale, atoi(argv[4]));
    if (!strcmp(argv[1], "warm")) code = time_warm(bytes, len, scale, argv[4]);
    if (!strcmp(argv[1], "doc") && argc > 5) code = time_doc(argv, bytes, len, scale, atoi(argv[4]), atoi(argv[5]));
    if (!strcmp(argv[1], "check") && argc > 5) code = check(bytes, len, scale, argv[4], argv[5]);
    if (!strcmp(argv[1], "worker") && argc > 5) code = worker(bytes, len, scale, atoi(argv[4]), argv[5]);
    fflush(stdout);
    _exit(code);
}
