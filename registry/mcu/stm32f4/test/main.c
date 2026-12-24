#include "board.h"
#include "hal.h"
#include "hal_can.h"
#include "hal_encoder.h"
#include "hal_motor.h"
#include "hal_spi.h"
#include "hal_timer.h"

#include <stdbool.h>

/* More than one of the halves of the ordinary RAM has */
static uint32_t large[20000];
__attribute__((section(".ccm"))) static uint32_t near[16000];

static bool memory_is_good(void) {
    for (uint32_t i = 0; i < 20000; i++)
        large[i] = i * 2654435761u;
    for (uint32_t i = 0; i < 16000; i++)
        near[i] = ~(i * 2654435761u);
    for (uint32_t i = 0; i < 16000; i++)
        if (large[i] != ~near[i])
            return false;
    return large[19999] == 19999 * 2654435761u;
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

/* What the callback of the motor has counted and seen */
static volatile uint32_t periods, missed, seen[3];
static void step(void *context, const hal_motor_sample *now) {
    (void)context;
    periods++;
    missed += now->missed;
    seen[0] = now->current[0];
    seen[1] = now->current[1];
    seen[2] = now->input[0];
    hal_motor_duty(BOARD_DRIVE, 16384, 32768, 49151);
}

/* Two outputs that turn like an encoder, 2000 steps a second */
static volatile uint32_t steps;
static void turn(void *context) {
    (void)context;
    uint32_t phase = ++steps & 3;
    hal_pin_write(BOARD_TURN_A, phase == 1 || phase == 2);
    hal_pin_write(BOARD_TURN_B, phase >= 2);
}

static void starts_the_rest(void) {
    static const hal_motor_setup setup = {
        .pwm_hertz = 20000,
        .dead_time_ns = 500,
        .currents = 2,
        .inputs = 1,
        .current = {BOARD_LEVEL, BOARD_HALF},
        .input = {BOARD_LEVEL},
        .trip = HAL_NO_PIN,
    };
    hal_pin_mode(BOARD_TURN_A, HAL_OUT);
    hal_pin_mode(BOARD_TURN_B, HAL_OUT);
    hal_pwm_set(BOARD_TONE, 1000, 250);
    if (hal_encoder_init(BOARD_WHEEL, 4000) != HAL_OK || hal_every(2000, turn, NULL) != HAL_OK ||
        hal_motor_init(BOARD_DRIVE, &setup, step, NULL) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "does not start\r\n");
    hal_motor_on(BOARD_DRIVE, true);
}

/* SPI hears a line at rest; a frame goes from one CAN controller to the other and its answer back. */
static bool buses_are_good(void) {
    static const uint8_t out[8] = "anybody?";
    uint8_t in[8] = {0};
    if (hal_spi_init(BOARD_BUS, 10000000, 0) != HAL_OK)
        return false;
    hal_spi_exchange(BOARD_BUS, HAL_NO_PIN, out, in, sizeof in);
    for (uint32_t i = 0; i < sizeof in; i++)
        if (in[i] != 0xff)
            return false;
    if (hal_spi_exchange16(BOARD_BUS, HAL_NO_PIN, 0xbeef) != 0xffff)
        return false;
    if (hal_can_init(BOARD_LEFT, 500000, 0) != HAL_OK || hal_can_init(BOARD_RIGHT, 500000, 0) != HAL_OK ||
        hal_can_accept(BOARD_LEFT, 0x7654321, 0x1fffffff, true) != HAL_OK ||
        hal_can_accept(BOARD_RIGHT, 0x120, 0x7f0, false) != HAL_OK)
        return false;
    hal_can_frame frame = {.id = 0x123, .length = 4, .data = "left"}, got;
    if (hal_can_send(BOARD_LEFT, &frame) != HAL_OK)
        return false;
    for (uint32_t begin = hal_millis(); !hal_can_get(BOARD_RIGHT, &got);)
        if (hal_millis() - begin > 2)
            return false;
    if (got.id != 0x123 || got.length != 4 || got.data[3] != 't')
        return false;
    got.id = 0x7654321;
    got.extended = true;
    if (hal_can_send(BOARD_RIGHT, &got) != HAL_OK)
        return false;
    for (uint32_t begin = hal_millis(); !hal_can_get(BOARD_LEFT, &got);)
        if (hal_millis() - begin > 2)
            return false;
    return got.id == 0x7654321 && got.data[0] == 'l' && hal_can_status(BOARD_LEFT).send_errors == 0;
}

/* All in a line: millivolts at the pins, seen by main() and by the motor, and what has been counted */
static void reports(void) {
    uint32_t supply = hal_supply_mv(), read = hal_adc_read(BOARD_LEVEL);
    put_number("supply ", supply);
    put_number(" level ", (read * supply + 32767) / 65535);
    put_number(" motor ", (seen[0] * supply + 32767) / 65535);
    put_number(" ", (seen[1] * supply + 32767) / 65535);
    put_number(" ", (seen[2] * supply + 32767) / 65535);
    put_number(" missed ", missed);
    uint32_t lag = steps - hal_encoder_read(BOARD_WHEEL);
    hal_uart_puts(BOARD_SERIAL, lag % 4000 <= 1 ? " wheel good" : " wheel bad");
    static uint32_t was, since;
    uint32_t now = hal_micros(), count = periods;
    put_number(" hertz ", (uint32_t)(((uint64_t)(count - was) * 1000000 + (now - since) / 2) / (now - since)));
    was = count;
    since = now;
    hal_uart_puts(BOARD_SERIAL, buses_are_good() ? " buses good\r\n" : " buses bad\r\n");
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
    hal_uart_init(BOARD_FAR, 1000000);
    hal_uart_puts(BOARD_SERIAL, "ready after ");
    hal_uart_puts(BOARD_SERIAL, reasons[hal_reset_reason()]);
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    hal_uart_puts(BOARD_SERIAL, memory_is_good() ? "memory good\r\n" : "memory bad\r\n");
    starts_the_rest();
    bool key = false;
    for (uint32_t next = hal_millis() + 5;;) {
        /* What comes in goes round through both other ports before it is answered. */
        for (int got; (got = hal_uart_get(BOARD_SERIAL)) >= 0;)
            hal_uart_write(BOARD_NEAR, &(uint8_t){(uint8_t)got}, 1);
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
            hal_pin_write(BOARD_BLINK, !hal_pin_read(BOARD_BLINK));
        }
        hal_idle();
    }
}
