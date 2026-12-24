/* Tells the protector its limits, then says twice a second what it measures. */
#include "board.h"
#include "bq76952_drv.h"
#include "hal.h"

static const bq76952_pack PACK = {.cells = 0x81ff,
                                  .shunt_microohms = 1000,
                                  .low_mv = 2800,
                                  .high_mv = 4250,
                                  .charge_ma = 10000,
                                  .discharge_ma = 40000,
                                  .short_ma = 100000,
                                  .thermistor = true,
                                  .balance = true};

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

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    /* The chip takes 0.3 s to begin. */
    hal_sleep_ms(300);
    int e = bq76952_setup(BOARD_BUS, BOARD_D_ADDRESS, &PACK);
    for (;;) {
        bq76952_reading now;
        uint16_t balanced = 0;
        hal_sleep_ms(500);
        if (!e)
            e = bq76952_read(BOARD_BUS, BOARD_D_ADDRESS, &now);
        if (!e)
            e = bq76952_balanced(BOARD_BUS, BOARD_D_ADDRESS, &balanced);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        put("fault ", now.faults, 16);
        put(" on ", now.transistors, 16);
        put(" balance ", balanced, 16);
        say(" mA ", now.milliamps);
        say(" mV ", now.cell_mv[0]);
        say(" ", now.cell_mv[2]);
        say(" ", now.cell_mv[15]);
        say(" stack ", (int32_t)now.stack_mv);
        say(" pack ", (int32_t)now.pack_mv);
        say(" dC ", now.decidegrees);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
