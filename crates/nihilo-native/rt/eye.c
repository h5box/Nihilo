/* eye.c - reads what stands on a display.
 *
 * It knows the letters that the driver writes with, and finds those among the pixels: at any place, in any
 * whole size, in any two colours, however the display is turned, each pixel of a letter where it has to be. Pictures
 * and other alphabets are nothing to it. The dot of an i looks like a full stop: where two readings cover the same
 * place, that holds which explains more. A bar that is six times as wide as high in an empty place is a minus to it, as
 * it is to people. */
#include "eye.h"

#include <stdlib.h>
#include <string.h>

/* A picture with an eighth more at its right edge, see nh_read_picture(). */
enum { WIDEST = NH_FRAME_BYTES + NH_FRAME_BYTES / 8, CORNERS = 2 * WIDEST + 2, GLYPHS = 96, LETTERS = 8192 };

typedef struct letter {
    int x, y, size, glyph, ink, spaces; /* spaces before it */
} letter;
/* Letters of one size side by side. */
typedef struct row {
    int first, count, x, y, size;
    long ink; /* pixels that they have written */
} row;

/* Nothing in here outlives a call but `seen`, which only saves work: the same pixels are the same words. */
static struct {
    uint32_t picture[NH_FRAME_BYTES]; /* as it was given */
    uint32_t pixels[WIDEST];          /* as it is held at the moment */
    /* How many pixels above and to the left of a corner differ from their left neighbour, and from the upper. The
     * picture has one corner more than pixels in each direction. */
    int32_t sideways[CORNERS], upright[CORNERS];
    bool taken[WIDEST];
    uint8_t found[WIDEST]; /* which glyph of the present size begins here; 0: none */
    uint64_t marks[GLYPHS];
    letter letters[LETTERS];
    row rows[LETTERS];
    int count, rows_used;
} E;
static struct {
    const nh_font *font;
    int width, height;
    uint32_t picture[NH_FRAME_BYTES];
    char text[NH_READ_BYTES];
} seen;

static bool dot(const uint8_t *glyph, int x, int y) {
    return !((x | y) & ~7) && (glyph[x] >> y & 1);
}
/* A pixel of a letter of this size. */
static bool ink(const nh_font *f, const uint8_t *glyph, int scale, int x, int y) {
    int column = x / scale, row = y / scale, across = x % scale, down = y % scale;
    bool own = dot(glyph, column, row);
    if (!f->smooth) {
        return own;
    }
    int side = 2 * across >= scale ? 1 : -1, end = 2 * down >= scale ? 1 : -1;
    across = side > 0 ? scale - 1 - across : across;
    down = end > 0 ? scale - 1 - down : down;
    bool corner = across + down < scale / 2 && dot(glyph, column + side, row) != own &&
                  dot(glyph, column, row + end) != own && dot(glyph, column - side, row) == own &&
                  dot(glyph, column, row - end) == own;
    return own != corner;
}

static uint32_t at(const nh_frame *f, int x, int y) {
    return E.pixels[y * f->width + x];
}
static int32_t within(const nh_frame *f, const int32_t *sums, int x, int y, int right, int bottom) {
    const int32_t *top = sums + y * (f->width + 1), *end = sums + bottom * (f->width + 1);
    return end[right] - end[x] - top[right] + top[x];
}
/* Whether all pixels of a rectangle have one colour. */
static bool plain(const nh_frame *f, int x, int y, int width, int height) {
    return within(f, E.sideways, x + 1, y, x + width, y + height) == 0 &&
           within(f, E.upright, x, y + 1, x + width, y + height) == 0;
}

static void add_up(const nh_frame *f) {
    int w = f->width, step = w + 1;
    memset(E.sideways, 0, (size_t)step * sizeof *E.sideways);
    memset(E.upright, 0, (size_t)step * sizeof *E.upright);
    for (int y = 0; y < f->height; y++) {
        int32_t *side = E.sideways + (y + 1) * step, *up = E.upright + (y + 1) * step;
        int32_t sides = 0, ups = 0;
        side[0] = up[0] = 0;
        for (int x = 0; x < w; x++) {
            sides += x && at(f, x, y) != at(f, x - 1, y);
            ups += y && at(f, x, y) != at(f, x, y - 1);
            side[x + 1] = sides + side[x + 1 - step];
            up[x + 1] = ups + up[x + 1 - step];
        }
    }
}

/* One bit for each pixel of the font: its upper left corner as large as it is here. */
static uint64_t mark_of(const nh_font *font, int glyph, int scale) {
    uint64_t mark = 0;
    for (int i = 0; i < 64; i++) {
        mark |= (uint64_t)ink(font, font->glyphs[glyph], scale, i % 8 * scale, i / 8 * scale) << i;
    }
    return mark;
}

/* Pixels that the letter that begins here has written, and which one it is; 0: none does. */
static int ink_here(const nh_frame *f, const nh_font *font, int scale, int x, int y, uint8_t *glyph) {
    int size = 8 * scale;
    uint32_t paper = at(f, x + size - 1, y);
    uint64_t mark = 0;
    for (int i = 0; i < 64; i++) {
        mark |= (uint64_t)(at(f, x + i % 8 * scale, y + i / 8 * scale) != paper) << i;
    }
    for (int g = 1; g < GLYPHS; g++) {
        if (E.marks[g] != mark) {
            continue;
        }
        bool same = true;
        int wet = 0;
        uint32_t colour = paper;
        for (int i = 0; same && i < size * size; i++) {
            uint32_t p = at(f, x + i % size, y + i / size);
            if (ink(font, font->glyphs[g], scale, i % size, i / size)) {
                colour = wet++ ? colour : p;
                same = p == colour && p != paper;
            } else {
                same = p == paper;
            }
        }
        /* An area below something else has an upper edge; that is no underscore. */
        int low = (y + size) * f->width + x;
        bool edge = plain(f, x, y + size - 1, size, 1) && y + size < f->height && E.pixels[low] == colour &&
                    plain(f, x, y + size, size, 1);
        if (same && wet && !(edge && at(f, x, y + size - 1) == colour)) {
            *glyph = (uint8_t)g;
            return wet;
        }
    }
    return 0;
}

/* All letters of one size, also those that something else explains better, in rows: from one to the next lie
 * only empty places. */
static void find(const nh_frame *f, const nh_font *font, int scale, int right) {
    static int32_t wet[WIDEST];
    int w = f->width, h = f->height, size = 8 * scale;
    memset(E.found, 0, (size_t)w * (size_t)h);
    for (int g = 0; g < GLYPHS; g++) {
        E.marks[g] = mark_of(font, g, scale);
    }
    for (int y = 0; y + size <= h; y++) {
        for (int x = 0; x + size <= right; x++) {
            /* The last column of a letter is empty but for its foot. */
            if (plain(f, x + size - scale, y, scale, size - scale) && !plain(f, x, y, size, size)) {
                wet[y * w + x] = ink_here(f, font, scale, x, y, &E.found[y * w + x]);
            }
        }
    }
    for (int i = 0; i < w * h; i++) {
        if (!E.found[i] || E.count == LETTERS) {
            continue;
        }
        row r = {E.count, 0, i % w, i / w, size, 0};
        for (int x = r.x, spaces = 0; x + size <= right && E.count < LETTERS; x += size) {
            int here = r.y * w + x;
            if (E.found[here]) {
                E.letters[E.count++] = (letter){x, r.y, size, E.found[here], wet[here], spaces};
                r.ink += wet[here];
                r.count++;
                E.found[here] = 0;
                spaces = 0;
            } else if (plain(f, x, r.y, size, size)) {
                spaces++;
            } else {
                break;
            }
        }
        E.rows[E.rows_used++] = r;
    }
}

static int most_ink_first(const void *a, const void *b) {
    const row *p = a, *q = b;
    if (p->ink != q->ink) {
        return p->ink > q->ink ? -1 : 1;
    }
    return p->first < q->first ? -1 : 1;
}
static int top_first(const void *a, const void *b) {
    const row *p = a, *q = b;
    if (p->y != q->y) {
        return p->y < q->y ? -1 : 1;
    }
    return p->x != q->x ? (p->x < q->x ? -1 : 1) : p->first < q->first ? -1 : 1;
}

/* Whether nothing better covers this letter, which then has its place. */
static bool take(const nh_frame *f, const letter *l) {
    for (int y = l->y; y < l->y + l->size; y++) {
        if (memchr(E.taken + y * f->width + l->x, true, (size_t)l->size)) {
            return false;
        }
    }
    for (int y = l->y; y < l->y + l->size; y++) {
        memset(E.taken + y * f->width + l->x, true, (size_t)l->size);
    }
    return true;
}

/* What is left of the rows, each a line; a letter that lost its place cuts its row in two. */
static int settle(const nh_frame *f, row *lines) {
    int count = 0;
    for (int i = 0; i < E.rows_used; i++) {
        row r = E.rows[i], *open = NULL;
        for (int k = r.first; k < r.first + r.count; k++) {
            const letter *l = &E.letters[k];
            if (!take(f, l)) {
                open = NULL;
                continue;
            }
            if (!open) {
                open = &lines[count++];
                *open = (row){k, 0, l->x, l->y, l->size, 0};
            }
            open->count++;
            open->ink += l->ink;
        }
    }
    return count;
}

static size_t write_line(const row *l, char *out, size_t room) {
    size_t used = 0;
    for (int i = 0; i < l->count; i++) {
        const letter *c = &E.letters[l->first + i];
        size_t spaces = i ? (size_t)c->spaces : 0;
        /* A degree sign takes two bytes. */
        if (used + spaces + 2 > room) {
            break;
        }
        memset(out + used, ' ', spaces);
        used += spaces;
        if (c->glyph == GLYPHS - 1) {
            memcpy(out + used, "\xc2\xb0", 2);
            used += 2;
        } else {
            out[used++] = (char)(' ' + c->glyph);
        }
    }
    return used;
}

/* Where the picture has what is at x and y after so many quarter turns. */
static int place(int w, int h, int turns, int x, int y) {
    switch (turns) {
    case 0:
        return y * w + x;
    case 1:
        return (h - 1 - x) * w + y;
    case 2:
        return (h - 1 - y) * w + w - 1 - x;
    default:
        return x * w + w - 1 - y;
    }
}

/* What stands there when the display is held like this, and how many pixels that explains. */
static long read_turned(const nh_font *font, int width, int height, int turns, char *text) {
    static row lines[LETTERS];
    int w = turns % 2 ? height : width, h = turns % 2 ? width : height, largest = (w < h ? w : h) / 8;
    /* Of the last letter in a line the edge may cut off some of the empty column. The pixels at the edge go on
     * behind it for as long as that can be. */
    int more = largest ? largest - 1 : 0, count = 0;
    for (int y = 0; y < h; y++) {
        for (int x = 0; x < w + more; x++) {
            E.pixels[count++] = E.picture[place(width, height, turns, x < w ? x : w - 1, y)];
        }
    }
    w += more;
    const nh_frame held = {.width = (uint16_t)w, .height = (uint16_t)h}, *f = &held;
    add_up(f);
    memset(E.taken, 0, (size_t)count);
    E.count = E.rows_used = 0;
    for (int scale = largest; scale > 0; scale--) {
        find(f, font, scale, w - (largest - scale));
    }
    qsort(E.rows, (size_t)E.rows_used, sizeof *E.rows, most_ink_first);
    int left = settle(f, lines);
    qsort(lines, (size_t)left, sizeof *lines, top_first);
    size_t length = 0;
    long ink = 0;
    for (int i = 0; i < left && length + 2 < NH_READ_BYTES; i++) {
        if (length) {
            text[length++] = '\n';
        }
        length += write_line(&lines[i], text + length, NH_READ_BYTES - length - 1);
        ink += lines[i].ink;
    }
    text[length] = 0;
    return ink;
}

const char *nh_read_picture(const nh_frame *f, const nh_font *font) {
    static char text[NH_READ_BYTES];
    int count = f->width * f->height;
    for (int i = 0; i < count; i++) {
        const uint8_t *p = f->pixels + (f->rgb ? 3 * i : i);
        E.picture[i] = f->rgb ? (uint32_t)(p[0] << 16 | p[1] << 8 | p[2]) : p[0];
    }
    size_t bytes = (size_t)count * sizeof *E.picture;
    if (seen.font == font && seen.width == f->width && seen.height == f->height &&
        !memcmp(seen.picture, E.picture, bytes)) {
        return seen.text;
    }
    seen.font = font;
    seen.width = f->width;
    seen.height = f->height;
    memcpy(seen.picture, E.picture, bytes);
    /* A display may lie on its side in its device, or stand on its head. If it is as good either way it stands
     * as its datasheet has it. */
    long best = -1;
    for (int turns = 0; turns < 4; turns++) {
        long ink = read_turned(font, f->width, f->height, turns, text);
        if (ink > best) {
            best = ink;
            memcpy(seen.text, text, sizeof text);
        }
    }
    return seen.text;
}
