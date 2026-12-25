/* 5 V when it starts. A letter from outside: 9, 9 V; t, 12 V; 2, 20 V; 3, 3 A at most; c, 0.7 V more for the cable; f,
 * pulses at every load, which the driver has no word for; 0, off; 1, on; s, says how it is. */
#include "board.h"
#include "hal.h"
#include "tps55288_drv.h"

static void say(const char *what, int32_t value) {
    char text[12], *p = text + sizeof text;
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

static int tell(void) {
    tps55288_state s;
    int e = tps55288_look(BOARD_BUS, &s);
    if (e)
        return e;
    say("faults ", s.faults);
    hal_uart_puts(BOARD_SERIAL, s.both ? " both\n" : s.boosts ? " boosts\n" : " bucks\n");
    return 0;
}

static int obey(int c) {
    static const uint8_t FORCED[] = {0x06, 0xa3};
    switch (c) {
    case '9':
        return tps55288_set_volts(BOARD_BUS, 9000);
    case 't':
        return tps55288_set_volts(BOARD_BUS, 12000);
    case '2':
        return tps55288_set_volts(BOARD_BUS, 20000);
    case '3':
        return tps55288_set_amps(BOARD_BUS, 3000);
    case 'c':
        return tps55288_set_cable(BOARD_BUS, 7);
    case 'f':
        return hal_i2c_write(BOARD_BUS, BOARD_U_ADDRESS, FORCED, sizeof FORCED);
    case '0':
        return tps55288_on(BOARD_BUS, false);
    case '1':
        return tps55288_on(BOARD_BUS, true);
    case 's':
        return tell();
    default:
        return 0;
    }
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(1);
    int e = tps55288_set_volts(BOARD_BUS, 5000);
    if (!e)
        e = tps55288_on(BOARD_BUS, true);
    for (;;) {
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
        }
        int c = hal_uart_get(BOARD_SERIAL);
        e = c >= 0 ? obey(c) : 0;
        hal_sleep_ms(1);
    }
}
