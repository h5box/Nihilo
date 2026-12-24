#include "ads1256_drv.h"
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
    hal_uart_puts(BOARD_SERIAL, "\r\n");
}
/* In 1/100000 of the full scale; to ten of these, for the circuit is computed no finer. */
static int32_t share(int32_t n) {
    return (int32_t)(((int64_t)n * 10000 + 4194304) >> 23) * 10;
}

int main(void) {
    const ads1256 adc = {BOARD_CS, BOARD_SCLK, BOARD_DIN, BOARD_DOUT, BOARD_DRDY};
    int32_t r = 0;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pwm_set(BOARD_CLOCK, 8000000, 500);
    hal_sleep_ms(2);
    int e = ads1256_start(&adc);
    if (!e)
        e = ads1256_set(&adc, ADS1256_X1, ADS1256_1000SPS, false);
    if (!e)
        e = ads1256_read(&adc, ADS1256_PAIR(0, ADS1256_COMMON), 5, &r);
    say(e ? "wrong " : "one ", e ? e : share(r));
    e = ads1256_set(&adc, ADS1256_X64, ADS1256_500SPS, true);
    if (!e)
        e = ads1256_read(&adc, ADS1256_PAIR(0, 1), 5, &r);
    say(e ? "wrong " : "difference ", e ? e : share(r));
    for (;;)
        hal_sleep_ms(1000);
}
