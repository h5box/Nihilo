/* Tells the monitor its limits, then does what the terminal says: a letter for each order. */
#include "board.h"
#include "bq79616_drv.h"
#include "hal.h"

static const bq79616_pack PACK = {
    .cells = 16, .low_mv = 2800, .high_mv = 4250, .thermistors = 3, .hot_percent = 15, .cold_percent = 80};

static void say(const char *what, int32_t value) {
    char text[16], *p = text + sizeof text;
    uint32_t v = (uint32_t)(value < 0 ? -value : value);
    *--p = 0;
    do
        *--p = (char)('0' + v % 10);
    while (v /= 10);
    if (value < 0)
        *--p = '-';
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, p);
}

static int looks(void) {
    bq79616_reading r;
    int e = bq79616_read(BOARD_CELLS, &r);
    if (e)
        return e;
    say("faults ", r.faults);
    say(" high ", r.too_high);
    say(" low ", r.too_low);
    say(" hot ", r.too_hot);
    say(" cold ", r.too_cold);
    say(" mV ", r.cell_mv[0]);
    say(" ", r.cell_mv[2]);
    say(" ", r.cell_mv[15]);
    say(" share ", r.share[0]);
    say(" ", r.share[1]);
    say(" ", r.share[2]);
    say(" bar ", r.bar_uv_per_10);
    say(" die ", r.die_decidegrees);
    return 0;
}

static int does(int c) {
    /* A frame that asks for the voltages with a checksum that is wrong. */
    static const uint8_t WRONG[] = {0x80, 0x00, 0x05, 0x68, 0x1f, 0x5a, 0x6e};
    uint16_t cells = 0;
    int e;
    switch (c) {
    case 'r':
        return looks();
    case 'c':
        return bq79616_clear(BOARD_CELLS);
    case 'b':
        return bq79616_balance(BOARD_CELLS, 0x0015, 10, 3900);
    case 'n': /* neighbours: by turns */
        return bq79616_balance(BOARD_CELLS, 0x0003, 10, 0);
    case 'q':
        e = bq79616_balancing(BOARD_CELLS, &cells);
        say("drains ", cells);
        return e;
    case 's':
        return bq79616_sleep(BOARD_CELLS);
    case 'a':
        return bq79616_awake(BOARD_CELLS);
    case 'o':
        return bq79616_off(BOARD_CELLS);
    case 'i':
        return bq79616_start(BOARD_CELLS, &PACK);
    case 'x':
        hal_uart_write(BOARD_CELLS, WRONG, sizeof WRONG);
        return 0;
    default:
        return 0;
    }
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    int e = bq79616_start(BOARD_CELLS, &PACK);
    say("start ", e);
    hal_uart_puts(BOARD_SERIAL, "\n");
    for (;;) {
        int c = hal_uart_get(BOARD_SERIAL);
        if (c < 0) {
            hal_sleep_ms(1);
            continue;
        }
        e = does(c);
        if (e)
            say("ERR ", e);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
