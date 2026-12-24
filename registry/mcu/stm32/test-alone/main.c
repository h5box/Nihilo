/* Says why it started and what the divider gives, then answers `?` with what a sensor on
 * the bus measures and each other letter with the next one. */
#include "board.h"
#include "hal.h"
#include "sht40_drv.h"

static void number(uint32_t value) {
    char text[11];
    int at = sizeof text;
    text[--at] = 0;
    do
        text[--at] = (char)('0' + value % 10);
    while (value /= 10);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

static void measure(void) {
    sht40_sample got;
    int e = sht40_read(BOARD_BUS, BOARD_ENV_ADDRESS, &got);
    hal_uart_puts(BOARD_SERIAL, e ? "ERR" : got.centi_celsius < 0 ? "T=-" : "T=");
    number((uint32_t)(e ? -e : got.centi_celsius < 0 ? -got.centi_celsius : got.centi_celsius));
    hal_uart_puts(BOARD_SERIAL, "\n");
}

int main(void) {
    static const char *const causes[] = {
        [HAL_RESET_POWER] = "power",
        [HAL_RESET_PIN] = "pin",
        [HAL_RESET_WATCHDOG] = "watchdog",
        [HAL_RESET_SOFTWARE] = "software",
    };
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "start ");
    hal_uart_puts(BOARD_SERIAL, causes[hal_reset_reason()]);
    hal_uart_puts(BOARD_SERIAL, "\nlevel ");
    hal_sleep_ms(5); /* the divider has settled */
    number(((uint32_t)hal_adc_read(BOARD_LEVEL) * 1000 + 32768) / 65536);
    hal_uart_puts(BOARD_SERIAL, "\n");
    hal_pwm_set(BOARD_WAVE, 10000, 250);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (;;) {
        int c = hal_uart_get(BOARD_SERIAL);
        if (c == '!')
            *(volatile uint32_t *)0xe000ed0c = 0x05fa0004; /* AIRCR: SYSRESETREQ */
        if (c == '#') {
            hal_watchdog_start(20);
            for (;;) {
            }
        }
        if (c == '?') {
            measure();
        } else if (c >= 0) {
            c++;
            hal_uart_write(BOARD_SERIAL, &(char){(char)c}, 1);
        } else {
            hal_idle();
        }
    }
}
