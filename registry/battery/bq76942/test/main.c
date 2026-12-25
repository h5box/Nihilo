/* Configures TI BQ7694204 over SPI Mode 0 + CRC-8 and prints telemetry every 40 ms. */
#include "board.h"
#include "bq76942_drv.h"
#include "hal.h"

static const bq76942_pack PACK = {
    .cells = 0x03FFu,
    .shunt_microohms = 1000u,
    .low_mv = 2800u,
    .high_mv = 4250u,
    .discharge_ma = 40000u,
    .short_ma = 100000u,
    .balance = false,
};

static void put_u(const char *prefix, uint32_t value, uint32_t base) {
    char buf[16], *p = buf + sizeof buf;
    *--p = 0;
    do
        *--p = "0123456789abcdef"[value % base];
    while (value /= base);
    hal_uart_puts(BOARD_SERIAL, prefix);
    hal_uart_puts(BOARD_SERIAL, p);
}

static void put_i(const char *prefix, int32_t value) {
    hal_uart_puts(BOARD_SERIAL, prefix);
    put_u(value < 0 ? "-" : "", (uint32_t)(value < 0 ? -value : value), 10u);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    int e = bq76942_init(BOARD_BUS, BOARD_BUS_CS, 1000000u);
    hal_sleep_ms(10);
    if (!e)
        e = bq76942_setup(BOARD_BUS, BOARD_BUS_CS, &PACK);
    for (;;) {
        bq76942_reading now;
        hal_sleep_ms(40);
        if (!e)
            e = bq76942_read(BOARD_BUS, BOARD_BUS_CS, &now);
        if (e) {
            put_i("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        put_u("fault ", now.faults, 16u);
        put_u(" on ", now.transistors, 16u);
        put_i(" mA ", now.milliamps);
        put_i(" mV ", now.cell_mv[0]);
        put_i(" ", now.cell_mv[2]);
        put_i(" ", now.cell_mv[9]);
        put_i(" stack ", (int32_t)now.stack_mv);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
