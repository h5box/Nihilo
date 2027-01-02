#include "letters.h"

#include "letters_data.h"

#define ROW_PIXELS 400
#define FINE 16    /* parts of a pixel */
#define BETWEEN 13 /* hundredths of a capital on each side of a letter, beside half of the pen */

typedef struct letter {
    uint8_t shape;
    int8_t mark; /* or -1 */
    bool tall;   /* the mark goes up */
} letter;

static uint32_t next(const char **at, const char *end) {
    uint8_t c = (uint8_t) * (*at)++;
    if (c < 0xc0)
        return c;
    int more = c >= 0xf0 ? 3 : c >= 0xe0 ? 2 : 1;
    uint32_t code = c & (0x3f >> more);
    for (; more && *at < end && ((uint8_t) * *at & 0xc0) == 0x80; more--)
        code = code << 6 | ((uint8_t) * (*at)++ & 0x3f);
    return code;
}

static letter find(uint32_t code) {
    if (code >= 0x20 && code < 0x7f)
        return (letter){(uint8_t)(code - 0x20), -1, false};
    for (unsigned i = 0; i < sizeof OWN / sizeof *OWN; i++)
        if (OWN[i] == code)
            return (letter){(uint8_t)(OWN_FIRST + i), -1, false};
    for (unsigned i = 0; i < sizeof MARKED / sizeof *MARKED; i++)
        if (MARKED[i].code == code)
            return (letter){(uint8_t)(MARKED[i].letter - 0x20), (int8_t)MARKED[i].mark,
                            MARKED[i].letter < 'a' && MARKED[i].mark < MARK_LOW};
    return (letter){'#' - 0x20, -1, false};
}

/* Of a letter with what is beside it, in hundredths of the height of its way. */
static int advance(letter l, int pen) {
    return WIDTHS[l.shape] + 2 * BETWEEN + pen / 2;
}

/* The way of a capital is as much lower than the capital as the pen is wide. */
static int32_t way_height(lettering how) {
    return (int32_t)how.size * FINE * (100 - how.pen) / 100;
}

/* A hundredth of a height, in 65536ths: a small core divides in software, and that only once for a line. */
static int32_t hundredth(int32_t height) {
    return (height * 65536 + 50) / 100;
}

static int32_t scaled(int32_t scale, int32_t hundredths) {
    return (scale * hundredths + 32768) >> 16;
}

/* Pixels of letters whose advances make up so many hundredths. */
static int pixels(int32_t scale, int32_t sum) {
    return sum ? (int)((scaled(scale, sum - 2 * BETWEEN) + FINE - 1) / FINE) : 0;
}

int letters_width(lettering how, const char *text, int bytes) {
    const char *end = text + bytes;
    int32_t sum = 0;
    while (text < end && *text)
        sum += advance(find(next(&text, end)), how.pen);
    return pixels(hundredth(way_height(how)), sum);
}

int letters_fit(lettering how, const char *text, int width) {
    const char *at = text, *word = text, *end = text;
    const int32_t scale = hundredth(way_height(how));
    int32_t sum = 0;
    while (*end)
        end++;
    while (at < end) {
        const char *before = at;
        uint32_t c = next(&at, end);
        if (c == ' ')
            word = before;
        sum += advance(find(c), how.pen);
        if (pixels(scale, sum) > width)
            return (int)((word > text ? word : before) - text);
    }
    return (int)(end - text);
}

static int32_t root(int32_t n) {
    int32_t r = 0;
    for (int32_t bit = 1 << 14; bit; bit >>= 1)
        if ((r + bit) * (r + bit) <= n)
            r += bit;
    return r;
}

static void fill(uint8_t *bits, int32_t from, int32_t to, bool white) {
    /* Pixels whose middle lies between the two. */
    int32_t first = (from + FINE / 2 - 1) / FINE, last = (to - FINE / 2) / FINE;
    if (to < FINE / 2)
        return;
    first = from < FINE / 2 ? 0 : first;
    last = last >= ROW_PIXELS ? ROW_PIXELS - 1 : last;
    for (int32_t i = first; i <= last; i++)
        if (white)
            bits[i / 8] |= (uint8_t)(0x80 >> i % 8);
        else
            bits[i / 8] &= (uint8_t) ~(0x80 >> i % 8);
}

static int32_t over(int32_t a, int32_t b) { /* rounded down, b > 0 */
    return a >= 0 ? a / b : -((-a + b - 1) / b);
}

/* Where a pen of radius `r` covers the height 0 on its way from a to b; `x` is added. */
static void stroke(uint8_t *bits, int32_t x, int32_t ax, int32_t ay, int32_t bx, int32_t by, int32_t r, bool white) {
    if ((ay > r && by > r) || (ay < -r && by < -r))
        return;
    if (ay <= r && ay >= -r) {
        int32_t half = root(r * r - ay * ay);
        fill(bits, x + ax - half, x + ax + half, white);
    }
    if (by <= r && by >= -r) {
        int32_t half = root(r * r - by * by);
        fill(bits, x + bx - half, x + bx + half, white);
    }
    if (by < ay) {
        int32_t sx = ax, sy = ay;
        ax = bx, ay = by, bx = sx, by = sy;
    }
    int32_t dx = bx - ax, dy = by - ay, square = dx * dx + dy * dy, length = root(square);
    if (!length)
        return;
    /* Not farther than r from the line, and beside it: two pairs of bounds for x - ax. */
    int32_t low = INT32_MIN, high = INT32_MAX;
    if (dy) {
        low = over(-ay * dx - r * length, dy);
        high = over(-ay * dx + r * length, dy);
    } else if (ay > r || ay < -r) {
        return;
    }
    int32_t from = ay * dy, to = square + ay * dy;
    if (dx > 0) {
        int32_t a = over(from, dx), b = over(to, dx);
        low = a > low ? a : low;
        high = b < high ? b : high;
    } else if (dx < 0) {
        int32_t a = over(-to, -dx), b = over(-from, -dx);
        low = a > low ? a : low;
        high = b < high ? b : high;
    } else if (from > 0 || to < 0) {
        return;
    }
    if (low <= high)
        fill(bits, x + ax + low, x + ax + high, white);
}

static void strokes(uint8_t *bits, int32_t x, int32_t y, int32_t scale, int32_t r, int shape, bool white) {
    const int8_t *at = WAYS + BEGINS[shape];
    for (int n; (n = *at++) != 0; at += 2 * n)
        for (int i = 0; i + 1 < n; i++)
            stroke(bits, x, scaled(scale, at[2 * i]), scaled(scale, at[2 * i + 1]) - y, scaled(scale, at[2 * i + 2]),
                   scaled(scale, at[2 * i + 3]) - y, r, white);
}

void letters_row(uint8_t *bits, int y, lettering how, int x, int foot, const char *text, int bytes, bool white) {
    int32_t height = way_height(how), r = (int32_t)how.size * FINE * how.pen / 200;
    /* The middle of this row above the lowest middle of the pen. */
    int32_t above = (foot - y) * FINE - FINE / 2 - r;
    if (above > height * 14 / 10 + r || above < -height * 3 / 10 - r)
        return;
    const int32_t scale = hundredth(height);
    const char *end = text + bytes;
    int32_t at = x * FINE + r;
    while (text < end && *text) {
        letter l = find(next(&text, end));
        strokes(bits, at, above, scale, r, l.shape, white);
        if (l.mark >= 0)
            strokes(bits, at + scaled(scale, WIDTHS[l.shape]) / 2, above - (l.tall ? scaled(scale, 28) : 0), scale, r,
                    MARK_FIRST + l.mark, white);
        at += scaled(scale, advance(l, how.pen));
    }
}
