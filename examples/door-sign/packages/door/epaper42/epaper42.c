#include "epaper42.h"

enum { DRIVER_OUTPUT = 0x01, DEEP_SLEEP = 0x10, ENTRY = 0x11, SOFT_RESET = 0x12, SENSOR = 0x18, ACTIVATE = 0x20 };
enum { UPDATE_2 = 0x22, WRITE = 0x24, WRITE_RED = 0x26, BORDER = 0x3c };
enum { X_RANGE = 0x44, Y_RANGE = 0x45, X_AT = 0x4e, Y_AT = 0x4f };

static void send(const epaper42 *e, uint8_t command, const uint8_t *data, size_t n) {
    hal_pin_write(e->dc, false);
    hal_spi_exchange(e->bus, e->cs, &command, NULL, 1);
    hal_pin_write(e->dc, true);
    if (n)
        hal_spi_exchange(e->bus, e->cs, data, NULL, n);
}

static int idle(const epaper42 *e, uint32_t most) {
    uint32_t since = hal_millis();
    while (hal_pin_read(e->busy)) {
        if (hal_millis() - since > most)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
    return HAL_OK;
}

void epaper42_init(const epaper42 *e) {
    hal_pin_write(e->cs, true);
    hal_pin_mode(e->cs, HAL_OUT);
    hal_pin_write(e->dc, false);
    hal_pin_mode(e->dc, HAL_OUT);
    hal_pin_write(e->reset, true);
    hal_pin_mode(e->reset, HAL_OUT);
    hal_pin_mode(e->busy, HAL_IN);
}

/* One row into both memories, before the program makes the next one: to make it may take longer than to send it. */
static void picture(const epaper42 *e, epaper42_row row, void *context) {
    for (int y = 0; y < EPAPER42_HEIGHT; y++) {
        uint8_t bits[EPAPER42_ROW_BYTES];
        for (int i = 0; i < EPAPER42_ROW_BYTES; i++)
            bits[i] = 0xff;
        row(context, y, bits);
        for (int i = 0; i < 2; i++) {
            send(e, X_AT, (uint8_t[]){0}, 1);
            send(e, Y_AT, (uint8_t[]){y & 0xff, (uint8_t)(y >> 8)}, 2);
            send(e, i ? WRITE_RED : WRITE, bits, EPAPER42_ROW_BYTES);
        }
    }
}

int epaper42_show(const epaper42 *e, epaper42_row row, void *context) {
    // The document allows 20 MHz. At 4 MHz a picture goes out in 60 ms, and its four wires may have 1 kohm each, so
    // that they stay quiet.
    int result = hal_spi_init(e->bus, 4000000, 0);
    if (result != HAL_OK)
        return result;
    hal_pin_write(e->reset, false);
    hal_delay_us(200);
    hal_pin_write(e->reset, true);
    hal_sleep_ms(10);
    if ((result = idle(e, 200)) != HAL_OK)
        return result;
    send(e, SOFT_RESET, NULL, 0);
    hal_sleep_ms(10);
    if ((result = idle(e, 200)) != HAL_OK)
        return result;
    send(e, DRIVER_OUTPUT, (uint8_t[]){(EPAPER42_HEIGHT - 1) & 0xff, (EPAPER42_HEIGHT - 1) >> 8, 0}, 3);
    send(e, ENTRY, (uint8_t[]){0x03}, 1);
    send(e, X_RANGE, (uint8_t[]){0, EPAPER42_ROW_BYTES - 1}, 2);
    send(e, Y_RANGE, (uint8_t[]){0, 0, (EPAPER42_HEIGHT - 1) & 0xff, (EPAPER42_HEIGHT - 1) >> 8}, 4);
    send(e, BORDER, (uint8_t[]){0x01}, 1);
    /* Its own thermometer, by which it chooses the waveform. */
    send(e, SENSOR, (uint8_t[]){0x80}, 1);
    picture(e, row, context);
    /* Clock, voltages, temperature, waveform, picture, and all of it off again. */
    send(e, UPDATE_2, (uint8_t[]){0xf7}, 1);
    send(e, ACTIVATE, NULL, 0);
    return HAL_OK;
}

bool epaper42_busy(const epaper42 *e) {
    return hal_pin_read(e->busy);
}

int epaper42_finish(const epaper42 *e) {
    hal_sleep_ms(1);
    int result = idle(e, 20000);
    if (result == HAL_OK)
        send(e, DEEP_SLEEP, (uint8_t[]){0x01}, 1);
    hal_pin_write(e->dc, false);
    return result;
}
