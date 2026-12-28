#include "board.h"
#include "hal.h"
#include "hal_encoder.h"
#include "hal_spi.h"
#include "hal_timer.h"

#include <stdbool.h>

/* Most of the RAM */
static uint32_t large[4000];

static bool memory_is_good(void) {
    for (uint32_t i = 0; i < 4000; i++)
        large[i] = i * 2654435761u;
    for (uint32_t i = 0; i < 4000; i++)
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

/* Two outputs that turn like an encoder, 2000 steps a second */
static volatile uint32_t steps;
static void turn(void *context) {
    (void)context;
    uint32_t phase = ++steps & 3;
    hal_pin_write(BOARD_TURN_A, phase == 1 || phase == 2);
    hal_pin_write(BOARD_TURN_B, phase >= 2);
}

/* SPI hears a line at rest. */
static bool bus_is_good(void) {
    static const uint8_t out[8] = "anybody?";
    uint8_t in[8] = {0};
    if (hal_spi_init(BOARD_BUS, 10000000, 0) != HAL_OK)
        return false;
    hal_spi_exchange(BOARD_BUS, HAL_NO_PIN, out, in, sizeof in);
    for (uint32_t i = 0; i < sizeof in; i++)
        if (in[i] != 0xff)
            return false;
    return hal_spi_exchange16(BOARD_BUS, HAL_NO_PIN, 0xbeef) == 0xffff;
}

/* All in a line: millivolts at the pins, and what has been counted */
static void reports(void) {
    uint32_t supply = hal_supply_mv();
    put_number("supply ", supply);
    put_number(" level ", (hal_adc_read(BOARD_LEVEL) * supply + 32767) / 65535);
    put_number(" half ", (hal_adc_read(BOARD_HALF) * supply + 32767) / 65535);
    uint32_t lag = steps - hal_encoder_read(BOARD_WHEEL);
    hal_uart_puts(BOARD_SERIAL, lag % 4000 <= 1 ? " wheel good" : " wheel bad");
    hal_uart_puts(BOARD_SERIAL, bus_is_good() ? " bus good\r\n" : " bus bad\r\n");
}

int main(void) {
    static const char *const reasons[] = {[HAL_RESET_POWER] = "power",
                                          [HAL_RESET_PIN] = "pin",
                                          [HAL_RESET_WATCHDOG] = "watchdog",
                                          [HAL_RESET_SOFTWARE] = "software"};
    /* A program may call it once more, while the PLL runs. That is no other reason to have started. */
    hal_init();
    hal_pin_mode(BOARD_BLINK, HAL_OUT);
    hal_pin_mode(BOARD_KEY, HAL_IN);
    hal_pin_mode(BOARD_TURN_A, HAL_OUT);
    hal_pin_mode(BOARD_TURN_B, HAL_OUT);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_NEAR, 1000000);
    hal_uart_init(BOARD_FAR, 1000000);
    hal_uart_puts(BOARD_SERIAL, "ready after ");
    hal_uart_puts(BOARD_SERIAL, reasons[hal_reset_reason()]);
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    hal_uart_puts(BOARD_SERIAL, memory_is_good() ? "memory good\r\n" : "memory bad\r\n");
    hal_pwm_set(BOARD_TONE, 1000, 250);
    hal_pwm_set(BOARD_OTHER, 1000, 750);
    if (hal_encoder_init(BOARD_WHEEL, 4000) != HAL_OK || hal_every(2000, turn, NULL) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "does not start\r\n");
    bool key = false;
    for (uint32_t next = hal_millis() + 5;;) {
        for (int got; (got = hal_uart_get(BOARD_SERIAL)) >= 0;)
            hal_uart_write(BOARD_NEAR, &(uint8_t){(uint8_t)got}, 1);
        /* What comes in goes round through both other ports before it is answered. */
        for (int got; (got = hal_uart_get(BOARD_FAR)) >= 0;)
            hal_uart_write(BOARD_FAR, &(uint8_t){(uint8_t)got}, 1);
        static char line[32];
        static uint32_t length;
        for (int got; (got = hal_uart_get(BOARD_NEAR)) >= 0;) {
            if (got != '\r') {
                if (length < sizeof line - 1)
                    line[length++] = (char)got;
                continue;
            }
            line[length] = 0;
            length = 0;
            if (line[0] == '?')
                reports();
            hal_uart_puts(BOARD_SERIAL, "heard ");
            hal_uart_puts(BOARD_SERIAL, line);
            hal_uart_puts(BOARD_SERIAL, "\r\n");
        }
        if (hal_pin_read(BOARD_KEY) != key) {
            key = !key;
            hal_uart_puts(BOARD_SERIAL, key ? "key 1\r\n" : "key 0\r\n");
        }
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 5;
            static bool on;
            hal_pin_write(BOARD_BLINK, on = !on);
        }
        hal_idle();
    }
}
