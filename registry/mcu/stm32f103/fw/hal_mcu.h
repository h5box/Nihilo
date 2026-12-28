/* hal_mcu.h - the handles of hal.h for the STM32F103, and what is special here.
 *
 * Clock: 72 MHz with a crystal between PD0 and PD1, which the source tells the part, `hse: 8MHz`; everything counts by
 * it. Without one it is 64 MHz from the internal oscillator, which is up to 1.8 % off at 25 C and up to 2.5 % from -40
 * to 105 C (DS5319 table 24): hal_millis(), all delays and baud rates are as good as that. If a crystal stops, the
 * device starts anew until the crystal runs again.
 *
 * The core has no floating-point unit: a multiplication of two floats is a function of the compiler and takes dozens of
 * cycles.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest. Interrupts that are off for
 * longer than a millisecond make the clock lose time.
 *
 * Pins: an output has no pull-up of its own, so a line that is open at times, I2C or hal_half.h on one wire, needs a
 * resistor on the board. PC13 to PC15 sink 3 mA and must not feed a load (DS table 5, note 5): a light hangs between
 * the supply and the pin. PA15, PB3 and PB4 are pins like others; only PA13 and PA14 are kept for the debugger.
 *
 * UART: HAL_UART_BUFFER - 1 received bytes wait for hal_uart_get(); those that come when there is no room are lost, and
 * so are bytes with a broken frame. The hardware keeps one byte, so the interrupt has to come within the length of one.
 * USART1 makes 1099 Bd to 4.5 MBd, the others 550 Bd to 2.25 MBd, less by a ninth without a crystal. hal_half.h refuses
 * what is more than 1 % off.
 *
 * PWM: changes take effect when the running period ends, without a broken pulse in between. The inactive level is low,
 * also for complementary outputs. From 1 Hz to 36 MHz.
 *
 * ADC: 12 bits. The pin is connected for 2.4 us, for which it needs a source below 25 kOhm (DS table 48), or a
 * capacitor beside it. hal_adc_read() is for main(), not for callbacks.
 *
 * hal_supply_mv(): the reference inside is good to 3.4 % (DS table 12), and the maker has not measured it.
 *
 * Encoder (hal_encoder.h): two pins on channels 1 and 2 of a timer. Edges closer together than 111 ns are taken for
 * noise. 65536 counts in a turn at the most.
 *
 * Beat (hal_timer.h): TIM4, which is offered for nothing else. 1 Hz to 72 kHz.
 *
 * SPI: SPI1 makes 281 kHz to 18 MHz, SPI2 141 kHz to 18 MHz, each step twice the one before.
 *
 * I2C: 21 to 400 kHz, up to 12 % slower than asked for: 88 kHz instead of 100, for what ES096 2.8.5 says. A transfer
 * without a byte for 5 ms is given up. hal_i2c_init() moves both lines once, which no device takes for a transfer.
 *
 * Watchdog: 17 s at the most. Its clock is 30 to 60 kHz (DS table 25), so it comes as late as twice what was asked for,
 * but never early. It counts on while hal_idle() sleeps.
 *
 * There is no driver yet for motors, for pulses, for CAN and USB, for settings in the flash and
 * for deep sleep; docs/LIMITS.md says why.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#define HAL_UART_BUFFER 256

#define HAL_HAS_ENCODER
#define HAL_HAS_TIMER
#define HAL_HAS_SPI
#define HAL_HAS_HALF
#define HAL_HAS_SUPPLY

/* The port, 0 for A, times 16 plus the number of the pin. PA13 and PA14 are for the debugger. */
typedef uint8_t hal_pin;
#define HAL_PORT_PINS(port, n)                                                                                         \
    HAL_P##port##0 = 16 * n, HAL_P##port##1, HAL_P##port##2, HAL_P##port##3, HAL_P##port##4, HAL_P##port##5,           \
    HAL_P##port##6, HAL_P##port##7, HAL_P##port##8, HAL_P##port##9, HAL_P##port##10, HAL_P##port##11, HAL_P##port##12, \
    HAL_P##port##13, HAL_P##port##14, HAL_P##port##15
enum { HAL_PORT_PINS(A, 0), HAL_PORT_PINS(B, 1), HAL_PORT_PINS(C, 2), HAL_PORT_PINS(D, 3), HAL_NO_PIN = 0xff };
enum { HAL_USART1, HAL_USART2, HAL_USART3, HAL_SERIAL_PORTS };
enum { HAL_I2C1, HAL_I2C2, HAL_I2C_BUSES };
enum { HAL_SPI1, HAL_SPI2, HAL_SPI_BUSES };
enum { HAL_TIM1, HAL_TIM2, HAL_TIM3, HAL_TIM4 };

/* Which block a pin belongs to is no matter of the pin here: hal_init() sets it for all, by the `remap` of the
 * compiler. */
typedef struct {
    hal_pin pin;
} hal_signal;

typedef struct {
    hal_signal tx, rx;
    uint8_t unit;
} hal_uart;
/* With one wire only: rx.pin is HAL_NO_PIN. */
typedef struct {
    hal_uart port;
} hal_half;
/* hal.h names this one. */
typedef struct {
    hal_signal sda, scl;
    uint8_t unit;
} hal_i2c;
typedef struct {
    hal_signal out;
    uint8_t timer, channel, complementary;
} hal_pwm;
typedef struct {
    hal_pin pin;
    uint8_t channel;
} hal_adc;
typedef struct {
    hal_signal a, b;
    uint8_t timer;
} hal_encoder;
typedef struct {
    hal_signal sck, mosi, miso;
    uint8_t unit;
} hal_spi;

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_UART(tx, rx, unit) ((hal_uart){{HAL_##tx}, {HAL_##rx}, HAL_##unit})
#define HAL_HALF(data, unit) ((hal_half){{{HAL_##data}, {HAL_NO_PIN}, HAL_##unit}})
#define HAL_HALF_OF(uart) ((hal_half){uart})
#define HAL_PWM(pin, timer, channel, complementary) ((hal_pwm){{HAL_##pin}, HAL_##timer, channel, complementary})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin, channel})
#define HAL_ENCODER(a, b, timer) ((hal_encoder){{HAL_##a}, {HAL_##b}, HAL_##timer})
#define HAL_I2C(sda, scl, unit) ((hal_i2c){{HAL_##sda}, {HAL_##scl}, HAL_##unit})
#define HAL_SPI(sck, mosi, miso, unit) ((hal_spi){{HAL_##sck}, {HAL_##mosi}, {HAL_##miso}, HAL_##unit})

#endif
