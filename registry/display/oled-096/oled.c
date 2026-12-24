#include "oled.h"

#include "font8x8.h"

/* What the next bytes of a transfer are. */
enum { COMMANDS = 0x00, DATA = 0x40, ONE_COMMAND = 0x80 };

/* A transfer to one place: HEAD bytes that say where, and data. */
enum { LARGEST = 4, HEAD = 7, MOST = 8 * LARGEST };

static int put(hal_i2c bus, uint8_t address, int x, int page, uint8_t *frame, int n) {
    frame[0] = frame[2] = frame[4] = ONE_COMMAND;
    frame[1] = (uint8_t)(0xb0 | page);
    frame[3] = x & 15;
    frame[5] = (uint8_t)(0x10 | x >> 4);
    frame[6] = DATA;
    return hal_i2c_write(bus, address, frame, (size_t)(HEAD + n));
}

/* The processor may have been reset alone, in the middle of a command. Then the
 * display takes the first bytes for parameters of that command, 7 at most; what
 * they set up is put back by the ones that follow. */
/* clang-format off */
static const uint8_t START[] = {
    COMMANDS,
    0xe3, 0xe3, 0xe3, 0xe3, 0xe3, 0xe3, 0xe3, /* no operation */
    0xae, 0x2e, 0xa4, 0xa6,       /* off, not scrolling, showing its memory, 1 is lit */
    0x23, 0x00, 0xd6, 0x00,       /* not fading, not zoomed */
    0x20, 0x00,                   /* a window can only be set in this mode: */
    0x21, 0x00, 0x7f, 0x22, 0x00, 0x07,
    0x20, 0x02,                   /* page by page, as put() has it */
    0xa8, 0x3f, 0xd3, 0x00, 0x40, /* 64 rows from the first one on */
    0xa3, 0x00, 0x40,             /* and all of them scroll */
    0xa1, 0xc8, 0xda, 0x12,       /* how the glass is wired, pins at the top */
    0x81, 0xcf, 0xd9, 0xf1, 0xdb, 0x30, 0xd5, 0x80, /* light, from the module's maker */
    0x8d, 0x14,                   /* charge pump, starts with 0xaf */
};
/* clang-format on */

int oled_power(hal_i2c bus, uint8_t address, bool on) {
    uint8_t set[] = {COMMANDS, on ? 0xaf : 0xae};
    return hal_i2c_write(bus, address, set, sizeof set);
}

int oled_init(hal_i2c bus, uint8_t address) {
    int e = hal_i2c_write(bus, address, START, sizeof START);
    if (e) /* a bus that was held since a reset is free now */
        e = hal_i2c_write(bus, address, START, sizeof START);
    /* The module holds its controller in reset for 8 ms after power-up. */
    for (int tries = 12; e == HAL_ENACK && tries > 0; tries--) {
        hal_sleep_ms(2);
        e = hal_i2c_write(bus, address, START, sizeof START);
    }
    if (!e)
        e = oled_fill(bus, address, 0, 0, OLED_WIDTH, OLED_PAGES, 0);
    return e ? e : oled_power(bus, address, true);
}

int oled_contrast(hal_i2c bus, uint8_t address, uint8_t level) {
    uint8_t set[] = {COMMANDS, 0x81, level ? level : 1}; /* 0 is invalid on an SSD1315 */
    return hal_i2c_write(bus, address, set, sizeof set);
}

int oled_fill(hal_i2c bus, uint8_t address, uint8_t x, uint8_t page, uint8_t width, uint8_t pages, uint8_t pattern) {
    uint8_t frame[HEAD + MOST];
    int right = x + width < OLED_WIDTH ? x + width : OLED_WIDTH;
    for (int i = 0; i < MOST; i++)
        frame[HEAD + i] = pattern;
    for (int p = page; p < page + pages && p < OLED_PAGES; p++)
        for (int at = x; at < right; at += MOST) {
            int e = put(bus, address, at, p, frame, right - at < MOST ? right - at : MOST);
            if (e)
                return e;
        }
    return HAL_OK;
}

int oled_draw(hal_i2c bus, uint8_t address, uint8_t x, uint8_t page, uint8_t width, uint8_t pages,
              const uint8_t *columns) {
    uint8_t frame[HEAD + MOST];
    int shown = x + width < OLED_WIDTH ? width : OLED_WIDTH - x;
    for (int p = page; p < page + pages && p < OLED_PAGES; p++, columns += width)
        for (int at = 0; at < shown; at += MOST) {
            int n = shown - at < MOST ? shown - at : MOST;
            for (int i = 0; i < n; i++)
                frame[HEAD + i] = columns[at + i];
            int e = put(bus, address, x + at, p, frame, n);
            if (e)
                return e;
        }
    return HAL_OK;
}

/* ---------------------------------------------------------------------- text */

/* A pixel of a character, or the darkness around it. */
static bool pixel(const uint8_t *glyph, int x, int y) {
    return !((x | y) & ~7) && glyph[x] >> y & 1;
}

/* A pixel of a glyph becomes scale x scale pixels. A corner of that square takes
 * the colour of the two neighbours it touches if both have the other one and the
 * neighbours across do not: that makes slopes out of stairs. */
static bool enlarged(const uint8_t *glyph, int scale, int x, int across, int y, int down) {
    bool own = pixel(glyph, x, y);
    int to_x = -1, to_y = -1;
    if (2 * across >= scale)
        to_x = 1, across = scale - 1 - across;
    if (2 * down >= scale)
        to_y = 1, down = scale - 1 - down;
    if (across + down >= scale / 2)
        return own;
    bool corner = pixel(glyph, x + to_x, y) != own && pixel(glyph, x, y + to_y) != own;
    return own ^ (corner && pixel(glyph, x - to_x, y) == own && pixel(glyph, x, y - to_y) == own);
}

/* The given page of a character, 8 * scale bytes. */
static void draw(uint8_t *out, char c, int scale, int page) {
    unsigned code = (uint8_t)c;
    const uint8_t *glyph = FONT[(code >= 32 && code < 128 ? code : '?') - 32];
    int top = 8 * page / scale, below = 8 * page % scale;
    for (int x = 0; x < 8; x++)
        for (int across = 0; across < scale; across++) {
            int y = top, down = below;
            unsigned byte = 0;
            for (int bit = 0; bit < 8; bit++) {
                byte |= (unsigned)enlarged(glyph, scale, x, across, y, down) << bit;
                if (++down == scale)
                    down = 0, y++;
            }
            *out++ = (uint8_t)byte;
        }
}

int oled_text(hal_i2c bus, uint8_t address, uint8_t x, uint8_t page, uint8_t scale, const char *text) {
    uint8_t frame[HEAD + MOST];
    int size = scale < 1 ? 1 : scale > LARGEST ? LARGEST : scale;
    for (int left = x; *text && left < OLED_WIDTH; text++, left += 8 * size) {
        int n = OLED_WIDTH - left < 8 * size ? OLED_WIDTH - left : 8 * size;
        for (int p = 0; p < size && page + p < OLED_PAGES; p++) {
            draw(frame + HEAD, *text, size, p);
            int e = put(bus, address, left, page + p, frame, n);
            if (e)
                return e;
        }
    }
    return HAL_OK;
}
