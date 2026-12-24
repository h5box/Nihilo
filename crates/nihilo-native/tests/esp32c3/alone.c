/* A CAN controller whose TX and RX are one pin: it hears itself, and nobody
 * acknowledges. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_can.h"
#include "hal_timer.h"

static void number(uint32_t value) {
    char text[8];
    int at = sizeof text;
    text[--at] = 0;
    do
        text[--at] = (char)('0' + value % 10);
    while (value /= 10);
    text[--at] = ' ';
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    static const hal_can bus = {HAL_IO5, HAL_IO5};
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_can_init(bus, 250000, 0);
    IO_MUX_GPIO(HAL_IO5) |= FUN_IE;
    hal_delay_us(1000);
    hal_can_frame f = {.id = 0x123, .length = 8, .data = {1, 2, 3, 4, 5, 6, 7, 8}};
    static uint8_t errors[64];
    hal_can_send(bus, &f);
    uint32_t from = hal_cycles();
    for (uint32_t i = 0; i < sizeof errors; i++) {
        while (hal_cycles() - from < 80 * 160 * i) { /* 40 bits */
        }
        errors[i] = (uint8_t)hal_can_status(bus).send_errors;
    }
    hal_uart_puts(BOARD_SERIAL, "errors");
    for (uint32_t i = 0; i < sizeof errors; i++)
        number(errors[i]);
    hal_sleep_ms(50);
    hal_can_health h = hal_can_status(bus);
    hal_uart_puts(BOARD_SERIAL, "\r\nlater");
    number((uint32_t)h.state);
    number(h.send_errors);
    number(h.receive_errors);
    hal_uart_puts(BOARD_SERIAL, "\r\ndone\r\n");
    for (;;)
        hal_idle();
}
