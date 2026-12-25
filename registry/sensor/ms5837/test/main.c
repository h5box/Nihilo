/* Verifies ms5837_drv PROM CRC-4 check and 2nd-order compensation across >=20C, <20C, and <-15C. */
#include "board.h"
#include "hal.h"
#include "ms5837_drv.h"

static int32_t iabs32(int32_t v) {
    return v < 0 ? -v : v;
}

static void fail(const char *msg) {
    hal_uart_puts(BOARD_SERIAL, msg);
    for (;;)
        hal_sleep_ms(20);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(2);

    ms5837_cal cal;
    if (ms5837_init(BOARD_BUS, &cal) != HAL_OK)
        fail("ERR init\n");

    int32_t pa = 0, tc = 0;
    if (ms5837_read(BOARD_BUS, &cal, MS5837_OSR_1024, &pa, &tc) != HAL_OK)
        fail("ERR r1\n");
    if (iabs32(pa - 101325) <= 50 && iabs32(tc - 2500) <= 5)
        hal_uart_puts(BOARD_SERIAL, "p1=OK\n");
    else
        fail("ERR v1\n");

    hal_sleep_ms(45);
    if (ms5837_read(BOARD_BUS, &cal, MS5837_OSR_1024, &pa, &tc) != HAL_OK)
        fail("ERR r2\n");
    if (iabs32(pa - 1000000) <= 100 && iabs32(tc - 500) <= 5)
        hal_uart_puts(BOARD_SERIAL, "p2=OK\n");
    else
        fail("ERR v2\n");

    hal_sleep_ms(45);
    if (ms5837_read(BOARD_BUS, &cal, MS5837_OSR_1024, &pa, &tc) != HAL_OK)
        fail("ERR r3\n");
    if (iabs32(pa - 2000000) <= 200 && iabs32(tc - (-1800)) <= 10)
        hal_uart_puts(BOARD_SERIAL, "p3=OK\n");
    else
        fail("ERR v3\n");

    for (;;)
        hal_sleep_ms(20);
}
