/* Says twenty times a second what the charger is about. A letter from outside: 5, 5 V back to the input; 2, 28 V; 4, 48
 * V; c, back; x, no charge; t, it takes 2 A. */
#include "board.h"
#include "bq25756_drv.h"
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
    static const uint8_t AT[] = {0x00, 0x02, 0x06, 0x08, 0x0a, 0x0c, 0x10, 0x12,
                                 0x14, 0x17, 0x19, 0x1b, 0x2b, 0x3d, 0x62};
    hal_uart_puts(BOARD_SERIAL, "regs");
    for (unsigned i = 0; i < sizeof AT; i++) {
        bool wide = AT[i] < 0x14;
        uint8_t in[2] = {0, 0};
        if (hal_i2c_write_read(BOARD_BUS, BOARD_U_ADDRESS, &AT[i], 1, in, wide ? 2 : 1) < 0)
            hal_uart_puts(BOARD_SERIAL, " ERR");
        hal_uart_puts(BOARD_SERIAL, " ");
        for (int k = wide; k >= 0; k--) {
            char text[3] = {"0123456789abcdef"[in[k] >> 4], "0123456789abcdef"[in[k] & 15], 0};
            hal_uart_puts(BOARD_SERIAL, text);
        }
    }
    hal_uart_puts(BOARD_SERIAL, "\n");
}

static int obey(int c) {
    static const bq25756_limits LESS = {.charge_ma = 2000, .input_mv = 20000};
    switch (c) {
    case '5':
        return bq25756_reverse(BOARD_BUS, 5000, 6000);
    case '2':
        return bq25756_reverse(BOARD_BUS, 28000, 6000);
    case '4':
        return bq25756_reverse(BOARD_BUS, 48000, 6000);
    case 'c':
        return bq25756_reverse(BOARD_BUS, 0, 0);
    case 'x':
        return bq25756_charge_on(BOARD_BUS, false);
    case 't':
        return bq25756_start(BOARD_BUS, &LESS);
    default:
        return 0;
    }
}

int main(void) {
    static const bq25756_limits NONE = {0};
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    say_registers();
    int e = bq25756_start(BOARD_BUS, &NONE);
    for (;;) {
        bq25756_state s;
        bq25756_values v;
        if (!e)
            e = bq25756_measure(BOARD_BUS);
        for (int i = 0; i < 38; i++) {
            hal_sleep_ms(1);
            int c = hal_uart_get(BOARD_SERIAL);
            if (c >= 0 && !e)
                e = obey(c);
        }
        if (!e)
            e = bq25756_look(BOARD_BUS, &s);
        if (!e)
            e = bq25756_measured(BOARD_BUS, &v);
        if (!e)
            e = bq25756_feed(BOARD_BUS);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            e = bq25756_start(BOARD_BUS, &NONE);
            continue;
        }
        say(s.input ? "in" : "none", s.limited);
        say(s.reverse ? " back " : " charge ", s.charge);
        say(" faults ", s.faults);
        say(" warmth ", s.warmth);
        say(" vac ", (int32_t)v.input_mv);
        say(" mA ", v.input_ma);
        say(" bat ", (int32_t)v.battery_mv);
        /* To a tenth of an ampere, which is what the loop holds. */
        say(" mA ", (v.battery_ma + (v.battery_ma < 0 ? -50 : 50)) / 100 * 100);
        say(" ts ", v.warmth_permille);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
