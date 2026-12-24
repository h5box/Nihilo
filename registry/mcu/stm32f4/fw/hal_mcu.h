/* hal_mcu.h - the handles of hal.h for the STM32F4, and what is special here.
 *
 * Clock: 168 MHz. A crystal between PH0 and PH1 is told to the part in the source, `hse 8MHz`, and then
 * everything counts by it. Without one it is the internal oscillator, which is up to 1 % off at 25 C and
 * up to 4 % from -10 to 85 C (DS8626 table 34): hal_millis() and all delays and baud rates are as good
 * as that, and it is too coarse for a serial port of somebody else in the heat.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest. Interrupts that
 * are off for longer than a millisecond make the clock lose time.
 *
 * Interrupts: priorities stand in stm32.h. Time comes first, then received bytes.
 *
 * UART: HAL_UART_BUFFER - 1 received bytes wait for hal_uart_get(); those that come when there is no room
 * are lost, and so are bytes with a broken frame. The hardware keeps one byte, so the interrupt has to
 * come within the length of one. USART1 and USART6 make 1282 Bd to 5.25 MBd, the others 641 Bd to
 * 2.6 MBd.
 *
 * Without drivers so far: I2C, pulses, the converters and the watchdog. A program that calls their
 * functions is not linked.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#include "af_f4.h"

#define HAL_UART_BUFFER 256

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
    HAL_PORT_PINS(H, 7),
    HAL_NO_PIN = 0xff,
};
enum { HAL_USART1, HAL_USART2, HAL_USART3, HAL_UART4, HAL_UART5, HAL_USART6, HAL_SERIAL_PORTS };

/* A pin with the number of the alternate function that brings a signal to it */
typedef struct {
    hal_pin pin;
    uint8_t function;
} hal_signal;
#define HAL_SIGNAL(pin, signal)                                                                                        \
    { HAL_##pin, HAL_AF_##signal##_##pin }

typedef struct {
    hal_signal tx, rx;
    uint8_t unit;
} hal_uart;
/* hal.h names these. */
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

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})

#endif
