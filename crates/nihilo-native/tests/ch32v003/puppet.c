/* puppet.c - firmware that calls the functions of hal.h as the test tells it, see calls.h.
 * It uses nothing but hal.h. */
#include "puppet.h"

#include "board.h"
#include "hal.h"

volatile uint32_t order, argument[ARGUMENTS], result;
uint8_t data[DATA];
uint32_t rounds;        /* of main() */
uint32_t starts = 41;   /* 42 when main() has begun, whatever was before */
volatile uint32_t busy; /* us that the interrupt of the SPI takes, which nobody else uses */

__attribute__((interrupt)) void SPI1_IRQHandler(void) {
    hal_delay_us(busy);
}

static uint32_t masked(uint32_t times, uint32_t us) {
    uint32_t start = hal_millis();
    __asm__ volatile(".option push\n.option arch, +zifencei\ncsrci mstatus, 8\nfence.i\n.option pop" : : : "memory");
    for (; us; us -= us < 1000 ? us : 1000) {
        hal_delay_us(us < 1000 ? us : 1000);
        hal_millis();
    }
    while (times--)
        hal_idle();
    uint32_t end = hal_millis();
    __asm__ volatile("csrsi mstatus, 8" : : : "memory");
    return end - start;
}

static uint8_t complement(void *state) {
    const uint8_t **at = state;
    return (uint8_t) ~*(*at)++;
}

static int pulses(uint32_t what, hal_pwm out, uint32_t n) {
    uint32_t zero = argument[3], one = argument[4], period = argument[5];
    const uint8_t *from = data;
    if (what == CALL_PULSES)
        return hal_pulses(out, data, n, zero, one, period);
    return hal_pulses_from(out, complement, &from, n, zero, one, period);
}

static uint32_t perform(uint32_t what, uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    hal_i2c bus = {(hal_pin)a, (hal_pin)b};
    hal_uart port = {(hal_pin)a, (hal_pin)b};
    hal_pwm out = {(hal_pin)a, (uint8_t)(b >> 8), (uint8_t)(b >> 4 & 15), (uint8_t)(b & 15)};
    switch (what) {
    case CALL_MILLIS:
        return hal_millis();
    case CALL_MICROS:
        return hal_micros();
    case CALL_DELAY_US:
        hal_delay_us(a);
        break;
    case CALL_SLEEP_MS:
        hal_sleep_ms(a);
        break;
    case CALL_PIN_MODE:
        hal_pin_mode((hal_pin)a, (hal_mode)b);
        break;
    case CALL_PIN_WRITE:
        hal_pin_write((hal_pin)a, b);
        break;
    case CALL_PIN_READ:
        return hal_pin_read((hal_pin)a);
    case CALL_I2C_INIT:
        hal_i2c_init(bus, c);
        break;
    case CALL_I2C_WRITE:
        return (uint32_t)hal_i2c_write(bus, (uint8_t)c, data, d);
    case CALL_I2C_READ:
        return (uint32_t)hal_i2c_read(bus, (uint8_t)c, data, d);
    case CALL_I2C_WRITE_READ:
        return (uint32_t)hal_i2c_write_read(bus, (uint8_t)c, data, d, data + d, argument[4]);
    case CALL_UART_INIT:
        hal_uart_init(port, c);
        break;
    case CALL_UART_WRITE:
        hal_uart_write(port, data, c);
        break;
    case CALL_UART_PUTS:
        hal_uart_puts(port, (const char *)data);
        break;
    case CALL_UART_GET:
        return (uint32_t)hal_uart_get(port);
    case CALL_UART_ALL: {
        uint32_t n = 0;
        for (int byte; n < DATA && (byte = hal_uart_get(port)) >= 0;)
            data[n++] = (uint8_t)byte;
        return n;
    }
    case CALL_PWM_SET:
        hal_pwm_set(out, c, d);
        break;
    case CALL_PULSES:
    case CALL_PULSES_FROM:
        return (uint32_t)pulses(what, out, c);
    case CALL_ADC_READ:
        return hal_adc_read((hal_adc){(hal_pin)a, (uint8_t)b});
    case CALL_SUPPLY_MV:
        return hal_supply_mv();
    case CALL_RESET_REASON:
        return hal_reset_reason();
    case CALL_WATCHDOG_START:
        hal_watchdog_start(a);
        break;
    case CALL_WATCHDOG_FEED:
        hal_watchdog_feed();
        break;
    case CALL_INTERRUPTS:
        return masked(0, a);
    case CALL_IDLE_MASKED:
        return masked(a, 0);
    case CALL_NOWHERE:
        ((void (*)(void))0x10000000)();
        break;
    case CALL_LOOP:
        for (;;) {
        }
    }
    return 0;
}

int main(void) {
    starts++;
    while (order != CALL_RETURN) {
        rounds++;
        if (order) {
            result = perform(order, argument[0], argument[1], argument[2], argument[3]);
            order = CALL_NOTHING;
        }
        hal_idle();
    }
    return 0;
}
