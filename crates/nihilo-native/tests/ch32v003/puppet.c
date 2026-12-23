/* puppet.c - firmware that calls the functions of hal.h as the test tells it, see calls.h.
 * It uses nothing but hal.h. */
#include "puppet.h"

#include "board.h"
#include "hal.h"

volatile uint32_t order, argument[ARGUMENTS], result;
uint8_t data[DATA];
uint32_t rounds;      /* of main() */
uint32_t starts = 41; /* 42 when main() has begun, whatever was before */

static uint32_t masked(uint32_t times, uint32_t us) {
    uint32_t start = hal_millis();
    __asm__ volatile("csrci mstatus, 8" : : : "memory");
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

static uint32_t perform(uint32_t what, uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    hal_i2c bus = {(hal_pin)a, (hal_pin)b};
    hal_uart port = {(hal_pin)a, (hal_pin)b};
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
    case CALL_IDLE:
        hal_idle();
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
        hal_pwm_set((hal_pwm){(hal_pin)a, (uint8_t)(b >> 8), (uint8_t)(b >> 4 & 15), (uint8_t)(b & 15)}, c, d);
        break;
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
