// Compares a fontdump listing with what FreeType makes of the same font.
//
//   cc -O2 -o ft_compare tools/ft_compare.c $(pkg-config --cflags --libs freetype2)
//   fontdump FONT INDEX > dump && ft_compare FONT INDEX dump
//
// Prints: glyphs, glyphs whose outline differs, glyphs whose advance differs, codes whose built-in
// glyph differs, largest coordinate difference (font units), then the first differing
// glyphs. FreeType runs unhinted at one pixel per font unit, so its coordinates are
// font units in 1/64 steps. It applies a skewed or
// stretched FontMatrix to the outline, so this does the same to ours. Set DIFF=GID to see both
// versions of one glyph.
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_OUTLINE_H
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char op; double v[6]; } Seg;
typedef struct { Seg *s; int n, cap; double sx, sy, x, y; int open; } Path;

static void put(Path *p, char op, const double *v, int n) {
  if (p->n == p->cap) p->s = realloc(p->s, (p->cap = p->cap * 2 + 64) * sizeof(Seg));
  Seg *s = &p->s[p->n++];
  memset(s, 0, sizeof *s);
  s->op = op;
  memcpy(s->v, v, n * sizeof(double));
  p->x = v[n - 2];
  p->y = v[n - 1];
}
static int same_pt(double a, double b, double c, double d) { return fabs(a - c) < 0.1 && fabs(b - d) < 0.1; }
// Both sides close contours their own way, so a line back to the start is dropped, and so is a
// contour or a line of no length: they paint nothing.
static void finish(Path *p) {
  if (!p->open) return;
  p->open = 0;
  Seg *l = &p->s[p->n - 1];
  if (l->op == 'L' && same_pt(l->v[0], l->v[1], p->sx, p->sy)) p->n--;
  int from = p->n;
  while (p->s[--from].op != 'M') {
    const Seg *s = &p->s[from];
    for (int k = 0; k < (s->op == 'C' ? 6 : s->op == 'Q' ? 4 : 2); k += 2)
      if (!same_pt(s->v[k], s->v[k + 1], p->sx, p->sy)) return;
  }
  p->n = from;
}
static void add(Path *p, char op, const double *v) {
  int n = op == 'C' ? 6 : op == 'Q' ? 4 : 2;
  if (op == 'M') {
    finish(p);
    put(p, 'M', v, 2);
    p->sx = v[0], p->sy = v[1], p->open = 1;
    return;
  }
  if (op == 'L' && same_pt(v[0], v[1], p->x, p->y)) return;
  put(p, op, v, n);
}
#define U(t) ((t)->x / 64.0), ((t)->y / 64.0)
static int mv(const FT_Vector *a, void *p) { double v[] = {U(a)}; add(p, 'M', v); return 0; }
static int ln(const FT_Vector *a, void *p) { double v[] = {U(a)}; add(p, 'L', v); return 0; }
static int qd(const FT_Vector *a, const FT_Vector *b, void *p) { double v[] = {U(a), U(b)}; add(p, 'Q', v); return 0; }
static int cb(const FT_Vector *a, const FT_Vector *b, const FT_Vector *c, void *p) {
  double v[] = {U(a), U(b), U(c)};
  add(p, 'C', v);
  return 0;
}

static void show(const char *who, const Path *p) {
  for (int i = 0; i < p->n; i++) {
    printf("%s %c", who, p->s[i].op);
    for (int k = 0; k < 6; k++) printf(" %.3f", p->s[i].v[k]);
    printf("\n");
  }
}

static double worst;
static int truetype;
static int differs(const Path *a, const Path *b) {
  if (a->n != b->n) return 1;
  // Unhinted, FreeType cuts CFF and Type 1 points to whole font units, so a fractional glyph can be
  // off by one. Whole-unit glyphs have to match.
  double w = 0, tolerance = 0.05;
  for (int i = 0; i < a->n; i++) {
    if (a->s[i].op != b->s[i].op) return 1;
    for (int k = 0; k < 6; k++) {
      double v = a->s[i].v[k];
      if (fabs(v - round(v)) > 0.001 && a->s[i].op != 'Q' && !truetype) tolerance = 1.01;
      w = fmax(w, fabs(v - b->s[i].v[k]));
    }
  }
  if (w > worst) worst = w;
  return w > tolerance;
}

int main(int argc, char **argv) {
  if (argc < 4) return 2;
  FT_Library lib;
  FT_Face face;
  FT_Init_FreeType(&lib);
  if (FT_New_Face(lib, argv[1], atoi(argv[2]), &face)) { printf("freetype-refuses\n"); return 0; }
  FT_Set_Pixel_Sizes(face, 0, face->units_per_EM);
  FILE *f = fopen(argv[3], "r");
  char line[4096], names[400] = "";
  Path mine = {0}, theirs = {0};
  int glyphs = 0, outline = 0, advance = 0, encoding = 0, type1 = 0, open = 0, codes = 0;
  char name[256] = "";
  double adv = 0;
  int gid = 0, failed = 0, by_cid = FT_IS_CID_KEYED(face) && !FT_IS_SFNT(face);
  int map[256];
  memset(map, -1, sizeof map);
  double m[4] = {1, 0, 0, 1};
  int more = 1;
  while (more) {
    more = fgets(line, sizeof line, f) != NULL;
    if (!more || line[0] == 'G') {
      if (open) {
        finish(&mine);
        theirs.n = theirs.open = 0;
        int ft_gid = gid;
        char ft_name[256] = "";
        // FreeType moves .notdef to the front of a Type 1 font.
        if (type1 && strcmp(name, "?") && (FT_Get_Glyph_Name(face, gid, ft_name, sizeof ft_name) || strcmp(name, ft_name)))
          ft_gid = FT_Get_Name_Index(face, name);
        // It takes CIDs, not glyph numbers, for a bare CID-keyed CFF font.
        if (by_cid) sscanf(name, "cid:%d", &ft_gid);
        int bad = FT_Load_Glyph(face, ft_gid, FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP | FT_LOAD_NO_AUTOHINT);
        if (!bad) {
          FT_Outline_Funcs fn = {mv, ln, qd, cb, 0, 0};
          FT_Outline_Decompose(&face->glyph->outline, &fn, &theirs);
          finish(&theirs);
        }
        glyphs++;
        if (getenv("DIFF") && atoi(getenv("DIFF")) == gid) show("ours", &mine), show("theirs", &theirs), printf("advance ours %f theirs %f, ft glyph %d %s, left bearing %f\n", adv, face->glyph->linearHoriAdvance / 65536.0, ft_gid, ft_name, face->glyph->metrics.horiBearingX / 64.0);
        if (!!bad != failed || (!bad && differs(&mine, &theirs))) {
          if (outline++ < 5) sprintf(names + strlen(names), " %d:%s(%d/%d%s)", gid, name, mine.n, theirs.n, bad ? " ft-fails" : failed ? " we-fail" : "");
        }
        // It leaves the FontMatrix out of the advances of some Type 1 and CFF fonts.
        double ft_adv = face->glyph->linearHoriAdvance / 65536.0, ft_scaled = ft_adv * m[0];
        double off = fmin(fabs(adv - ft_adv), truetype ? 1e9 : fabs(adv - ft_scaled));
        if (!bad && off > (adv == round(adv) ? 0.05 : 1.01)) advance++;
        for (int c = 0; c < 256; c++) if (map[c] == gid && FT_Get_Char_Index(face, c) != (unsigned)ft_gid) {
          encoding++;
          if (getenv("DIFF")) printf("code %d: ours %d, theirs %d\n", c, ft_gid, FT_Get_Char_Index(face, c));
        }
      }
      if (!more) break;
      mine.n = mine.open = 0;
      open = 1;
      double a;
      char rest[64] = "";
      sscanf(line, "G %d %lf %255s %63s", &gid, &a, name, rest);
      adv = a / 1e6 * m[0];
      failed = rest[0] == '!';
    } else if (line[0] == 'F') {
      type1 = strstr(line, "Type1") != NULL;
      truetype = strstr(line, "TrueType") != NULL;
      sscanf(line, "F %*s %*d %lf %lf %lf %lf", m, m + 1, m + 2, m + 3);
      for (int k = 0; k < 4; k++) m[k] *= face->units_per_EM / 1e12;
      codes = !truetype && !FT_IS_SFNT(face) && FT_Select_Charmap(face, FT_ENCODING_ADOBE_CUSTOM) == 0;
    } else if (line[0] == 'E') {
      int c, g;
      sscanf(line, "E %d %d", &c, &g);
      if (codes) map[c] = g;
    } else if (strchr("MLQC", line[0])) {
      double v[6] = {0};
      sscanf(line + 1, "%lf %lf %lf %lf %lf %lf", v, v + 1, v + 2, v + 3, v + 4, v + 5);
      for (int k = 0; k < 6; k += 2) {
        double x = v[k] / 1e6, y = v[k + 1] / 1e6;
        v[k] = m[0] * x + m[2] * y;
        v[k + 1] = m[1] * x + m[3] * y;
      }
      add(&mine, line[0], v);
    }
  }
  if (!type1 && !by_cid && glyphs != face->num_glyphs) printf("count(%d/%ld) ", glyphs, face->num_glyphs);
  printf("%d %d %d %d %.4f%s\n", glyphs, outline, advance, encoding, worst, names);
  return 0;
}
