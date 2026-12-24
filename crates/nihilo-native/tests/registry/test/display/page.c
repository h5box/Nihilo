/* page.c - sheets that somebody has painted by hand, to be read. */
#include "nh_model.h"

enum { WIDTH = 64, HEIGHT = 40 };

/* The letters of a driver that there is not. Columns from the left, bit 0 on top. */
static const uint8_t GLYPHS[96][8] = {
    ['.' - 32] = {0, 0, 0, 0x60, 0x60, 0, 0, 0}, ['L' - 32] = {0, 0x7f, 0x40, 0x40, 0x40, 0, 0, 0},
    ['T' - 32] = {0, 1, 1, 0x7f, 1, 1, 0, 0},    ['i' - 32] = {0, 0, 0, 0x7b, 0x7b, 0, 0, 0},
    ['o' - 32] = {0, 0x38, 0x44, 0x44, 0x38},
};
static const nh_font FONT = {GLYPHS, .smooth = false};

/* A sign for a dot, and each dot as large as the sheet says. */
typedef struct sheet {
    int x, y, scale;
    bool aside; /* a quarter turn to the left */
    uint32_t behind, ink;
    const char *rows[7];
} sheet;
static const sheet SHEETS[] = {
    {0},
    /* In the corner. */
    {.scale = 1,
     .ink = 0xff8000,
     .rows = {" #####                   #", "   #                     #", "   #      ##             #        ##",
              "   #     #  #            #       #  #", "   #     #  #            #       #  #",
              "   #     #  #            #       #  #", "   #      ##             ####     ##"}},
    /* Lower down, and one dot is missing in the T. */
    {.x = 3,
     .y = 11,
     .scale = 1,
     .ink = 0xffffff,
     .rows = {" ####", "   #", "   #      ##", "   #     #  #", "   #     #  #", "   #     #  #", "   #      ##"}},
    /* Three times as large, dark on light. The point over the i looks like a full stop. */
    {.x = 7,
     .y = 16,
     .scale = 3,
     .behind = 0xe0f0ff,
     .ink = 0x000040,
     .rows = {" #         ##", " #         ##", " #", " #         ##", " #         ##", " #         ##",
              " ####      ##"}},
    /* "To" on a display that lies on its side: the letters go up. */
    {.x = 6,
     .y = 9,
     .scale = 2,
     .aside = true,
     .ink = 0x00ff00,
     .rows = {" #####", "   #", "   #      ##", "   #     #  #", "   #     #  #", "   #     #  #", "   #      ##"}},
};

static void frame(nh_part *p, const void *memory, nh_frame *out) {
    const sheet *s = &SHEETS[(int)nh_stimulus(p, STIM_SHEET)];
    (void)memory;
    out->width = WIDTH;
    out->height = HEIGHT;
    out->rgb = true;
    for (int i = 0; i < WIDTH * HEIGHT; i++) {
        int column = i % WIDTH, line = i / WIDTH;
        int x = (s->aside ? HEIGHT - 1 - line : column) - s->x, y = (s->aside ? column : line) - s->y;
        bool wet = false;
        if (s->scale && x >= 0 && y >= 0 && y < 7 * s->scale) {
            const char *c = s->rows[y / s->scale];
            for (int k = x / s->scale; k && *c; k--) {
                c++;
            }
            wet = *c == '#';
        }
        for (int c = 0; c < 3; c++) {
            out->pixels[3 * i + c] = (uint8_t)((wet ? s->ink : s->behind) >> (16 - 8 * c));
        }
    }
}

const nh_model page = {.name = "page", .frame = frame, .font = &FONT};
