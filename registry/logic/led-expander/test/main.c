#include "aw9523b_drv.h"
#include "board.h"
#include "hal.h"

#define ADDRESS BOARD_U_ADDRESS
enum { FULL = 7, HALF = 8, OUT = 14, KEY = 15 };

int main(void) {
    int e;
    uint16_t pins = 0;
    hal_init();
    hal_i2c_init(BOARD_BUS, 400000);
    hal_uart_init(BOARD_SERIAL, 115200);
    e = aw9523b_start(BOARD_BUS, ADDRESS);
    if (!e)
        e = aw9523b_inputs(BOARD_BUS, ADDRESS, 1u << KEY);
    /* Before the outputs: a pin that goes low as an output sinks all that the LED lets through. */
    if (!e)
        e = aw9523b_leds(BOARD_BUS, ADDRESS, 1u << FULL | 1u << HALF);
    if (!e)
        e = aw9523b_write(BOARD_BUS, ADDRESS, 1u << OUT);
    if (!e)
        e = aw9523b_led(BOARD_BUS, ADDRESS, FULL, 255);
    if (!e)
        e = aw9523b_led(BOARD_BUS, ADDRESS, HALF, 64);
    if (!e)
        e = aw9523b_read(BOARD_BUS, ADDRESS, &pins);
    hal_uart_puts(BOARD_SERIAL, !e && pins >> KEY & 1 ? "ready\r\n" : "no answer\r\n");
    while (hal_pin_read(BOARD_IRQ))
        hal_sleep_ms(1);
    e = aw9523b_read(BOARD_BUS, ADDRESS, &pins);
    if (!e)
        e = aw9523b_led(BOARD_BUS, ADDRESS, FULL, 128);
    if (!e)
        e = aw9523b_write(BOARD_BUS, ADDRESS, 0);
    hal_uart_puts(BOARD_SERIAL, !e && !(pins >> KEY & 1) && hal_pin_read(BOARD_IRQ) ? "key down\r\n" : "wrong\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
