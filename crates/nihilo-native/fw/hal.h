/* hal.h - what portable firmware and drivers are written against.
 *
 * Applications include "board.h", which Nihilo generates from the hardware
 * source: every function wired up there, say `mcu.pwm(buzz)`, becomes a handle
 * called BOARD_BUZZ. Pins, peripherals and remapping therefore exist in one
 * place only. Each microcontroller package implements this header.
 *
 * There is no C library. Words and numbers as text, memcpy and its kind are in hal_text.h.
 *
 * Handles are small values, passed by value. Functions that can fail return 0
 * or a negative HAL_E* code.
 */
#ifndef HAL_H
#define HAL_H

#define NIHILO_API 1 /* what a source, a package and C are written against: `nihilo = 1` in nihilo.toml */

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
    HAL_ERANGE = -5,   /* this chip cannot do it with these numbers */
    HAL_ELATE = -6,    /* an interrupt kept the core away for too long */
};

/* Clocks, time base, pin remapping. main() is entered after this ran. */
void hal_init(void);

/* Milliseconds and microseconds since start; they begin anew at 0 after 49.7 days and after 72 minutes. So compare how
 * much time has gone by, hal_millis() - since >= 500, and never two moments with each other. */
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
 * was not possible. The clock is the fastest that is not above `hertz` and not above 400 kHz, which is what
 * the pull-ups of `mcu.i2c()` are made for; below 21 kHz some chips stay at that. */
void hal_i2c_init(hal_i2c bus, uint32_t hertz);
int hal_i2c_write(hal_i2c bus, uint8_t address, const uint8_t *data, size_t n);
int hal_i2c_read(hal_i2c bus, uint8_t address, uint8_t *data, size_t n);
/* Writes `out` and then reads `in` with a repeated START, so nobody comes in between. This is
 * how most sensors are asked for the contents of a register. */
int hal_i2c_write_read(hal_i2c bus, uint8_t address, const uint8_t *out, size_t n, uint8_t *in, size_t m);

/* Receiving is interrupt driven with a small ring buffer. Sending waits only until the last byte has found room in the
 * hardware: when hal_uart_write() returns, up to 129 characters are still to go out (two on chips without a FIFO, 9 on
 * the STM32G4, 33 on the RP2350, 129 on the ESP32-C3). Whoever turns a transceiver around takes hal_half.h, which waits
 * for the last stop bit; so does hal_uart_format(), also with the frame that is set. */
void hal_uart_init(hal_uart port, uint32_t baud);
void hal_uart_write(hal_uart port, const void *data, size_t n);
void hal_uart_puts(hal_uart port, const char *text);
/* Next received byte, or -1. */
int hal_uart_get(hal_uart port);
/* Another frame than the one that hal_uart_init() sets, 8 bits of data, no parity and one stop bit: `parity` is 'N',
 * 'E' for even or 'O' for odd, and `stop_bits` 1 or 2. Modbus wants 'E' and 1. What has been written goes out first,
 * in the old frame. HAL_ERANGE: anything else, or the port is not at work. */
int hal_uart_format(hal_uart port, char parity, int stop_bits);
/* Bytes dropped since hal_uart_init() because their parity or stop bit was wrong. */
uint32_t hal_uart_damaged(hal_uart port);
/* Lets go of the port, until hal_uart_init() begins anew. What has been written goes out first. Then both pins are
 * inputs with a resistor to ground: a line at rest is high, and through it a chip whose supply has been switched off
 * lives on. What has come in can still be fetched; what is written is dropped. */
void hal_uart_stop(hal_uart port);

/* Square wave; duty in 1/1000. A frequency or duty of 0 parks the output at
 * its inactive level. Outputs on one timer share the frequency of the latest
 * call. */
void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t duty_permille);

/* Sends bytes as pulses, the way addressable lamps want them: every bit, the most
 * significant of a byte first, takes `period_ns` and begins with a pulse of `zero_ns` or
 * `one_ns`. Before the first and after the last one the output has its inactive level.
 * Returns when the last period is over.
 *
 * The hardware measures the times, so interrupts may stay on and never change a pulse. But
 * after one that takes longer than hal_mcu.h says, pulses for the wrong bits have been sent:
 * HAL_ELATE, and everything has to be sent again. With HAL_ERANGE nothing was sent.
 *
 * Other outputs on the same timer finish the period they are in and stay at their inactive
 * level meanwhile; then all of them, `out` too, go on with what hal_pwm_set() told them last.
 * With n = 0 the others notice nothing, and an `out` that nobody has used yet gets its
 * inactive level.
 *
 * A chip whose hardware cannot do this has neither of these functions, and firmware that
 * calls one does not build for it. Where they are, hal_mcu.h defines HAL_HAS_PULSES. */
int hal_pulses(hal_pwm out, const uint8_t *data, size_t n, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns);
/* The same for bytes that need not lie in memory: next(state) returns one after the other,
 * always some ahead of the pulses, and must on average be faster than those of a byte. */
int hal_pulses_from(hal_pwm out, uint8_t (*next)(void *state), void *state, size_t n, uint32_t zero_ns, uint32_t one_ns,
                    uint32_t period_ns);

/* One conversion against the supply, scaled to 0..65535. */
uint16_t hal_adc_read(hal_adc in);
/* The supply itself, measured through the internal reference, millivolts. A chip that cannot do it
 * lacks the function and takes the supply for 3300; the others define HAL_HAS_SUPPLY. 0: not now, for
 * reasons that hal_mcu.h names. */
uint32_t hal_supply_mv(void);

/* Why the chip last started. */
typedef enum { HAL_RESET_POWER, HAL_RESET_PIN, HAL_RESET_WATCHDOG, HAL_RESET_SOFTWARE } hal_reset_cause;
hal_reset_cause hal_reset_reason(void);

/* Independent watchdog. Once started it cannot be stopped. */
void hal_watchdog_start(uint32_t ms);
void hal_watchdog_feed(void);

#endif
