/* PDFium the way Chrome's viewer uses it: page, annotations, then form fields. A loaded page stays loaded. */
#include "engine.h"
#include "fpdf_annot.h"
#include "fpdf_formfill.h"
#include "fpdfview.h"
#include <math.h>
#include <stdlib.h>

typedef struct { FPDF_DOCUMENT doc; FPDF_FORMHANDLE form; FPDF_FORMFILLINFO info; FPDF_PAGE page; int index; FPDF_BITMAP bitmap; } Doc;

const char *engine_name(void) { return "PDFium"; }
const char *engine_version(void) { return PDFIUM_VERSION; }
int engine_wants_threads(void) { return 0; }

void engine_init(void) {
    FPDF_LIBRARY_CONFIG config = {.version = 2};
    FPDF_InitLibraryWithConfig(&config);
}

void *engine_open(const uint8_t *bytes, size_t len) {
    FPDF_DOCUMENT doc = FPDF_LoadMemDocument64(bytes, len, NULL);
    if (!doc) return NULL;
    Doc *d = calloc(1, sizeof *d);
    d->doc = doc;
    d->index = -1;
    d->info.version = 1;
    d->form = FPDFDOC_InitFormFillEnvironment(doc, &d->info);
    if (d->form) FPDF_SetFormFieldHighlightAlpha(d->form, 0);
    return d;
}

int engine_pages(void *doc) { return FPDF_GetPageCount(((Doc *)doc)->doc); }

int engine_size(void *doc, int page, double *w, double *h) {
    FS_SIZEF size;
    if (!FPDF_GetPageSizeByIndexF(((Doc *)doc)->doc, page, &size)) return 0;
    *w = size.width;
    *h = size.height;
    return 1;
}

int engine_draw(void *doc, int page, double scale, Bitmap *out) {
    Doc *d = doc;
    if (d->index != page) {
        if (d->page) {
            if (d->form) FORM_OnBeforeClosePage(d->page, d->form);
            FPDF_ClosePage(d->page);
        }
        d->page = FPDF_LoadPage(d->doc, page);
        d->index = page;
        if (d->page && d->form) FORM_OnAfterLoadPage(d->page, d->form);
    }
    if (!d->page) return 0;
    if (d->bitmap) FPDFBitmap_Destroy(d->bitmap);
    int w = ceil(FPDF_GetPageWidthF(d->page) * scale - 1e-3), h = ceil(FPDF_GetPageHeightF(d->page) * scale - 1e-3);
    if (w < 1) w = 1;
    if (h < 1) h = 1;
    d->bitmap = FPDFBitmap_Create(w, h, 0);
    if (!d->bitmap) return 0;
    FPDFBitmap_FillRect(d->bitmap, 0, 0, w, h, 0xffffffff);
    FPDF_RenderPageBitmap(d->bitmap, d->page, 0, 0, w, h, 0, FPDF_ANNOT);
    if (d->form) FPDF_FFLDraw(d->form, d->bitmap, d->page, 0, 0, w, h, 0, FPDF_ANNOT);
    *out = (Bitmap){FPDFBitmap_GetBuffer(d->bitmap), w, h, FPDFBitmap_GetStride(d->bitmap), 1};
    return 1;
}
