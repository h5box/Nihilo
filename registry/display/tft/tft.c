#include "tft.h"

#include "font8x8.h"

enum { SLPIN = 0x10, SLPOUT = 0x11, INVOFF = 0x20, DISPOFF = 0x28, DISPON = 0x29 };
enum { CASET = 0x2a, RASET = 0x2b, RAMWR = 0x2c, MADCTL = 0x36, COLMOD = 0x3a };
enum { MY = 0x80, MX = 0x40, MV = 0x20, BGR = 0x08 };

const tft_glass TFT_096 = {80, 160, 132, 162, 26, 1, true, true};
const tft_glass TFT_114 = {135, 240, 240, 320, 52, 40, false, true};

static void send(const tft *t, uint8_t command, const uint8_t *data, size_t n) {
    hal_pin_write(t->rs, false);
    hal_spi_exchange(t->bus, t->cs, &command, NULL, 1);
    hal_pin_write(t->rs, true);
    if (n)
        hal_spi_exchange(t->bus, t->cs, data, NULL, n);
}

static void range(const tft *t, uint8_t command, int first, int n) {
    int last = first + n - 1;
    uint8_t b[4] = {(uint8_t)(first >> 8), (uint8_t)first, (uint8_t)(last >> 8), (uint8_t)last};
    send(t, command, b, 4);
}
/* What is sent afterwards goes there, row by row. */
static void window(const tft *t, int x, int y, int width, int height) {
    range(t, CASET, t->x0 + x, width);
    range(t, RASET, t->y0 + y, height);
    send(t, RAMWR, NULL, 0);
}

/* Pixels on their way: a transfer for each of them would take several times as long. */
typedef struct pipe {
    const tft *t;
    size_t n;
    uint8_t bytes[64];
} pipe;

static void flush(pipe *p) {
    if (p->n)
        hal_spi_exchange(p->t->bus, p->t->cs, p->bytes, NULL, p->n);
    p->n = 0;
}
static void put(pipe *p, uint16_t color) {
    p->bytes[p->n++] = (uint8_t)(color >> 8);
    p->bytes[p->n++] = (uint8_t)color;
    if (p->n == sizeof p->bytes)
        flush(p);
}

void tft_fill(const tft *t, int x, int y, int width, int height, uint16_t color) {
    int right = x + width < t->width ? x + width : t->width, bottom = y + height < t->height ? y + height : t->height;
    x = x < 0 ? 0 : x;
    y = y < 0 ? 0 : y;
    if (right <= x || bottom <= y)
        return;
    window(t, x, y, right - x, bottom - y);
    pipe p = {.t = t};
    for (int32_t n = (int32_t)(right - x) * (bottom - y); n > 0; n--)
        put(&p, color);
    flush(&p);
}

void tft_text(const tft *t, int x, int y, int scale, uint16_t color, uint16_t behind, const char *text) {
    int size = 8 * scale;
    if (scale < 1 || y < 0 || y + size > t->height)
        return;
    for (; *text; text++, x += size) {
        if (x < 0 || x + size > t->width)
            continue;
        uint8_t c = (uint8_t)*text;
        const uint8_t *columns = FONT[c < 0x20 || c > 0x7f ? '?' - 0x20 : c - 0x20];
        window(t, x, y, size, size);
        pipe p = {.t = t};
        for (int row = 0; row < size; row++)
            for (int column = 0; column < size; column++)
                put(&p, columns[column / scale] >> (row / scale) & 1 ? color : behind);
        flush(&p);
    }
}

int tft_draw(const tft *t, int x, int y, int width, int height, const uint16_t *pixels) {
    if (x < 0 || y < 0 || width < 1 || height < 1 || x + width > t->width || y + height > t->height)
        return HAL_ERANGE;
    window(t, x, y, width, height);
    pipe p = {.t = t};
    for (int32_t i = 0; i < (int32_t)width * height; i++)
        put(&p, pixels[i]);
    flush(&p);
    return HAL_OK;
}

void tft_power(const tft *t, bool on) {
    send(t, on ? SLPOUT : DISPOFF, NULL, 0);
    if (on)
        hal_sleep_ms(125);
    send(t, on ? DISPON : SLPIN, NULL, 0);
    if (!on)
        hal_sleep_ms(125);
}

int tft_init(tft *t) {
    /* Counted from the other end of the memory if that way is mirrored. */
    static const uint8_t WAYS[4] = {0, MV | MX, MX | MY, MV | MY};
    const tft_glass *g = t->glass;
    uint8_t way = WAYS[t->turned & 3];
    uint16_t left = way & MX ? g->ram_columns - g->columns - g->left : g->left;
    uint16_t top = way & MY ? g->ram_rows - g->rows - g->top : g->top;
    t->width = way & MV ? g->rows : g->columns;
    t->height = way & MV ? g->columns : g->rows;
    t->x0 = way & MV ? top : left;
    t->y0 = way & MV ? left : top;

    hal_pin_write(t->cs, true);
    hal_pin_mode(t->cs, HAL_OUT);
    hal_pin_mode(t->rs, HAL_OUT);
    hal_pin_write(t->reset, false);
    hal_pin_mode(t->reset, HAL_OUT);
    int e = hal_spi_init(t->bus, 15000000, 0);
    if (e != HAL_OK)
        return e;
    hal_sleep_ms(1);
    hal_pin_write(t->reset, true);
    hal_sleep_ms(125);
    send(t, SLPOUT, NULL, 0);
    hal_sleep_ms(125);
    send(t, COLMOD, &(uint8_t){0x55}, 1);
    way |= g->blue_first ? BGR : 0;
    send(t, MADCTL, &way, 1);
    send(t, INVOFF + g->negative, NULL, 0);
    tft_fill(t, 0, 0, t->width, t->height, TFT_BLACK);
    send(t, DISPON, NULL, 0);
    return HAL_OK;
}
