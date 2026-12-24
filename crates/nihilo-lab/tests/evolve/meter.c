/* Measures the supply through a divider and says what it found, once. */
#include "board.h"
#include "hal.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    uint32_t start = hal_millis();
    while (hal_millis() - start < 20) {
    }
    uint32_t pin = (uint32_t)hal_adc_read(BOARD_SENSE) * hal_supply_mv() >> 16;
    uint32_t tenths = (pin * ((BOARD_TOP_OHMS + BOARD_BOTTOM_OHMS) / 100) / (BOARD_BOTTOM_OHMS / 100) + 50) / 100;
    char line[] = "V=0.0\n";
    line[2] = (char)('0' + tenths / 10 % 10);
    line[4] = (char)('0' + tenths % 10);
    hal_uart_puts(BOARD_SERIAL, line);
    for (;;) {
        hal_idle();
    }
}
