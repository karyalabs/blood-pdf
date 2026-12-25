/* Poppler drawing through Cairo, as Evince and other GNOME programs use it. */
#include "engine.h"
#include <cairo.h>
#include <math.h>
#include <poppler.h>

typedef struct { PopplerDocument *doc; PopplerPage *page; int index; cairo_surface_t *surface; } Doc;

const char *engine_name(void) { return "Poppler (Cairo)"; }
const char *engine_version(void) { return poppler_get_version(); }
int engine_wants_threads(void) { return 0; }
static void quiet(const gchar *d, GLogLevelFlags l, const gchar *m, gpointer u) {}
void engine_init(void) { g_log_set_default_handler(quiet, NULL); }

void *engine_open(const uint8_t *bytes, size_t len) {
    GBytes *data = g_bytes_new_static(bytes, len);
    PopplerDocument *doc = poppler_document_new_from_bytes(data, NULL, NULL);
    g_bytes_unref(data);
    if (!doc) return NULL;
    Doc *d = g_new0(Doc, 1);
    d->doc = doc;
    d->index = -1;
    return d;
}

int engine_pages(void *doc) { return poppler_document_get_n_pages(((Doc *)doc)->doc); }

static int load(Doc *d, int page) {
    if (d->index != page) {
        g_clear_object(&d->page);
        d->page = poppler_document_get_page(d->doc, page);
        d->index = page;
    }
    return d->page != NULL;
}

int engine_size(void *doc, int page, double *w, double *h) {
    if (!load(doc, page)) return 0;
    poppler_page_get_size(((Doc *)doc)->page, w, h);
    return *w > 0 && *h > 0;
}

int engine_draw(void *doc, int page, double scale, Bitmap *out) {
    Doc *d = doc;
    double w, h;
    if (!engine_size(doc, page, &w, &h)) return 0;
    if (d->surface) cairo_surface_destroy(d->surface);
    d->surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, fmax(1, ceil(w * scale - 1e-3)), fmax(1, ceil(h * scale - 1e-3)));
    cairo_t *cr = cairo_create(d->surface);
    cairo_set_source_rgb(cr, 1, 1, 1);
    cairo_paint(cr);
    cairo_scale(cr, scale, scale);
    poppler_page_render(d->page, cr);
    int ok = cairo_status(cr) == CAIRO_STATUS_SUCCESS;
    cairo_destroy(cr);
    cairo_surface_flush(d->surface);
    *out = (Bitmap){cairo_image_surface_get_data(d->surface), cairo_image_surface_get_width(d->surface),
                    cairo_image_surface_get_height(d->surface), cairo_image_surface_get_stride(d->surface), 1};
    return ok;
}
