/* hal.h - what portable firmware and drivers are written against.
 *
 * Applications include "board.h", which Nihilo generates from the hardware
 * source: every function wired up there, say `mcu.pwm(buzz)`, becomes a handle
 * called BOARD_BUZZ. Pins, peripherals and remapping therefore exist in one
 * place only. Each microcontroller package implements this header.
 *
 * Handles are small values, passed by value. Functions that can fail return 0
 * or a negative HAL_E* code.
 */
#ifndef HAL_H
#define HAL_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "hal_mcu.h" /* hal_pin, hal_i2c, hal_uart, hal_pwm, hal_adc and the HAL_* constructors */

enum {
    HAL_OK = 0,
    HAL_ENACK = -1,    /* nobody answers to this address, or refuses a byte */
    HAL_ETIMEOUT = -2, /* the clock line is stuck */
    HAL_EBUS = -3,     /* the bus is not free, or somebody else drives it */
    HAL_EDATA = -4,    /* a checksum is wrong */
};

/* Clocks, time base, pin remapping. main() is entered after this ran. */
void hal_init(void);

/* Milliseconds and microseconds since start; both wrap around. */
uint32_t hal_millis(void);
uint32_t hal_micros(void);
/* Core stays busy. */
void hal_delay_us(uint32_t us);
/* Core sleeps for at least `ms` and up to one more; interrupts keep being served. */
void hal_sleep_ms(uint32_t ms);
/* Core sleeps until the next interrupt of any kind. */
void hal_idle(void);

typedef enum {
    HAL_IN,
    HAL_IN_PULLUP,
    HAL_IN_PULLDOWN,
    HAL_OUT,
    HAL_OUT_OPEN_DRAIN,
    HAL_ANALOG,
} hal_mode;

void hal_pin_mode(hal_pin pin, hal_mode mode);
void hal_pin_write(hal_pin pin, bool high);
bool hal_pin_read(hal_pin pin);

/* I2C controller. A transfer that stalls is given up after a few ms and the
 * bus is freed by clocking out whatever a target still holds. A transfer that
 * finds the bus held, for example after a reset in the middle of another one,
 * frees it first and then carries on: HAL_EBUS and HAL_ETIMEOUT mean that this
 * was not possible. */
void hal_i2c_init(hal_i2c bus, uint32_t hertz);
int hal_i2c_write(hal_i2c bus, uint8_t address, const uint8_t *data, size_t n);
int hal_i2c_read(hal_i2c bus, uint8_t address, uint8_t *data, size_t n);

/* Receiving is interrupt driven with a small ring buffer; sending waits. */
void hal_uart_init(hal_uart port, uint32_t baud);
void hal_uart_write(hal_uart port, const void *data, size_t n);
void hal_uart_puts(hal_uart port, const char *text);
/* Next received byte, or -1. */
int hal_uart_get(hal_uart port);

/* Square wave; duty in 1/1000. A frequency or duty of 0 parks the output at
 * its inactive level. Outputs on one timer share the frequency of the latest
 * call. */
void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t duty_permille);

/* One conversion against the supply, scaled to 0..65535. */
uint16_t hal_adc_read(hal_adc in);
/* The supply itself, measured through the internal reference, millivolts. */
uint32_t hal_supply_mv(void);

/* Why the chip last started. */
typedef enum { HAL_RESET_POWER, HAL_RESET_PIN, HAL_RESET_WATCHDOG, HAL_RESET_SOFTWARE } hal_reset_cause;
hal_reset_cause hal_reset_reason(void);

/* Independent watchdog. Once started it cannot be stopped. */
void hal_watchdog_start(uint32_t ms);
void hal_watchdog_feed(void);

#endif
