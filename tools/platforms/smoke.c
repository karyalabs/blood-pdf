/* Draws every page of each PDF through the C interface, on whatever platform this is built for.
   One line per page: file, page, size, a hash of the pixels and of the text, and the best time in ms.
   smoke [-s SCALE] [-r RUNS] [-f FONT_FOLDER] [-o OUT_FOLDER] FILE.pdf ...
   Fonts a file does not carry come from FONT_FOLDER; without it their text is left out, so that hashes do not
   depend on the fonts of the machine. OUT_FOLDER gets the pixels. */
#include "pdfr.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <time.h>
#endif

#define FONT_WANTED (-8)
#define PAGE_LIMIT 8

static const char *font_folder, *out_folder;

static double now_ms(void) {
#ifdef _WIN32
    LARGE_INTEGER t, rate;
    QueryPerformanceCounter(&t);
    QueryPerformanceFrequency(&rate);
    return (double)t.QuadPart * 1e3 / (double)rate.QuadPart;
#else
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec * 1e3 + (double)t.tv_nsec / 1e6;
#endif
}

static uint64_t hash(const uint8_t *p, size_t n) {
    uint64_t h = 14695981039346656037u;
    for (size_t i = 0; i < n; i++) h = (h ^ p[i]) * 1099511628211u;
    return h;
}

static uint8_t *read_file(const char *path, size_t *len) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    rewind(f);
    uint8_t *p = malloc(n > 0 ? (size_t)n : 1);
    *len = p ? fread(p, 1, (size_t)n, f) : 0;
    fclose(f);
    return p;
}

static void supply_font(uint64_t doc, const uint8_t *data, size_t len) {
    int64_t slot = pdfr_font_wanted(doc, data, len);
    if (slot < 0) return;
    char names[1024], path[2048];
    uint8_t *font = NULL;
    size_t size = 0;
    int64_t n = pdfr_font_files((uint64_t)slot, (uint8_t *)names, sizeof names - 1);
    names[n > 0 ? n : 0] = 0;
    for (char *name = strtok(names, "|"); font_folder && name && !font; name = strtok(NULL, "|")) {
        snprintf(path, sizeof path, "%s/%s", font_folder, name);
        font = read_file(path, &size);
    }
    static const uint8_t none[1];
    pdfr_add_font(doc, data, len, (uint64_t)slot, font ? font : none, size);
    free(font);
}

static int64_t draw(uint64_t doc, const uint8_t *data, size_t len, uint64_t page, double scale, uint32_t w, uint32_t h, uint8_t *out) {
    int64_t code;
    while ((code = pdfr_render(doc, data, len, page, scale, 0, 0, w, h, out, (size_t)w * h * 4)) == FONT_WANTED) supply_font(doc, data, len);
    return code;
}

static uint64_t text_hash(uint64_t doc, const uint8_t *data, size_t len, uint64_t page) {
    uint64_t size[2] = {0, 0};
    int64_t code;
    while ((code = pdfr_text(doc, data, len, page, size, 2)) == FONT_WANTED) supply_font(doc, data, len);
    if (code < 0) return 0;
    uint8_t *text = malloc(size[0] + 1);
    uint32_t *offsets = malloc((size[1] + 1) * sizeof *offsets);
    float *boxes = malloc((size[1] * 4 + 1) * sizeof *boxes);
    code = pdfr_text_copy(doc, data, len, text, size[0], offsets, size[1], boxes, size[1] * 4);
    uint64_t h = code < 0 ? 0 : hash(text, size[0]);
    free(text), free(offsets), free(boxes);
    return h;
}

static int run(const char *path, double scale, int runs) {
    size_t len = 0;
    uint8_t *data = read_file(path, &len);
    if (!data) return fprintf(stderr, "cannot read %s\n", path), 1;
    const char *name = path;
    for (const char *p = path; *p; p++) if (*p == '/' || *p == '\\') name = p + 1;
    uint64_t doc = 0;
    static const uint8_t none[1];
    int64_t pages = pdfr_open(data, len, none, 0, &doc);
    int failed = 0;
    if (pages < 0 || !doc) printf("%s refused %lld trap %d\n", name, (long long)pages, blood_last_trap_code());
    for (int64_t i = 0; doc && i < pages && i < PAGE_LIMIT; i++) {
        double size[2] = {0, 0};
        int64_t code = pdfr_page_size(doc, data, len, (uint64_t)i, size, 2);
        uint32_t w = (uint32_t)ceil(size[0] * scale - 1e-6), h = (uint32_t)ceil(size[1] * scale - 1e-6);
        uint8_t *out = code < 0 ? NULL : malloc((size_t)w * h * 4 + 1);
        double best = 1e99;
        for (int r = 0; out && r < runs && code >= 0; r++) {
            double t = now_ms();
            code = draw(doc, data, len, (uint64_t)i, scale, w, h, out);
            t = now_ms() - t;
            if (t < best) best = t;
        }
        if (!out || code <= 0) {
            printf("%s %lld failed %lld trap %d\n", name, (long long)i + 1, (long long)code, blood_last_trap_code());
            free(out);
            if (blood_last_trap_code()) { failed = 1; break; }
            continue;
        }
        printf("%s %lld %ux%u %016llx %016llx %.2f\n", name, (long long)i + 1, w, h, (unsigned long long)hash(out, (size_t)w * h * 4),
               (unsigned long long)text_hash(doc, data, len, (uint64_t)i), best);
        if (out_folder) {
            char file[2048];
            snprintf(file, sizeof file, "%s/%s.%lld.%ux%u.rgba", out_folder, name, (long long)i + 1, w, h);
            FILE *f = fopen(file, "wb");
            if (f) fwrite(out, 4, (size_t)w * h, f), fclose(f);
        }
        free(out);
    }
    if (doc) pdfr_close(doc);
    free(data);
    fflush(stdout);
    return failed;
}

int main(int argc, char **argv) {
    double scale = 1;
    int runs = 1, i = 1, failed = 0;
    for (; i + 1 < argc && argv[i][0] == '-'; i += 2) {
        switch (argv[i][1]) {
        case 's': scale = atof(argv[i + 1]); break;
        case 'r': runs = atoi(argv[i + 1]); break;
        case 'f': font_folder = argv[i + 1]; break;
        case 'o': out_folder = argv[i + 1]; break;
        default: return fprintf(stderr, "unknown option %s\n", argv[i]), 2;
        }
    }
    if (i >= argc) return fprintf(stderr, "smoke [-s SCALE] [-r RUNS] [-f FONT_FOLDER] [-o OUT_FOLDER] FILE.pdf ...\n"), 2;
    blood_thread_enter();
    for (; i < argc; i++) failed |= run(argv[i], scale, runs);
    blood_thread_leave();
    return failed;
}
