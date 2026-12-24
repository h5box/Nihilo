/* Shuts the transistors, opens them for 3 s after a fault and for as long as a load hangs there after
 * too much current, drains the highest cell, and says twice a second what it reads. */
#include "board.h"
#include "bq769x0_drv.h"
#include "hal.h"

enum { INPUTS = 5, FAULTS = BQ769X0_DISCHARGE_CURRENT | BQ769X0_SHORT | BQ769X0_CELL_HIGH | BQ769X0_CELL_LOW };
static const bq769x0_limits LIMITS = {
    .low_mv = 2800, .high_mv = 4250, .discharge_ma = 40000, .discharge_ms = 20, .short_ma = 60000, .short_us = 100};

static void put(const char *what, uint32_t value, uint32_t base) {
    char text[16], *p = text + sizeof text;
    *--p = 0;
    do
        *--p = "0123456789abcdef"[value % base];
    while (value /= base);
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, p);
}
static void say(const char *what, int32_t value) {
    hal_uart_puts(BOARD_SERIAL, what);
    put(value < 0 ? "-" : "", (uint32_t)(value < 0 ? -value : value), 10);
}

static uint16_t highest(const bq769x0_reading *now) {
    int high = 0;
    uint16_t low = UINT16_MAX;
    for (int i = 0; i < INPUTS; i++) {
        if (now->cell_mv[i] > now->cell_mv[high])
            high = i;
        if (now->cell_mv[i] && now->cell_mv[i] < low)
            low = now->cell_mv[i];
    }
    return now->cell_mv[high] > 3900 && now->cell_mv[high] > low + 40 ? (uint16_t)(1u << high) : 0;
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    bq769x0 chip = {
        .bus = BOARD_BUS, .address = BOARD_D_ADDRESS, .crc = false, .inputs = INPUTS, .shunt_microohms = 1000};
    int ill = 0;
    bool ready = false;
    for (;;) {
        hal_sleep_ms(500);
        int e = HAL_OK;
        if (!ready) {
            e = bq769x0_setup(&chip, &LIMITS);
            hal_sleep_ms(300);
            e = e ? e : bq769x0_switch(&chip, true, true);
            ready = !e;
        }
        bq769x0_reading now;
        uint16_t drained = 0;
        e = e ? e : bq769x0_read(&chip, &now);
        if (!e && now.status)
            e = bq769x0_clear(&chip, BQ769X0_NEW_CURRENT);
        if (!e) {
            drained = highest(&now);
            e = bq769x0_balance(&chip, drained);
        }
        bool current = now.status & (BQ769X0_DISCHARGE_CURRENT | BQ769X0_SHORT);
        if (!e && now.status & FAULTS) {
            if (!ill && current)
                e = bq769x0_switch(&chip, false, false);
            if (++ill > 6 && !(current && now.load)) {
                e = bq769x0_clear(&chip, FAULTS);
                e = e ? e : bq769x0_switch(&chip, true, true);
                ill = 0;
            }
        }
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            ready = false;
            continue;
        }
        put("status ", now.status & 0x7f, 16);
        put(" on ", now.transistors, 16);
        put(" load ", now.load, 10);
        put(" drains ", drained, 16);
        say(" mA ", now.milliamps);
        for (int i = 2; i < INPUTS; i += 5) {
            say(" mV ", now.cell_mv[i - 2]);
            say(" ", now.cell_mv[i]);
        }
        say(" stack ", (int32_t)now.stack_mv);
        for (int i = 0; i < INPUTS / 5; i++)
            say(i ? " " : " ohm ", (int32_t)now.thermistor_ohms[i]);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
