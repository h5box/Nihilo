#include "board.h"
#include "mcp3421_drv.h"

static void show(const char *name, mcp3421_bits bits, mcp3421_gain gain) {
    char text[16];
    int at = sizeof text;
    int32_t v = 0;
    int e = mcp3421_read(BOARD_BUS, BOARD_ADC_ADDRESS, bits, gain, &v);
    uint32_t left = ((uint32_t)(v < 0 ? -v : v) + 5000) / 10000;
    text[--at] = 0;
    text[--at] = ' ';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (v < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, name);
    hal_uart_puts(BOARD_SERIAL, e ? "error " : text + at);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    show("x8 ", MCP3421_18BIT, MCP3421_X8);
    show("x1 ", MCP3421_12BIT, MCP3421_X1);
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
