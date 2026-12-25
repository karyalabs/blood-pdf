/* MuPDF as mutool draw uses it: 8 bits of anti-aliasing, ICC colors, the default 256 MB store. A page that is drawn
 * again goes through a display list, as mupdf-gl does; making it falls on the first redraw, not on the first draw. */
#include "engine.h"
#include <mupdf/fitz.h>
#include <math.h>

typedef struct { fz_document *doc; fz_page *page; int index; fz_display_list *list; fz_pixmap *pix; } Doc;
static fz_context *ctx;

const char *engine_name(void) { return "MuPDF"; }
const char *engine_version(void) { return FZ_VERSION; }
int engine_wants_threads(void) { return 0; }

static void quiet(void *user, const char *message) {}

void engine_init(void) {
    ctx = fz_new_context(NULL, NULL, FZ_STORE_DEFAULT);
    fz_set_warning_callback(ctx, quiet, NULL);
    fz_set_error_callback(ctx, quiet, NULL);
    fz_register_document_handlers(ctx);
}

void *engine_open(const uint8_t *bytes, size_t len) {
    Doc *d = calloc(1, sizeof *d);
    d->index = -1;
    fz_try(ctx) {
        fz_buffer *buffer = fz_new_buffer_from_shared_data(ctx, bytes, len);
        d->doc = fz_open_document_with_buffer(ctx, "application/pdf", buffer);
        fz_drop_buffer(ctx, buffer);
        if (fz_needs_password(ctx, d->doc) && !fz_authenticate_password(ctx, d->doc, "")) fz_throw(ctx, FZ_ERROR_ARGUMENT, "locked");
    }
    fz_catch(ctx) { fz_report_error(ctx); return NULL; }
    return d;
}

int engine_pages(void *doc) {
    int n = 0;
    fz_try(ctx) n = fz_count_pages(ctx, ((Doc *)doc)->doc);
    fz_catch(ctx) { fz_report_error(ctx); return 0; }
    return n;
}

static int load(Doc *d, int page) {
    if (d->index == page) return d->page != NULL;
    fz_drop_display_list(ctx, d->list);
    fz_drop_page(ctx, d->page);
    d->list = NULL;
    d->page = NULL;
    d->index = page;
    fz_try(ctx) d->page = fz_load_page(ctx, d->doc, page);
    fz_catch(ctx) { fz_report_error(ctx); return 0; }
    return 1;
}

int engine_size(void *doc, int page, double *w, double *h) {
    Doc *d = doc;
    if (!load(d, page)) return 0;
    fz_rect r = fz_empty_rect;
    fz_try(ctx) r = fz_bound_page(ctx, d->page);
    fz_catch(ctx) { fz_report_error(ctx); return 0; }
    *w = r.x1 - r.x0;
    *h = r.y1 - r.y0;
    return 1;
}

int engine_draw(void *doc, int page, double scale, Bitmap *out) {
    Doc *d = doc;
    int again = d->index == page && d->pix;
    if (!load(d, page)) return 0;
    fz_device *dev = NULL;
    int ok = 1;
    fz_drop_pixmap(ctx, d->pix);
    d->pix = NULL;
    fz_var(dev);
    fz_try(ctx) {
        fz_rect r = fz_bound_page(ctx, d->page);
        fz_matrix m = fz_pre_translate(fz_scale(scale, scale), -r.x0, -r.y0);
        fz_irect box = {0, 0, fz_maxi(1, ceil((r.x1 - r.x0) * scale - 1e-3)), fz_maxi(1, ceil((r.y1 - r.y0) * scale - 1e-3))};
        d->pix = fz_new_pixmap_with_bbox(ctx, fz_device_bgr(ctx), box, NULL, 1);
        fz_clear_pixmap_with_value(ctx, d->pix, 255);
        if (again && !d->list) d->list = fz_new_display_list_from_page(ctx, d->page);
        dev = fz_new_draw_device(ctx, fz_identity, d->pix);
        if (d->list) fz_run_display_list(ctx, d->list, dev, m, fz_infinite_rect, NULL);
        else fz_run_page(ctx, d->page, dev, m, NULL);
        fz_close_device(ctx, dev);
    }
    fz_always(ctx) fz_drop_device(ctx, dev);
    fz_catch(ctx) { fz_report_error(ctx); ok = 0; }
    if (ok) *out = (Bitmap){fz_pixmap_samples(ctx, d->pix), fz_pixmap_width(ctx, d->pix), fz_pixmap_height(ctx, d->pix), fz_pixmap_stride(ctx, d->pix), 1};
    return ok;
}
