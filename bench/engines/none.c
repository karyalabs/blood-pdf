/* Draws nothing. Its size and memory are what the driver itself takes. */
#include "engine.h"
const char *engine_name(void) { return "none"; }
const char *engine_version(void) { return "0"; }
int engine_wants_threads(void) { return 0; }
void engine_init(void) {}
void *engine_open(const uint8_t *b, size_t n) { return (void *)b; }
int engine_pages(void *d) { return 1; }
int engine_size(void *d, int p, double *w, double *h) { *w = *h = 1; return 1; }
int engine_draw(void *d, int p, double s, Bitmap *out) {
    static uint8_t px[4];
    *out = (Bitmap){px, 1, 1, 4, 0};
    return 1;
}
