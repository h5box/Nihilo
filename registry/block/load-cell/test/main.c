/* Says how many uV/V the bridge gives. */
#include "board.h"
#include "bridge_adc_drv.h"
#include "hal.h"

static void say(int32_t value) {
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
    hal_uart_puts(BOARD_SERIAL, "uV/V ");
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    static bridge_adc cell;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    bridge_adc_init(&cell, BOARD_SCK, BOARD_DOUT);
    for (;;) {
        int32_t steps;
        while (!bridge_adc_ready(&cell))
            ;
        if (bridge_adc_read(&cell, BRIDGE_A_128, &steps) != HAL_OK)
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        else if (steps >= 8388607 || steps <= -8388607)
            hal_uart_puts(BOARD_SERIAL, "end of range\n");
        else
            /* 8388608 steps are 1/256 V/V */
            say((steps + (steps < 0 ? -1074 : 1074)) / 2147);
    }
}
