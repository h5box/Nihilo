/* hal_mcu.h - the handles of hal.h for the AT32M412 and M416, and what is special here. DS is the datasheet, V2.03.
 *
 * Clock: 180 MHz. A crystal between PF0 and PF1 is told to the part in the source, `hse: 8MHz`, and then everything
 * counts by it: 4 to 25 MHz, a multiple of 2, 3 or 5. Without one it is the internal oscillator, which is up to 1 % off
 * at 25 C and up to 2 % from -40 to 105 C (DS table 30): hal_millis() and all delays and baud rates are as good as
 * that. If a crystal stops, the device starts anew until the crystal runs again.
 *
 * Memory: 16 KiB of RAM, of which the drivers of the serial ports take 0.5 and those of hal_pulses() another 0.5, and
 * the program has 124 KiB of flash. Its flash is slow: five wait states at this clock. A function that says
 * __attribute__((section(".ramcode"))) runs from the RAM.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest. Interrupts that
 * are off for longer than a millisecond make the clock lose time.
 *
 * UART: HAL_UART_BUFFER - 1 received bytes wait for hal_uart_get(); those that come when there is no room
 * are lost, and so are bytes with a broken frame. The hardware keeps one byte, so the interrupt has to
 * come within the length of one. 1374 Bd to 5.6 MBd. hal_half.h, on one wire or with a direction pin, has the same
 * ports and refuses what is more than 1 % off.
 *
 * PWM: changes take effect when the running period ends, without a broken pulse in between. The inactive
 * level is low, also for complementary outputs. From 1 Hz to 90 MHz.
 *
 * Pulses: on outputs of all timers. Periods from 800 ns to 100 ms and pulses from nothing to a whole period. Lengths
 * are right to 3 ns up to a period of 0.3 ms, and beyond to 1/65535 of the period. An interrupt may take as long as
 * 100 pulses. Channel 7 of DMA1 belongs to it.
 *
 * ADC: 12 bits. The pin is connected for 1.4 us, for which it needs a source below some 10 kOhm (DS table 44), or a
 * capacitor beside it. hal_adc_read() is for main(), not for callbacks. hal_supply_mv() is as good as the reference
 * inside, which is 3.3 % off at the most (DS table 46): nobody has measured it for each chip.
 *
 * Encoder (hal_encoder.h): two pins on channels 1 and 2 of TMR1, TMR3 or TMR4. Edges closer together than 45 ns are
 * taken for noise. 65536 counts in a turn at the most.
 *
 * Beat (hal_timer.h): TMR7, which nothing else uses. 1 Hz to 180 kHz.
 *
 * Motor (hal_motor.h): TMR1, u v w on its channels 1, 2 and 3. Two inputs are sampled at a time, 0.5 us each for the
 * currents, for which they need a source below 3.4 kOhm (DS table 44). With a `gain` each current needs an amplifier of
 * its own, at least one of them OP1 or OP2: PA1 is heard by OP1 and OP3, PA3 by OP1, PA7 by OP1 and OP2, PB0 by OP2 and
 * OP3, PB14 by OP2, PB11 by OP4. They are calibrated first, which takes 11 ms. The trip input is PA6, PA11, PA15, PB8,
 * PB10, PB12, PC13 or PC14.
 *   `over`: there are two comparators, so two of three currents at the most. With a `gain` they hear the outputs of OP1
 * and OP3, no others: a current at PA1, PA3 or PA7 by OP1 and one at PB0, PB13 or PA1 by OP3. OP1 then has its output
 * at PA2 and OP3 at PB1, to which nothing may be connected that minds: a test point there keeps the board from giving
 * the pin to something else, `mcu.PA2 -- seen: TestPoint`, and the part needs `amplifiers: 1` for a simulation. Without
 * a gain one of them hears PA0, PA1, PA5 or PB1 and the other PA2, PA3 or PA7. The threshold has 6 bits, steps of 52 mV
 * behind the gain, and is rounded up; there it may be 3.1 V at the most, together with what the pin has at rest, for a
 * supply of 3.3 V. A comparator is up to 15 mV off (DS table 49). It takes 0.2 us, and behind an amplifier 0.02 us
 * times the gain more while the current climbs. hal_motor_init() measures the rest: the motor has to stand still.
 *
 * CAN (hal_can.h): needs a crystal, `hse`; without one hal_can_init() returns HAL_ERANGE. An AT32M416 has CAN FD, with
 * every rate that divides 180 MHz: 2, 4 and 5 Mbit/s, but not 8. There are 16 filters and room for 3 frames to be sent
 * and HAL_CAN_BUFFER received ones to be fetched. Every frame on the bus takes an interrupt, wanted or not.
 *
 * DAC: 6 bits behind some 68 kOhm (DS table 48), too weak for hal_dac.h, which it does not have. It is made for the
 * comparators and amplifiers inside.
 *
 * SPI: 352 kHz to 22.5 MHz, each step twice the one before.
 *
 * I2C: 21 to 400 kHz, up to 10 % slower than asked for. A transfer without a byte for 5 ms is given up.
 *
 * Settings (hal_store.h): the last four sectors of the flash, which the program leaves free. A write takes 13 ms and
 * 60 us for each four bytes, and the core stands still meanwhile (DS table 18).
 *
 * Deep sleep (hal_sleep.h): 0.14 mA (DS table 24), and what the pins and the inputs behind them draw. LICK gives the
 * time, measured anew against the fast clock before each sleep, which takes 2 ms of it. ERTC belongs to it, so a
 * program must not use that. Pins of the same number exclude each other in hal_pin_wakes(). Each sleep takes 50 uC
 * more with a crystal, whatever its length: simulated, one of 10 ms after the other against 100 ms.
 *
 * Watchdog: 22 s at the most. Its clock is 25 to 45 kHz (DS table 31), so it comes as late as 1.8 times of
 * what was asked for, but never early. It counts on while hal_idle() sleeps.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#include "af_at32.h"

#define HAL_UART_BUFFER 256

#define HAL_HAS_ENCODER
#define HAL_HAS_TIMER
#define HAL_HAS_SPI
#define HAL_HAS_HALF
#define HAL_HAS_PULSES
#define HAL_HAS_SUPPLY
#define HAL_HAS_STORE
#define HAL_HAS_SLEEP
#define HAL_HAS_MOTOR
#define HAL_HAS_CAN
#define HAL_CAN_BUFFER 16
#define HAL_STORE_BYTES 2040
#define HAL_STORE_MS 60 /* DS table 18: 2 * 8 for the sectors, 512 * 0.065, and for the checksums */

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
    HAL_PORT_PINS(F, 5),
    HAL_NO_PIN = 0xff,
};
enum { HAL_USART1, HAL_USART2, HAL_SERIAL_PORTS };
enum { HAL_I2C1, HAL_I2C2, HAL_I2C_BUSES };
enum { HAL_SPI1, HAL_SPI2, HAL_SPI_BUSES };
enum { HAL_CAN1, HAL_CAN_BUSES };
enum { HAL_TMR1, HAL_TMR3, HAL_TMR4, HAL_TMR7, HAL_TMR9, HAL_TMR10, HAL_TMR11 };

/* A pin with the number of the alternate function that brings a signal to it */
typedef struct {
    hal_pin pin;
    uint8_t function;
} hal_signal;
#define HAL_SIGNAL(pin, signal)                                                                                        \
    { HAL_##pin, HAL_AF_##signal##_##pin }
#define HAL_NO_SIGNAL                                                                                                  \
    { HAL_NO_PIN, 0 }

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
typedef struct {
    hal_signal out[6]; /* uh ul vh vl wh wl */
    uint8_t timer;
} hal_motor;
typedef struct {
    hal_signal tx, rx;
    uint8_t unit;
} hal_can;
#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})
/* The name of the timer is joined here and not one macro deeper: a program may have a macro of that name. */
#define HAL_PICK_0(straight, complementary) straight
#define HAL_PICK_1(straight, complementary) complementary
#define HAL_PWM(pin, timer, channel, complementary)                                                                    \
    ((hal_pwm){{HAL_##pin, HAL_PICK_##complementary(HAL_AF_##timer##_CH##channel##_##pin,                              \
                                                    HAL_AF_##timer##_CH##channel##C_##pin)},                           \
               HAL_##timer,                                                                                            \
               channel,                                                                                                \
               complementary})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin, channel})
#define HAL_ENCODER(a, b, timer)                                                                                       \
    ((hal_encoder){{HAL_##a, HAL_AF_##timer##_CH1_##a}, {HAL_##b, HAL_AF_##timer##_CH2_##b}, HAL_##timer})
#define HAL_BRIDGE(uh, ul, vh, vl, wh, wl, timer)                                                                      \
    ((hal_motor){{{HAL_##uh, HAL_AF_##timer##_CH1_##uh},                                                               \
                  {HAL_##ul, HAL_AF_##timer##_CH1C_##ul},                                                              \
                  {HAL_##vh, HAL_AF_##timer##_CH2_##vh},                                                               \
                  {HAL_##vl, HAL_AF_##timer##_CH2C_##vl},                                                              \
                  {HAL_##wh, HAL_AF_##timer##_CH3_##wh},                                                               \
                  {HAL_##wl, HAL_AF_##timer##_CH3C_##wl}},                                                             \
                 HAL_##timer})
#define HAL_CAN(tx, rx, unit) ((hal_can){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})
#define HAL_HALF(data, unit) ((hal_half){{HAL_SIGNAL(data, unit##_TX), HAL_NO_SIGNAL, HAL_##unit}})
#define HAL_HALF_OF(uart) ((hal_half){uart})
#define HAL_I2C(sda, scl, unit) ((hal_i2c){HAL_SIGNAL(sda, unit##_SDA), HAL_SIGNAL(scl, unit##_SCL), HAL_##unit})
/* A line of the bus that leads nowhere has no pin. */
#define HAL_AF_SPI1_MISO_NO_PIN 0
#define HAL_AF_SPI1_MOSI_NO_PIN 0
#define HAL_AF_SPI2_MISO_NO_PIN 0
#define HAL_AF_SPI2_MOSI_NO_PIN 0
#define HAL_SPI(sck, mosi, miso, unit)                                                                                 \
    ((hal_spi){HAL_SIGNAL(sck, unit##_SCK), HAL_SIGNAL(mosi, unit##_MOSI), HAL_SIGNAL(miso, unit##_MISO), HAL_##unit})

#endif
