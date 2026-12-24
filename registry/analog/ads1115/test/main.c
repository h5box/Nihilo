#include "ads1115_drv.h"
#include "board.h"
#include "hal.h"

static void show(const char *name, ads1115_input input, ads1115_range range, ads1115_rate rate) {
    char text[16];
    int at = sizeof text;
    int32_t v = 0;
    int e = ads1115_read(BOARD_BUS, BOARD_ADC_ADDRESS, input, range, rate, &v);
    uint32_t left = v < 0 ? -(uint32_t)v : (uint32_t)v;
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
    hal_sleep_ms(2);
    for (;;) {
        show("0:", ADS1115_IN0, ADS1115_2V048, ADS1115_64SPS);
        show("1:", ADS1115_IN1, ADS1115_2V048, ADS1115_128SPS);
        show("2:", ADS1115_IN2, ADS1115_2V048, ADS1115_860SPS);
        show("0-1:", ADS1115_0_1, ADS1115_0V256, ADS1115_860SPS);
        hal_uart_puts(BOARD_SERIAL, "\n");
        hal_sleep_ms(20);
    }
}
