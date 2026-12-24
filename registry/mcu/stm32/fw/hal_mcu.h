/* hal_mcu.h - the handles of hal.h for the STM32, and what is special here.
 *
 * Clock: a G4 runs at 170 MHz. A crystal between PF0 and PF1 is told to the part in the source,
 * `hse 8MHz`, and then everything counts by it. Without one it is the internal oscillator, which
 * is up to 1 % off from 0 to 85 C and up to 2 % beyond (DS12589 table 42): hal_millis() and all
 * delays, baud rates and frequencies are as good as that, and it is too coarse for CAN.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest.
 *
 * Interrupts: priorities stand in stm32.h. hal_motor.h comes first, then time and received bytes
 * and frames, then the beat of hal_timer.h.
 *
 * UART: HAL_UART_BUFFER - 1 received bytes wait for hal_uart_get(); those that come when there is
 * no room are lost, and so are bytes with a broken frame. USART1 to 3 and UART4 make 11 Bd to
 * 10 MBd, LPUART1 200 Bd to 10 MBd.
 *
 * SPI: 664 kHz to 42.5 MHz, each step twice the one before.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#if defined STM32G431 || defined STM32G474
#include "af_g4.h"
#elif defined STM32G031
#include "af_g0.h"
#else
#error "the package says which chip it is, with a macro in its cflags"
#endif

#define HAL_UART_BUFFER 256

#define HAL_HAS_SPI
#define HAL_HAS_HALF

/* The port, 0 for A, times 16 plus the number of the pin. PA13 and PA14 are for the debugger. */
typedef uint8_t hal_pin;
#define HAL_PORT_PINS(port, n)                                                                                         \
    HAL_P##port##0 = 16 * n, HAL_P##port##1, HAL_P##port##2, HAL_P##port##3, HAL_P##port##4, HAL_P##port##5,           \
    HAL_P##port##6, HAL_P##port##7, HAL_P##port##8, HAL_P##port##9, HAL_P##port##10, HAL_P##port##11, HAL_P##port##12, \
    HAL_P##port##13, HAL_P##port##14, HAL_P##port##15
enum {
    HAL_PORT_PINS(A, 0),
    HAL_PORT_PINS(B, 1),
    HAL_PORT_PINS(C, 2),
    HAL_PORT_PINS(D, 3),
    HAL_PORT_PINS(E, 4),
    HAL_PORT_PINS(F, 5),
    HAL_PORT_PINS(G, 6),
    HAL_NO_PIN = 0xff,
};
enum { HAL_USART1, HAL_USART2, HAL_USART3, HAL_UART4, HAL_LPUART1, HAL_SERIAL_PORTS };
enum { HAL_SPI1, HAL_SPI2, HAL_SPI3, HAL_SPI_BUSES };
enum { HAL_I2C1, HAL_I2C2, HAL_I2C3, HAL_I2C4 };
enum { HAL_TIM1, HAL_TIM2, HAL_TIM3, HAL_TIM4, HAL_TIM8, HAL_TIM15, HAL_TIM16, HAL_TIM17 };

/* A pin with the number of the alternate function that brings a signal to it, which differs from pin
 * to pin even for the same signal. */
typedef struct {
    hal_pin pin;
    uint8_t function;
} hal_signal;
#define HAL_SIGNAL(pin, signal)                                                                                        \
    { HAL_##pin, HAL_AF_##signal##_##pin }
#define HAL_NO_SIGNAL                                                                                                  \
    { HAL_NO_PIN, 0 }

typedef struct {
    hal_signal sda, scl;
    uint8_t unit;
} hal_i2c;
typedef struct {
    hal_signal tx, rx;
    uint8_t unit;
} hal_uart;
/* With one wire only: rx.pin is HAL_NO_PIN. */
typedef struct {
    hal_uart port;
} hal_half;
typedef struct {
    hal_signal sck, mosi, miso;
    uint8_t unit;
} hal_spi;
typedef struct {
    hal_signal out;
    uint8_t timer, channel, complementary;
} hal_pwm;
typedef struct {
    hal_pin pin;
    uint8_t channel;
} hal_adc;

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_I2C(sda, scl, unit) ((hal_i2c){HAL_SIGNAL(sda, unit##_SDA), HAL_SIGNAL(scl, unit##_SCL), HAL_##unit})
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})
#define HAL_HALF(data, unit) ((hal_half){{HAL_SIGNAL(data, unit##_TX), HAL_NO_SIGNAL, HAL_##unit}})
#define HAL_HALF_OF(uart) ((hal_half){uart})
#define HAL_SPI(sck, mosi, miso, unit)                                                                                 \
    ((hal_spi){HAL_SIGNAL(sck, unit##_SCK), HAL_SIGNAL(mosi, unit##_MOSI), HAL_SIGNAL(miso, unit##_MISO), HAL_##unit})
#define HAL_PWM_SIGNAL_0(pin, timer, channel) HAL_SIGNAL(pin, timer##_CH##channel)
#define HAL_PWM_SIGNAL_1(pin, timer, channel) HAL_SIGNAL(pin, timer##_CH##channel##N)
#define HAL_PWM(pin, timer, channel, complementary)                                                                    \
    ((hal_pwm){HAL_PWM_SIGNAL_##complementary(pin, timer, channel), HAL_##timer, channel, complementary})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin, channel})

#endif
