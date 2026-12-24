#include "ads1220_drv.h"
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
static int32_t thousands(int32_t n) {
    return (n + (n < 0 ? -500 : 500)) / 1000;
}

int main(void) {
    const ads1220 adc = {BOARD_CS, BOARD_SCLK, BOARD_DIN, BOARD_DOUT, BOARD_DRDY};
    int32_t r = 0;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    int e = ads1220_start(&adc);
    if (e)
        say("no answer ", e);
    ads1220_set(&adc, ADS1220_IN01 | ADS1220_GAIN64, ADS1220_330SPS, ADS1220_REF0 | ADS1220_SWITCH, 0);
    e = ads1220_read(&adc, 10, &r);
    say(e ? "too late " : "bridge ", e ? e : thousands(r));
    /* The first current goes to AIN2. */
    ads1220_set(&adc, ADS1220_IN2 | ADS1220_ALONE, ADS1220_90SPS, ADS1220_REF_2V048 | ADS1220_1000UA, 3 << 5);
    e = ads1220_read(&adc, 20, &r);
    say(e ? "too late " : "resistor ", e ? e : thousands(r));
    ads1220_set(&adc, ADS1220_SUPPLY_4, ADS1220_1000SPS, ADS1220_REF_2V048 | ADS1220_1000UA, 3 << 5);
    e = ads1220_read(&adc, 20, &r);
    /* In mV: 4 * 2048 of 8388608. */
    say(e ? "too late " : "supply ", e ? e : (r + 512) / 1024);
    ads1220_set(&adc, 0, ADS1220_1000SPS | ADS1220_THERMOMETER, ADS1220_1000UA, 3 << 5);
    e = ads1220_read(&adc, 20, &r);
    say(e ? "too late " : "degrees ", e ? e : ads1220_centidegrees(r));
    for (;;)
        hal_sleep_ms(1000);
}
