/* Apple's engine. Built twice: with PDFKIT through PDFKit's PDFPage, which also draws annotations and form fields, and
 * without it straight through CoreGraphics, which draws the page's content alone. Color goes to sRGB, the pixels are
 * the BGRA that CoreGraphics is fastest with, and text is smoothed in gray, as everyone else's. */
#include "engine.h"
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#include <math.h>
#include <stdlib.h>
#ifdef PDFKIT
#import <PDFKit/PDFKit.h>
#endif

typedef struct { void *doc; CGContextRef context; } Doc;

#ifdef PDFKIT
const char *engine_name(void) { return "Apple PDFKit"; }
#else
const char *engine_name(void) { return "Apple CoreGraphics"; }
#endif

const char *engine_version(void) {
    static char text[128];
    @autoreleasepool {
        strlcpy(text, NSProcessInfo.processInfo.operatingSystemVersionString.UTF8String, sizeof text);
    }
    return text;
}

/* Apple's frameworks don't work in a forked process. */
int engine_wants_threads(void) { return 1; }
void engine_init(void) {}

void *engine_open(const uint8_t *bytes, size_t len) {
    Doc *d = calloc(1, sizeof *d);
    @autoreleasepool {
#ifdef PDFKIT
        NSData *data = [NSData dataWithBytesNoCopy:(void *)bytes length:len freeWhenDone:NO];
        PDFDocument *doc = [[PDFDocument alloc] initWithData:data];
        if (!doc || (doc.isLocked && ![doc unlockWithPassword:@""])) return NULL;
        d->doc = (__bridge_retained void *)doc;
#else
        CGDataProviderRef data = CGDataProviderCreateWithData(NULL, bytes, len, NULL);
        CGPDFDocumentRef doc = CGPDFDocumentCreateWithProvider(data);
        CGDataProviderRelease(data);
        if (!doc || (!CGPDFDocumentIsUnlocked(doc) && !CGPDFDocumentUnlockWithPassword(doc, ""))) return NULL;
        d->doc = doc;
#endif
    }
    return d;
}

#ifdef PDFKIT
static PDFPage *page_of(Doc *d, int page) { return [(__bridge PDFDocument *)d->doc pageAtIndex:page]; }
#endif

int engine_pages(void *doc) {
#ifdef PDFKIT
    return (int)((__bridge PDFDocument *)((Doc *)doc)->doc).pageCount;
#else
    return (int)CGPDFDocumentGetNumberOfPages(((Doc *)doc)->doc);
#endif
}

/* The crop box and the page's turn, 0 to 3 quarters clockwise. */
static int box_of(Doc *d, int page, CGRect *box, int *turn) {
#ifdef PDFKIT
    PDFPage *p = page_of(d, page);
    if (!p) return 0;
    *box = [p boundsForBox:kPDFDisplayBoxCropBox];
    int angle = (int)p.rotation;
#else
    CGPDFPageRef p = CGPDFDocumentGetPage(d->doc, page + 1);
    if (!p) return 0;
    *box = CGRectIntersection(CGPDFPageGetBoxRect(p, kCGPDFCropBox), CGPDFPageGetBoxRect(p, kCGPDFMediaBox));
    int angle = CGPDFPageGetRotationAngle(p);
#endif
    *turn = ((angle / 90) % 4 + 4) % 4;
    return box->size.width > 0 && box->size.height > 0;
}

int engine_size(void *doc, int page, double *w, double *h) {
    CGRect box;
    int turn;
    @autoreleasepool {
        if (!box_of(doc, page, &box, &turn)) return 0;
    }
    *w = turn % 2 ? box.size.height : box.size.width;
    *h = turn % 2 ? box.size.width : box.size.height;
    return 1;
}

int engine_draw(void *doc, int page, double scale, Bitmap *out) {
    Doc *d = doc;
    CGRect box;
    int turn;
    double w, h;
    if (!engine_size(doc, page, &w, &h)) return 0;
    @autoreleasepool {
        box_of(d, page, &box, &turn);
        size_t pw = fmax(1, ceil(w * scale - 1e-3)), ph = fmax(1, ceil(h * scale - 1e-3));
        if (d->context) CGContextRelease(d->context);
        CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef c = d->context = CGBitmapContextCreate(NULL, pw, ph, 8, 0, srgb, (uint32_t)kCGImageAlphaPremultipliedFirst | (uint32_t)kCGBitmapByteOrder32Little);
        CGColorSpaceRelease(srgb);
        if (!c) return 0;
        CGContextSetRGBFillColor(c, 1, 1, 1, 1);
        CGContextFillRect(c, CGRectMake(0, 0, pw, ph));
        CGContextSetShouldSmoothFonts(c, false);
        /* Row 0 is the top one; the page hangs from it. */
        CGContextTranslateCTM(c, 0, ph - h * scale);
        CGContextScaleCTM(c, scale, scale);
#ifdef PDFKIT
        [page_of(d, page) drawWithBox:kPDFDisplayBoxCropBox toContext:c];
#else
        if (turn == 1) CGContextConcatCTM(c, CGAffineTransformMake(0, -1, 1, 0, 0, h));
        if (turn == 2) CGContextConcatCTM(c, CGAffineTransformMake(-1, 0, 0, -1, w, h));
        if (turn == 3) CGContextConcatCTM(c, CGAffineTransformMake(0, 1, -1, 0, w, 0));
        CGContextTranslateCTM(c, -box.origin.x, -box.origin.y);
        CGContextClipToRect(c, box);
        CGContextDrawPDFPage(c, CGPDFDocumentGetPage(d->doc, page + 1));
#endif
        CGContextFlush(c);
        *out = (Bitmap){CGBitmapContextGetData(c), (int)pw, (int)ph, CGBitmapContextGetBytesPerRow(c), 1};
    }
    return 1;
}
