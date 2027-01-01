#include "page.h"

#include "epaper42.h"
#include "letters.h"

enum { EDGE = 16, INSIDE = EPAPER42_WIDTH - 2 * EDGE };
/* Rows: the room, the block with what goes on, what comes next, and the words above the buttons. */
enum { HEAD_FOOT = 38, BLOCK_TOP = 56, BLOCK_END = 218, NEXT_FOOT = 250, KEYS_TOP = 264, KEYS_FOOT = 289 };
/* The buttons are 28 mm apart and stand below the middle of the picture, whose pixels are 0.212 mm wide. */
enum { LEFT_KEY = 134, RIGHT_KEY = 266, KEY_WIDTH = 126 };

static const lettering ROOM = {24, 16}, HUGE = {62, 16}, LARGE = {38, 15}, MIDDLE = {27, 15}, UNDER = {21, 13},
                       SMALL = {15, 14}, KEYS = {13, 15};

static void box(uint8_t *bits, int y, int left, int top, int right, int end, bool white) {
    if (y < top || y >= end)
        return;
    for (int x = left; x < right; x++)
        if (white)
            bits[x / 8] |= (uint8_t)(0x80 >> x % 8);
        else
            bits[x / 8] &= (uint8_t) ~(0x80 >> x % 8);
}

/* Three dots behind it if the rest had no room. */
static void text(uint8_t *bits, int y, lettering how, int x, int foot, const char *what, int width, bool white) {
    if (y < foot - how.size * 3 / 2 || y > foot + how.size / 2)
        return;
    int bytes = letters_fit(how, what, width);
    if (what[bytes]) {
        bytes = letters_fit(how, what, width - how.size);
        letters_row(bits, y, how, x + letters_width(how, what, bytes) + how.size / 4, foot, "...", 3, white);
    }
    letters_row(bits, y, how, x, foot, what, bytes, white);
}

static void middle(uint8_t *bits, int y, lettering how, int x, int foot, const char *what, int width) {
    if (!*what || y < foot - how.size * 3 / 2)
        return;
    int bytes = letters_fit(how, what, width);
    letters_row(bits, y, how, x - letters_width(how, what, bytes) / 2, foot, what, bytes, false);
}

static void battery(uint8_t *bits, int y, const view *v) {
    enum { LEFT = EPAPER42_WIDTH - EDGE - 32, TOP = 20, END = 36, ROOM_INSIDE = 24 };
    if (v->percent < 0)
        return;
    box(bits, y, LEFT, TOP, LEFT + 28, END, false);
    box(bits, y, LEFT + 28, TOP + 5, LEFT + 31, END - 5, false);
    box(bits, y, LEFT + 2, TOP + 2, LEFT + 26, END - 2, true);
    int full = (v->percent * (ROOM_INSIDE - 4) + 50) / 100;
    box(bits, y, LEFT + 4, TOP + 4, LEFT + 4 + full, END - 4, false);
    if (v->charging) { /* a plus beside it */
        box(bits, y, LEFT - 16, TOP + 7, LEFT - 6, TOP + 9, false);
        box(bits, y, LEFT - 12, TOP + 3, LEFT - 10, TOP + 13, false);
    }
}

/* One line in the largest letters that leave it whole, else two. */
static void title(uint8_t *bits, int y, const char *what, int low, bool white) {
    static lettering how; /* for all rows of a picture */
    static int first;     /* bytes of the first of two lines */
    if (y == BLOCK_TOP) {
        how = HUGE;
        first = letters_fit(how, what, INSIDE);
        if (what[first])
            first = letters_fit(how = LARGE, what, INSIDE);
        if (what[first])
            first = letters_fit(how = MIDDLE, what, INSIDE);
    }
    const char *rest = what + first;
    while (*rest == ' ')
        rest++;
    if (*rest) {
        letters_row(bits, y, how, EDGE, low - MIDDLE.size - 18, what, first, white);
        text(bits, y, how, EDGE, low, rest, INSIDE, white);
    } else {
        letters_row(bits, y, how, EDGE, low - (how.size == HUGE.size ? 4 : 14), what, first, white);
    }
}

static void block(uint8_t *bits, int y, const page *p) {
    enum { UNDER_FOOT = BLOCK_END - 24 };
    if (p->busy)
        box(bits, y, 0, BLOCK_TOP, EPAPER42_WIDTH, BLOCK_END, false);
    text(bits, y, UNDER, EDGE, UNDER_FOOT, p->below, INSIDE, p->busy);
    title(bits, y, p->title, p->below[0] ? UNDER_FOOT - UNDER.size - 20 : BLOCK_END - 30, p->busy);
}

void page_row(void *context, int y, uint8_t *bits) {
    const view *v = context;
    const page *p = v->page;
    if (y < BLOCK_TOP) {
        text(bits, y, ROOM, EDGE, HEAD_FOOT, p->room, INSIDE - 56, false);
        battery(bits, y, v);
    } else if (y < BLOCK_END) {
        block(bits, y, p);
    } else if (y < KEYS_TOP) {
        if (v->trouble) {
            box(bits, y, EDGE - 6, NEXT_FOOT - 23, EPAPER42_WIDTH - EDGE + 6, NEXT_FOOT + 8, false);
            box(bits, y, EDGE - 4, NEXT_FOOT - 21, EPAPER42_WIDTH - EDGE + 4, NEXT_FOOT + 6, true);
        }
        text(bits, y, SMALL, EDGE, NEXT_FOOT, v->trouble ? v->trouble : p->next, INSIDE, false);
    } else {
        if (p->left[0])
            box(bits, y, LEFT_KEY - 10, EPAPER42_HEIGHT - 4, LEFT_KEY + 10, EPAPER42_HEIGHT - 1, false);
        if (p->right[0])
            box(bits, y, RIGHT_KEY - 10, EPAPER42_HEIGHT - 4, RIGHT_KEY + 10, EPAPER42_HEIGHT - 1, false);
        middle(bits, y, KEYS, LEFT_KEY, KEYS_FOOT, p->left, KEY_WIDTH);
        middle(bits, y, KEYS, RIGHT_KEY, KEYS_FOOT, p->right, KEY_WIDTH);
    }
}
