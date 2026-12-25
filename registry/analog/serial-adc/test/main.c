/* Reads all channels over and over, and the load cell converter whenever it has something. */
#include "board.h"
#include "bridge_adc_drv.h"
#include "mcp3008.h"

static void put_number(int32_t n) {
    char text[12];
    int at = sizeof text;
    uint32_t rest = n < 0 ? 0u - (uint32_t)n : (uint32_t)n;
    text[--at] = 0;
    do
        text[--at] = (char)('0' + rest % 10);
    while (rest /= 10);
    if (n < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    const mcp3008 adc = {BOARD_ADC_CS, BOARD_ADC_CLK, BOARD_ADC_DIN, BOARD_ADC_DOUT};
    const mcp3008 fine = {BOARD_FINE_CS, BOARD_ADC_CLK, BOARD_ADC_DIN, BOARD_FINE_DOUT};
    static const bridge_adc_input inputs[] = {BRIDGE_A_64, BRIDGE_B_32, BRIDGE_A_128};
    bridge_adc cell;
    int which = 0;
    hal_uart_init(BOARD_SERIAL, 115200);
    mcp3008_init(&adc);
    mcp3008_init(&fine);
    bridge_adc_init(&cell, BOARD_CELL_SCK, BOARD_CELL_DOUT);
    hal_uart_puts(BOARD_SERIAL, "start\n");
    for (;;) {
        for (int i = 0; i < 8; i++) {
            hal_uart_puts(BOARD_SERIAL, i ? " " : "V=");
            put_number(mcp3008_read(&adc, i));
        }
        hal_uart_puts(BOARD_SERIAL, " D=");
        put_number(mcp3008_read_pair(&adc, 2));
        hal_uart_puts(BOARD_SERIAL, " E=");
        put_number(mcp3008_read(&adc, 8));
        hal_uart_puts(BOARD_SERIAL, "\n");
        for (int i = 0; i < 8; i++) {
            hal_uart_puts(BOARD_SERIAL, i ? " " : "W=");
            put_number(mcp3208_read(&fine, i));
        }
        hal_uart_puts(BOARD_SERIAL, " D=");
        put_number(mcp3208_read_pair(&fine, 2));
        hal_uart_puts(BOARD_SERIAL, "\n");
        /* A result has to be fetched before the next one comes, so it is looked for often. */
        while (!bridge_adc_ready(&cell))
            hal_delay_us(50);
        int32_t value;
        if (bridge_adc_read(&cell, inputs[which % 3], &value) == HAL_OK) {
            /* what was chosen two results ago */
            hal_uart_puts(BOARD_SERIAL, which % 3 == 0 ? "A128=" : which % 3 == 1 ? "A64=" : "B32=");
            put_number(value / 100);
            hal_uart_puts(BOARD_SERIAL, "\n");
            which++;
        }
    }
}
