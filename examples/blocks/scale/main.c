/* Answers `?` on the bus with what the load cell gives, in millionths of what feeds it, or with why it cannot. */
#include "board.h"
#include "bridge_adc_drv.h"
#include "hal.h"

/* 1/256 V/V are 8388608 steps. */
#define STEPS 2147

static void number(int32_t value) {
    char text[16];
    int at = sizeof text;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[--at] = 0;
    text[--at] = '\n';
    text[--at] = ' ';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_BUS, "uV/V ");
    hal_uart_puts(BOARD_BUS, text + at);
}

int main(void) {
    static bridge_adc cell;
    int32_t steps = 0;
    bool measured = false;
    hal_init();
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_uart_init(BOARD_BUS, 115200);
    bridge_adc_init(&cell, BOARD_SCK, BOARD_DOUT);
    for (;;) {
        if (bridge_adc_ready(&cell))
            measured = bridge_adc_read(&cell, BRIDGE_A_128, &steps) == HAL_OK;
        if (hal_uart_get(BOARD_BUS) != '?')
            continue;
        hal_pin_write(BOARD_TALK, true);
        if (!measured)
            hal_uart_puts(BOARD_BUS, "nothing yet \n");
        else if (steps >= 8388607 || steps <= -8388607)
            hal_uart_puts(BOARD_BUS, "end of range \n");
        else
            number((steps + (steps < 0 ? -STEPS / 2 : STEPS / 2)) / STEPS);
        /* Two characters are still on their way: 174 us. */
        hal_delay_us(200);
        hal_pin_write(BOARD_TALK, false);
    }
}
