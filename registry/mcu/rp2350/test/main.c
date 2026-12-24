#include "board.h"
#include "hal.h"
#include "hal_timer.h"

#include <stdbool.h>

/* More than the eight striped banks have */
static uint32_t large[129000];

static bool memory_is_good(void) {
    const uint32_t n = sizeof large / sizeof *large;
    for (uint32_t i = 0; i < n; i += 7)
        large[i] = i * 2654435761u;
    for (uint32_t i = 0; i < n; i += 7)
        if (large[i] != i * 2654435761u)
            return false;
    return true;
}

static void put_number(const char *before, uint32_t n) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do
        text[--at] = (char)('0' + n % 10);
    while (n /= 10);
    hal_uart_puts(BOARD_SERIAL, before);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

/* A thousand times a second */
static volatile uint32_t beats;
static void beat(void *context) {
    (void)context;
    beats++;
    if (beats % 5 == 0)
        hal_pin_write(BOARD_BLINK, !hal_pin_read(BOARD_BLINK));
}

/* The other port hears itself, and floating-point hardware computes the voltages. */
static void reports(void) {
    float volts = (float)hal_adc_read(BOARD_LEVEL) * (3.3f / 65535);
    put_number("level ", (uint32_t)(volts * 1000 + 0.5f));
    volts = (float)hal_adc_read(BOARD_HALF) * (3.3f / 65535);
    put_number(" half ", (uint32_t)(volts * 1000 + 0.5f));
    static const char sent[] = "all that is sent comes back, also more than the FIFO holds";
    bool good = true;
    hal_uart_puts(BOARD_NEAR, sent);
    hal_sleep_ms(2);
    for (uint32_t i = 0; i < sizeof sent - 1; i++)
        good = good && hal_uart_get(BOARD_NEAR) == sent[i];
    hal_uart_puts(BOARD_SERIAL, good ? " mV near good\r\n" : " mV near bad\r\n");
}

int main(void) {
    static const char *const reasons[] = {[HAL_RESET_POWER] = "power",
                                          [HAL_RESET_PIN] = "pin",
                                          [HAL_RESET_WATCHDOG] = "watchdog",
                                          [HAL_RESET_SOFTWARE] = "software"};
    hal_pin_mode(BOARD_BLINK, HAL_OUT);
    hal_pin_mode(BOARD_KEY, HAL_IN);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_NEAR, 1000000);
    hal_uart_puts(BOARD_SERIAL, "ready after ");
    hal_uart_puts(BOARD_SERIAL, reasons[hal_reset_reason()]);
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    hal_uart_puts(BOARD_SERIAL, memory_is_good() ? "memory good\r\n" : "memory bad\r\n");
    hal_pwm_set(BOARD_TONE, 1000, 250);
    if (hal_every(1000, beat, NULL) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "no beat\r\n");
    hal_watchdog_start(50);
    static char line[32];
    uint32_t length = 0;
    bool key = false;
    for (;;) {
        for (int got; (got = hal_uart_get(BOARD_SERIAL)) >= 0;) {
            if (got != '\r') {
                if (length < sizeof line - 1)
                    line[length++] = (char)got;
                continue;
            }
            line[length] = 0;
            length = 0;
            if (line[0] == '?')
                reports();
            if (line[0] == '!')
                for (;;) { /* until the watchdog bites */
                }
            hal_uart_puts(BOARD_SERIAL, "heard ");
            hal_uart_puts(BOARD_SERIAL, line);
            hal_uart_puts(BOARD_SERIAL, "\r\n");
        }
        if (hal_pin_read(BOARD_KEY) != key) {
            key = !key;
            hal_uart_puts(BOARD_SERIAL, key ? "key 1\r\n" : "key 0\r\n");
        }
        hal_watchdog_feed();
        hal_idle();
    }
}
