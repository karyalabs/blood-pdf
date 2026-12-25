// Poppler's own rasterizer, Splash, set up as pdftoppm sets it up, with one output device kept for the whole document.
#include "engine.h"
#include <ErrorCodes.h>
#include <GlobalParams.h>
#include <PDFDoc.h>
#include <SplashOutputDev.h>
#include <Stream.h>
#include <cmath>
#include <poppler-config.h>
#include <splash/SplashBitmap.h>

struct Doc {
    std::unique_ptr<PDFDoc> doc;
    std::unique_ptr<SplashOutputDev> out;
};
static SplashColor white = {255, 255, 255, 255};

const char *engine_name() { return "Poppler (Splash)"; }
const char *engine_version() { return POPPLER_VERSION; }
int engine_wants_threads() { return 0; }

void engine_init() {
    globalParams = std::make_unique<GlobalParams>();
    globalParams->setErrQuiet(true);
}

void *engine_open(const uint8_t *bytes, size_t len) {
    auto stream = std::make_unique<MemStream>(reinterpret_cast<const char *>(bytes), 0, len, Object::null());
    auto doc = std::make_unique<PDFDoc>(std::move(stream));
    return doc->isOk() ? new Doc{std::move(doc), nullptr} : nullptr;
}

int engine_pages(void *doc) { return static_cast<Doc *>(doc)->doc->getNumPages(); }

int engine_size(void *doc, int page, double *w, double *h) {
    PDFDoc &d = *static_cast<Doc *>(doc)->doc;
    *w = d.getPageCropWidth(page + 1);
    *h = d.getPageCropHeight(page + 1);
    if (d.getPageRotate(page + 1) % 180) std::swap(*w, *h);
    return *w > 0 && *h > 0;
}

int engine_draw(void *doc, int page, double scale, Bitmap *out) {
    Doc &d = *static_cast<Doc *>(doc);
    if (!d.out) {
        d.out = std::make_unique<SplashOutputDev>(splashModeXBGR8, 4, white);
        d.out->setFontAntialias(true);
        d.out->setVectorAntialias(true);
        d.out->setEnableFreeType(true);
        d.out->setFreeTypeHinting(false, false);
        d.out->startDoc(d.doc.get());
    }
    double w, h;
    if (!engine_size(doc, page, &w, &h)) return 0;
    int pw = std::max(1.0, std::ceil(w * scale - 1e-3)), ph = std::max(1.0, std::ceil(h * scale - 1e-3));
    d.doc->displayPageSlice(d.out.get(), page + 1, 72 * scale, 72 * scale, 0, false, true, false, 0, 0, pw, ph);
    SplashBitmap *b = d.out->getBitmap();
    // XBGR8 lies in memory as red, green, blue, 255 in pdftoppm's reading; `check` pictures would show it if not.
    *out = {b->getDataPtr(), b->getWidth(), b->getHeight(), static_cast<size_t>(b->getRowSize()), 1};
    return 1;
}
