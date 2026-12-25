/* What an engine has to offer to be measured. driver.c does all the timing, so every native engine is timed by the
 * same code. A bitmap has 4 bytes per pixel, is opaque on white, and belongs to the engine until the next call. */
#pragma once
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct { const uint8_t *data; int width, height; size_t stride; int bgr; } Bitmap;

extern const char *engine_name(void);
extern const char *engine_version(void);
/* Whether workers must be threads. The others get a process each, which every engine can do and PDFium has to. */
extern int engine_wants_threads(void);
/* Once per process, before anything else. */
extern void engine_init(void);
/* `bytes` outlive the document. Null when the file can't be opened. */
extern void *engine_open(const uint8_t *bytes, size_t len);
extern int engine_pages(void *doc);
/* Size in points as shown: cropped and rotated. Nonzero on success. */
extern int engine_size(void *doc, int page, double *width, double *height);
/* Draws the whole page at `scale` pixels per point. Nonzero on success. */
extern int engine_draw(void *doc, int page, double scale, Bitmap *out);

#ifdef __cplusplus
}
#endif
