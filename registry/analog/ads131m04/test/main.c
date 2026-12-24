#include "ads131m04_drv.h"
#include "board.h"

static void say(const char *what, int32_t n) {
    char text[12];
    int i = sizeof text - 1;
    uint32_t left = n < 0 ? 0u - (uint32_t)n : (uint32_t)n;
    text[i] = 0;
    do {
        text[--i] = (char)('0' + left % 10);
        left /= 10;
    } while (left);
    if (n < 0)
        text[--i] = '-';
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, text + i);
}
/* In thousandths of the full scale: the circuit is computed to some uV. */
static int32_t share(int32_t n) {
    return (int32_t)(((int64_t)n * 1000 + 4194304) >> 23);
}

int main(void) {
    const ads131m04 adc = {BOARD_CS, BOARD_SCLK, BOARD_DIN, BOARD_DOUT, BOARD_DRDY};
    static const uint8_t gains[4] = {ADS131M04_X1, ADS131M04_X1, ADS131M04_X32, ADS131M04_X4};
    int32_t r[4];
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pwm_set(BOARD_CLOCK, 8000000, 500);
    int e = ads131m04_start(&adc);
    if (!e)
        e = ads131m04_source(&adc, 3, ADS131M04_PLUS);
    if (!e)
        e = ads131m04_set(&adc, ADS131M04_500SPS, gains);
    if (!e)
        e = ads131m04_read(&adc, 5, r);
    if (e)
        say("wrong ", e);
    for (int i = 0; i < 4 && !e; i++)
        say(i ? " " : "", share(r[i]));
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
