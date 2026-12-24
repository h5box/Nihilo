/* Runs the example of the manual, tells the gauge about its cell, then says once a second what is left. */
#include "board.h"
#include "bq27220_drv.h"
#include "hal.h"

static const bq27220_cell CELL = {.capacity_mah = 20, .charge_mv = 4200, .taper_ma = 100};

static void say(const char *what, int32_t value) {
    char text[16], *p = text + sizeof text;
    uint32_t rest = (uint32_t)(value < 0 ? -value : value);
    *--p = 0;
    do
        *--p = (char)('0' + rest % 10);
    while (rest /= 10);
    if (value < 0)
        *--p = '-';
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, p);
}

static int send(uint8_t at, uint8_t byte) {
    const uint8_t b[] = {at, byte};
    hal_sleep_ms(1);
    return hal_i2c_write(BOARD_BUS, BOARD_U_ADDRESS, b, sizeof b);
}

/* SLUUBD4A, chapter 6: from 3000 to 1200 mAh, byte by byte, with the checksum and length printed there. */
static int example(void) {
    static const uint8_t BEFORE[] = {0xff, 0xff, 0xff, 0xff, 0x90, 0x00};
    static const uint8_t THEN[][2] = {{0x3e, 0x9f}, {0x3f, 0x92}, {0x40, 0x04},
                                      {0x41, 0xb0}, {0x60, 0xb0}, {0x61, 0x24}};
    const uint8_t at = 0x3c;
    uint8_t b[2];
    int e = 0;
    for (unsigned i = 0; i < sizeof BEFORE && !e; i++)
        e = send(i & 1, BEFORE[i]);
    hal_sleep_ms(1200);
    for (unsigned i = 0; i < sizeof THEN / sizeof THEN[0] && !e; i++)
        e = send(THEN[i][0], THEN[i][1]);
    /* EXIT_CFG_UPDATE_REINIT, section 2.2.22. */
    if (!e)
        e = send(0, 0x91);
    if (!e)
        e = send(1, 0);
    hal_sleep_ms(1200);
    if (!e)
        e = hal_i2c_write_read(BOARD_BUS, BOARD_U_ADDRESS, &at, 1, b, 2);
    say("example ", b[0] | b[1] << 8);
    hal_uart_puts(BOARD_SERIAL, "\n");
    return e;
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(300);
    int e = example();
    if (!e)
        e = bq27220_setup(BOARD_BUS, BOARD_U_ADDRESS, &CELL);
    for (;;) {
        bq27220_reading now;
        hal_sleep_ms(1000);
        if (e)
            e = bq27220_setup(BOARD_BUS, BOARD_U_ADDRESS, &CELL);
        if (!e)
            e = bq27220_read(BOARD_BUS, BOARD_U_ADDRESS, &now);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        say("% ", now.percent);
        say(" mAh ", now.remaining_mah);
        say(" of ", now.full_mah);
        say(" mV ", now.millivolts);
        say(" mA ", now.milliamps);
        say(" dC ", now.decidegrees);
        say(" min ", now.minutes_left);
        hal_uart_puts(BOARD_SERIAL, now.full ? " full\n" : now.low ? " low\n" : "\n");
    }
}
