/* hal_mcu.h - the handles of hal.h for the CH32V003, and what is special here.
 *
 * Clock: 48 MHz from the internal oscillator, which is up to 2.2 % off. hal_millis() and
 * all delays, baud rates and frequencies are as good as that.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest.
 * Waking up takes some 35 us.
 *
 * I2C: any two pins, driven by software, at 400 kHz at the most. The clock is never faster
 * than asked for, but slower: some 280 kHz for 400, and 85 for 100. The last hal_i2c_init()
 * sets the clock for every bus.
 *
 * UART: 733 Bd and more. HAL_UART_BUFFER - 1 received bytes wait for hal_uart_get();
 * those that come when there is no room are lost, and so are bytes with a broken frame.
 * Above 115200 Bd the core stays awake in hal_idle() and hal_sleep_ms(), because waking
 * up could take longer than a byte does.
 *
 * PWM: changes take effect when the running period ends, without a broken pulse in
 * between. The inactive level is low, also for complementary outputs.
 *
 * Pulses: on every output that can do PWM, with periods from 800 ns to 100 ms and pulses from
 * nothing to a whole period. Times are right to 10 ns if no pulse is longer than 5.3 us and
 * the period not longer than 1.36 ms; otherwise to 1/255 of the longer pulse or 1/65536 of
 * the period. An interrupt may take 40 periods, which is 52 us with WS2812B lamps, and all
 * together half of the time. Needs 230 bytes of stack and DMA channel 5 for TIM1 or 2 for
 * TIM2, and must not be called by interrupt handlers.
 *
 * Watchdog: its own oscillator runs at 100 to 150 kHz. It bites after the time asked for
 * at the earliest and after 1.5 times that at the latest; 6900 ms are the most it can.
 *
 * Deep sleep (hal_sleep.h): 9 uA (DS table 3-8), if no input floats: one that does makes it some 100 uA, and after
 * a reset all do, those without a wire too. Its time comes from the same slow oscillator, which is measured
 * against the fast one, the first time and after every minute of sleep: that takes a millisecond. Up to
 * 0.1 % longer than asked for in steps of the counter, beside what the
 * two oscillators are off. To wake up takes some 0.3 ms and 3 uC, simulated. After a pin has ended a sleep nobody knows
 * how long it was: only pieces that are over count, the first of which is most of the sleep, so
 * hal_millis() is behind by up to that. Pins of the same number exclude each other in hal_pin_wakes().
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#define HAL_UART_BUFFER 128

#define HAL_HAS_SUPPLY
#define HAL_HAS_PULSES
#define HAL_HAS_SLEEP

/* The port, 0 for A, 2 for C, 3 for D, times 16 plus the number of the pin. PD1 and PD7 are
 * the debug pin and the reset pin, and not for programs. */
typedef uint8_t hal_pin;
enum {
    HAL_PA1 = 0x01,
    HAL_PA2,
    HAL_PC0 = 0x20,
    HAL_PC1,
    HAL_PC2,
    HAL_PC3,
    HAL_PC4,
    HAL_PC5,
    HAL_PC6,
    HAL_PC7,
    HAL_PD0 = 0x30,
    HAL_PD2 = 0x32,
    HAL_PD3,
    HAL_PD4,
    HAL_PD5,
    HAL_PD6,
};
enum { HAL_TIM1, HAL_TIM2 };

typedef struct {
    hal_pin sda, scl;
} hal_i2c;
typedef struct {
    hal_pin tx, rx;
} hal_uart;
typedef struct {
    hal_pin pin;
    uint8_t timer, channel, complementary;
} hal_pwm;
typedef struct {
    hal_pin pin;
    uint8_t channel;
} hal_adc;

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_I2C(sda, scl, unit) ((hal_i2c){HAL_##sda, HAL_##scl})
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_##tx, HAL_##rx})
#define HAL_PWM(pin, timer, channel, complementary) ((hal_pwm){HAL_##pin, HAL_##timer, channel, complementary})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin, channel})

#endif
