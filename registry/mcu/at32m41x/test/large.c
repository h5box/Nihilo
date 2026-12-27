/* The AT32M412: talks to a terminal, and passes on to the other chip what it hears. */
#include "board.h"
#include "hal.h"

static void put_number(uint32_t n) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do
        text[--at] = (char)('0' + n % 10);
    while (n /= 10);
    hal_uart_puts(BOARD_SERIAL, " ");
    hal_uart_puts(BOARD_SERIAL, text + at);
}

/* Millivolts at a pin */
static uint32_t volts(hal_adc in, uint32_t supply) {
    return (hal_adc_read(in) * supply + 32767) / 65535;
}

static void reports(void) {
    uint32_t supply = hal_supply_mv();
    hal_uart_puts(BOARD_SERIAL, "level");
    put_number(volts(BOARD_LEVEL, supply));
    put_number(volts(BOARD_AGAIN, supply));
    hal_uart_puts(BOARD_SERIAL, " supply");
    put_number(supply);
    hal_uart_puts(BOARD_SERIAL, "\r\n");
}

int main(void) {
    hal_pin_mode(BOARD_BLINK, HAL_OUT);
    hal_pin_mode(BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_LINK, 1000000);
    hal_uart_puts(BOARD_SERIAL, "ready\r\n");
    bool pressed = false;
    for (uint32_t next = hal_millis() + 5;;) {
        for (int got; (got = hal_uart_get(BOARD_SERIAL)) >= 0;)
            if (got == '?')
                reports();
            else if (got >= ' ')
                hal_uart_write(BOARD_LINK, &(uint8_t){(uint8_t)got}, 1);
        for (int got; (got = hal_uart_get(BOARD_LINK)) >= 0;)
            hal_uart_write(BOARD_SERIAL, &(uint8_t){(uint8_t)got}, 1);
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 5;
            hal_pin_write(BOARD_BLINK, !hal_pin_read(BOARD_BLINK));
            bool down = !hal_pin_read(BOARD_KEY);
            if (down && !pressed)
                hal_uart_puts(BOARD_SERIAL, "key\r\n");
            pressed = down;
        }
        hal_idle();
    }
}
