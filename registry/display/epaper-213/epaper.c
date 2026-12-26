#include "epaper.h"

#include "font8x8.h"

enum { DRIVER_OUTPUT = 0x01, DEEP_SLEEP = 0x10, ENTRY = 0x11, SOFT_RESET = 0x12, SENSOR = 0x18, ACTIVATE = 0x20 };
enum { UPDATE_1 = 0x21, UPDATE_2 = 0x22, WRITE = 0x24, WRITE_OLD = 0x26, BORDER = 0x3c };
enum { X_RANGE = 0x44, Y_RANGE = 0x45, X_AT = 0x4e, Y_AT = 0x4f };

/* Bits of the glass; what is beyond COLUMNS in the last byte of a row nobody sees. SIDE: whole bytes of them. */
#define COLUMNS 122
#define SIDE 120
#define ROWS 250
#define ROW_BYTES 16

static void send(const epaper *e, uint8_t command, const uint8_t *data, size_t n) {
    hal_pin_write(e->dc, false);
    hal_spi_exchange(e->bus, e->cs, &command, NULL, 1);
    hal_pin_write(e->dc, true);
    if (n)
        hal_spi_exchange(e->bus, e->cs, data, NULL, n);
}

/* Bytes `x` to `right` of rows `y` to `bottom`; what is sent afterwards goes there, row by row. */
static void window(const epaper *e, int x, int y, int right, int bottom, uint8_t command) {
    send(e, X_RANGE, (uint8_t[]){(uint8_t)x, (uint8_t)right}, 2);
    send(e, Y_RANGE, (uint8_t[]){(uint8_t)y, (uint8_t)(y >> 8), (uint8_t)bottom, (uint8_t)(bottom >> 8)}, 4);
    send(e, X_AT, (uint8_t[]){(uint8_t)x}, 1);
    send(e, Y_AT, (uint8_t[]){(uint8_t)y, (uint8_t)(y >> 8)}, 2);
    send(e, command, NULL, 0);
}

static void repeat(const epaper *e, uint8_t byte, int n) {
    uint8_t some[ROW_BYTES];
    for (int i = 0; i < ROW_BYTES; i++)
        some[i] = byte;
    for (; n > 0; n -= ROW_BYTES)
        hal_spi_exchange(e->bus, e->cs, some, NULL, (size_t)(n < ROW_BYTES ? n : ROW_BYTES));
}

bool epaper_busy(const epaper *e) {
    return hal_pin_read(e->busy);
}

static int idle(const epaper *e, uint32_t most) {
    uint32_t since = hal_millis();
    while (epaper_busy(e)) {
        if (hal_millis() - since > most)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
    return HAL_OK;
}

int epaper_wait(const epaper *e) {
    return idle(e, 10000);
}

void epaper_fill(const epaper *e, int x, int y, int width, int height, bool black) {
    int right = x + width < e->width ? x + width : e->width, bottom = y + height < e->height ? y + height : e->height;
    x = x < 0 ? 0 : x;
    y = y < 0 ? 0 : y;
    if (right <= x || bottom <= y)
        return;
    /* Lying on its side the picture has its top at the last of the columns. */
    int column = e->wide ? SIDE - bottom : x, end = e->wide ? SIDE - y : right;
    int row = e->wide ? x : y, last = (e->wide ? right : bottom) - 1;
    int first = column / 8, final = (end + 7) / 8 - 1;
    window(e, first, row, final, last, WRITE);
    repeat(e, black ? 0x00 : 0xff, (final - first + 1) * (last - row + 1));
}

static bool dot(const uint8_t *columns, int scale, int x, int y) {
    return columns[x / scale] >> (y / scale) & 1;
}

void epaper_text(const epaper *e, int x, int y, int scale, const char *text) {
    int size = 8 * scale;
    if (scale < 1 || y < 0 || y + size > e->height)
        return;
    for (; *text; text++, x += size) {
        if (x < 0 || x + size > e->width)
            continue;
        uint8_t c = (uint8_t)*text;
        const uint8_t *columns = FONT[c < 0x20 || c > 0x7f ? '?' - 0x20 : c - 0x20];
        int first = (e->wide ? SIDE - y - size : x) / 8, row = e->wide ? x : y;
        window(e, first, row, first + scale - 1, row + size - 1, WRITE);
        for (int r = 0; r < size; r++)
            for (int byte = 0; byte < scale; byte++) {
                uint8_t bits = 0;
                for (int bit = 0; bit < 8; bit++) {
                    int at = 8 * byte + bit;
                    bool black = e->wide ? dot(columns, scale, r, size - 1 - at) : dot(columns, scale, at, r);
                    bits = (uint8_t)(bits << 1 | !black);
                }
                hal_spi_exchange(e->bus, e->cs, &bits, NULL, 1);
            }
    }
}

void epaper_show(const epaper *e) {
    /* Clock, voltages, temperature, waveform, picture, and all of it off again. */
    send(e, UPDATE_2, (uint8_t[]){0xf7}, 1);
    send(e, ACTIVATE, NULL, 0);
}

void epaper_sleep(const epaper *e) {
    send(e, DEEP_SLEEP, (uint8_t[]){0x01}, 1);
    hal_sleep_ms(1);
    hal_pin_write(e->reset, false);
}

int epaper_init(epaper *e) {
    e->width = e->wide ? ROWS : COLUMNS;
    e->height = e->wide ? SIDE : ROWS;
    hal_pin_write(e->cs, true);
    hal_pin_mode(e->cs, HAL_OUT);
    hal_pin_mode(e->dc, HAL_OUT);
    hal_pin_write(e->reset, true);
    hal_pin_mode(e->reset, HAL_OUT);
    hal_pin_mode(e->busy, HAL_IN);
    int result = hal_spi_init(e->bus, 10000000, 0);
    if (result != HAL_OK)
        return result;
    hal_sleep_ms(20);
    /* Any longer, and the board switches the display off. */
    hal_pin_write(e->reset, false);
    hal_delay_us(200);
    hal_pin_write(e->reset, true);
    hal_sleep_ms(10);
    if ((result = idle(e, 100)) != HAL_OK)
        return result;
    send(e, SOFT_RESET, NULL, 0);
    hal_sleep_ms(10);
    if ((result = idle(e, 100)) != HAL_OK)
        return result;
    send(e, DRIVER_OUTPUT, (uint8_t[]){(uint8_t)(ROWS - 1), (ROWS - 1) >> 8, 0}, 3);
    send(e, ENTRY, (uint8_t[]){0x03}, 1);
    send(e, BORDER, (uint8_t[]){0x05}, 1);
    /* The glass hangs on the outputs from the 8th on. */
    send(e, UPDATE_1, (uint8_t[]){0x00, 0x80}, 2);
    send(e, SENSOR, (uint8_t[]){0x80}, 1);
    window(e, 0, 0, ROW_BYTES - 1, ROWS - 1, WRITE);
    repeat(e, 0xff, ROW_BYTES * ROWS);
    window(e, 0, 0, ROW_BYTES - 1, ROWS - 1, WRITE_OLD);
    repeat(e, 0xff, ROW_BYTES * ROWS);
    return HAL_OK;
}
