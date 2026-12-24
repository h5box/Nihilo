/* Says once a second what the charger is about. A letter from outside: b, 5 V out of the cell; c, back; s, sleep for
 * storage; q, it says nothing to the chip any more. */
#include "board.h"
#include "bq25895_drv.h"
#include "hal.h"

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

/* The raw registers, for a driver hides what it does not use. */
static void say_registers(void) {
    hal_uart_puts(BOARD_SERIAL, "regs");
    for (uint8_t i = 0; i <= 0x14; i++) {
        uint8_t in = 0;
        if (i == 0x0b || i == 0x0c)
            continue;
        if (hal_i2c_write_read(BOARD_BUS, BOARD_U_ADDRESS, &i, 1, &in, 1) < 0)
            hal_uart_puts(BOARD_SERIAL, " ERR");
        char text[4] = {' ', "0123456789abcdef"[in >> 4], "0123456789abcdef"[in & 15], 0};
        hal_uart_puts(BOARD_SERIAL, text);
    }
    hal_uart_puts(BOARD_SERIAL, "\n");
}

int main(void) {
    static const bq25895_cell CELL = {.charge_ma = 1024, .precharge_ma = 128, .end_ma = 128, .full_mv = 4208};
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    say_registers();
    int e = bq25895_start(BOARD_BUS, &CELL);
    bool quiet = false;
    for (;;) {
        if (!quiet && !e)
            e = bq25895_measure(BOARD_BUS);
        for (int i = 0; i < 105; i++) {
            hal_sleep_ms(10);
            int c = hal_uart_get(BOARD_SERIAL);
            if (c == 'b' || c == 'c')
                e = bq25895_boost(BOARD_BUS, c == 'b');
            if (c == 's')
                e = bq25895_ship(BOARD_BUS);
            quiet |= c == 'q';
        }
        bq25895_state s;
        bq25895_values v;
        if (!e)
            e = bq25895_look(BOARD_BUS, &s);
        if (!quiet && !e)
            e = bq25895_measured(BOARD_BUS, &v);
        if (!quiet && !e)
            e = bq25895_feed(BOARD_BUS);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            e = bq25895_start(BOARD_BUS, &CELL);
            continue;
        }
        say("in ", s.input);
        say(" charge ", s.charge);
        say(" faults ", s.faults);
        say(" limit ", s.input_limit_ma);
        say(s.limited ? " limited " : " free ", 0);
        if (!quiet) {
            say(" vin ", v.input_mv);
            say(" sys ", v.system_mv);
            say(" bat ", v.cell_mv);
            say(" mA ", v.charge_ma);
            say(" ts ", v.warmth_permille);
        }
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
