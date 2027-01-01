/* hal_mcu.h - the handles of hal.h for the STM32F4, and what is special here.
 *
 * Clock: 168 MHz. A crystal between PH0 and PH1 is told to the part in the source, `hse: 8MHz`, and then
 * everything counts by it. Without one it is the internal oscillator, which is up to 1 % off at 25 C and
 * up to 4 % from -10 to 85 C (DS8626 table 34): hal_millis() and all delays and baud rates are as good
 * as that, and it is too coarse for a serial port of somebody else in the heat.
 * If a crystal stops, the device starts anew until the crystal runs again; the bridge of a motor is off meanwhile.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest. Interrupts that
 * are off for longer than a millisecond make the clock lose time.
 *
 * Interrupts: priorities stand in stm32.h. hal_motor.h comes first, then time, then received bytes, then the
 * beat of hal_timer.h.
 *
 * UART: HAL_UART_BUFFER - 1 received bytes wait for hal_uart_get(); those that come when there is no room
 * are lost, and so are bytes with a broken frame. The hardware keeps one byte, so the interrupt has to
 * come within the length of one. USART1 and USART6 make 1282 Bd to 5.25 MBd, the others 641 Bd to
 * 2.6 MBd. hal_half.h, on one wire or with a direction pin, has the same ports and refuses what is more than 1 % off:
 * 1 MBd is exact, 2.5 MBd is not to be had.
 *
 * PWM: changes take effect when the running period ends, without a broken pulse in between. The inactive
 * level is low, also for complementary outputs. From 1 Hz to 84 MHz with TIM1 and TIM8 to TIM11, to 42 MHz
 * with the others.
 *
 * Pulses: on outputs of TIM1 to TIM5 and TIM8; those of TIM9 to TIM14 return HAL_ERANGE. Periods from 800 ns to
 * 100 ms and pulses from nothing to a whole period. Lengths are right to 6 ns with TIM2 to TIM5 and to 3 ns with the
 * others up to a period of 0.7 ms and 0.3 ms, and beyond to 1/65535 of the period. An interrupt may take as long as
 * 100 pulses. The streams for the updates of these timers belong to it: 0, 1, 2 and 6 of DMA1, 1 and 5 of DMA2.
 *
 * ADC: 12 bits. The pin is connected for 1.3 us, for which it needs a source below some 25 kOhm (DS8626
 * table 67), or a capacitor beside it. hal_adc_read() is for main(), not for callbacks.
 *
 * DAC (hal_dac.h): 12 bits, a part of VDDA, through the buffer of the chip: from 0.2 V to 0.2 V below the supply,
 * with 5 kOhm and more behind it and no more than 50 pF (DS8626 table 74). The first hal_dac_write() waits 10 us
 * for the output to wake up; after each the output needs up to 6 us to settle.
 *
 * Motor (hal_motor.h): TIM1, u v w on its channels 1, 2 and 3. Two inputs are sampled at a time; three, if
 * one of three currents is on PA0 to PA3 or PC0 to PC3, which the third converter reaches, and otherwise w
 * is sampled 1.3 us after u. A current is connected for 0.71 us, which suits sources up to 10 kOhm; half a
 * period must be as long as all conversions take. 1282 Hz and more; the dead time is 6 us at the most, in
 * steps of 6 ns that grow with it. The trip input has neither a resistor nor a filter inside: a spark trips
 * it. A callback that takes longer than a millisecond makes `missed` too small.
 * It has neither amplifiers nor comparators: `gain` and `over` give HAL_ERANGE.
 *
 * Encoder (hal_encoder.h): two pins on channels 1 and 2 of a timer. Edges closer together than 48 ns are
 * taken for noise, 95 ns with TIM2 to TIM5. 65536 counts in a turn at the most, 4294967295 with TIM2 and
 * TIM5.
 *
 * Beat (hal_timer.h): TIM7, which nothing else uses. 1 Hz to 168 kHz.
 *
 * SPI: SPI1 makes 328 kHz to 42 MHz, the others 164 kHz to 21 MHz, each step twice the one before.
 *
 * CAN (hal_can.h): needs a crystal, `hse`; without one hal_can_init() returns HAL_ERANGE. Classic frames only.
 * Of the usual rates all from 10 kbit/s to 1 Mbit/s but 800. Each bus has 14 filters for identifiers of either
 * length and room for 3 frames to be sent and HAL_CAN_BUFFER received ones to be fetched.
 *
 * USB (hal_usb.h): needs a crystal, `hse`; without one the port stays silent and hal_usb_connected() is false.
 * hal_usb_init() takes 25 ms. 512 bytes wait in each direction. The computer knows the device by the name of the
 * source, by the number that each chip has, and by `usb-vendor` and `usb-product`: the numbers that stand there
 * already are for trials only, whoever sells a device needs their own (https://pid.codes, or usb.org).
 *
 * I2C: 21 to 400 kHz, up to 10 % slower than asked for. A transfer without a byte for 5 ms is given up.
 *
 * Settings (hal_store.h): the last two sectors of the flash, 256 KiB, which the program leaves free. Only one
 * write in four erases, which takes a second and two at the most; the others take 10 to 60 ms. The core
 * stands still meanwhile. The supply has to be 2.7 V or more.
 *
 * Deep sleep (hal_sleep.h): 0.28 mA (DS8626 table 23), and what the pins, the DACs and the inputs behind them draw.
 * hal_motor.h keeps the converters on, and they draw too; without it they are off, and the next reading starts
 * them again. Each sleep takes 90 uC more with a crystal, whatever its length: simulated, one of 10 ms after the
 * other against 100 ms.
 * LSI gives the time, measured anew against the fast clock before each sleep, which takes 2 ms of it:
 * hal_millis() stays right to some 0.1 %, as far as that clock is and the temperature does not change during a
 * sleep. Where a crystal takes longer to start than the last time the sleep is longer by that, as is the first one.
 * RTC belongs to it, so a program must not use that. Pins of the same number exclude each other in
 * hal_pin_wakes().
 *
 * Watchdog: 22 s at the most. Its clock is 17 to 47 kHz (DS8626 table 35), so it comes as late as 2.8 times of
 * what was asked for, but never early. It counts on while hal_idle() sleeps.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#include "af_f4.h"

#define HAL_UART_BUFFER 256
#define HAL_CAN_BUFFER 16

#define HAL_HAS_MOTOR
#define HAL_HAS_ENCODER
#define HAL_HAS_TIMER
#define HAL_HAS_SPI
#define HAL_HAS_HALF
#define HAL_HAS_DAC
#define HAL_HAS_PULSES
#define HAL_HAS_SUPPLY
#define HAL_HAS_STORE
#define HAL_HAS_SLEEP
#define HAL_STORE_BYTES 2040
#define HAL_STORE_MS 2100 /* DS8626 table 40: 2000 for the sector, 512 * 0.1, and for the checksums */
#define HAL_HAS_CAN
#define HAL_HAS_USB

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
enum { HAL_I2C1, HAL_I2C2, HAL_I2C3, HAL_I2C_BUSES };
enum { HAL_SPI1, HAL_SPI2, HAL_SPI3, HAL_SPI_BUSES };
enum { HAL_CAN1, HAL_CAN2, HAL_CAN_BUSES };
enum {
    HAL_TIM1,
    HAL_TIM2,
    HAL_TIM3,
    HAL_TIM4,
    HAL_TIM5,
    HAL_TIM7,
    HAL_TIM8,
    HAL_TIM9,
    HAL_TIM10,
    HAL_TIM11,
    HAL_TIM12,
    HAL_TIM13,
    HAL_TIM14,
};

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
    hal_pin pin;
    uint8_t channel;
} hal_dac;

typedef struct {
    hal_signal out[6]; /* uh ul vh vl wh wl */
    uint8_t timer;
} hal_motor;
typedef struct {
    hal_signal a, b;
    uint8_t timer;
} hal_encoder;
typedef struct {
    hal_signal sck, mosi, miso;
    uint8_t unit;
} hal_spi;
typedef struct {
    hal_signal tx, rx;
    uint8_t unit;
} hal_can;

typedef struct {
    hal_signal dp, dm;
} hal_usb;

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})
/* The name of the timer is joined here and not one macro deeper: a program may have a macro of that name. */
#define HAL_PICK_0(straight, complementary) straight
#define HAL_PICK_1(straight, complementary) complementary
#define HAL_PWM(pin, timer, channel, complementary)                                                                    \
    ((hal_pwm){{HAL_##pin, HAL_PICK_##complementary(HAL_AF_##timer##_CH##channel##_##pin,                              \
                                                    HAL_AF_##timer##_CH##channel##N_##pin)},                           \
               HAL_##timer,                                                                                            \
               channel,                                                                                                \
               complementary})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin, channel})
#define HAL_DAC(pin, unit, channel) ((hal_dac){HAL_##pin, channel})
#define HAL_BRIDGE(uh, ul, vh, vl, wh, wl, timer)                                                                      \
    ((hal_motor){{{HAL_##uh, HAL_AF_##timer##_CH1_##uh},                                                               \
                  {HAL_##ul, HAL_AF_##timer##_CH1N_##ul},                                                              \
                  {HAL_##vh, HAL_AF_##timer##_CH2_##vh},                                                               \
                  {HAL_##vl, HAL_AF_##timer##_CH2N_##vl},                                                              \
                  {HAL_##wh, HAL_AF_##timer##_CH3_##wh},                                                               \
                  {HAL_##wl, HAL_AF_##timer##_CH3N_##wl}},                                                             \
                 HAL_##timer})
#define HAL_ENCODER(a, b, timer)                                                                                       \
    ((hal_encoder){{HAL_##a, HAL_AF_##timer##_CH1_##a}, {HAL_##b, HAL_AF_##timer##_CH2_##b}, HAL_##timer})
#define HAL_HALF(data, unit) ((hal_half){{HAL_SIGNAL(data, unit##_TX), HAL_NO_SIGNAL, HAL_##unit}})
#define HAL_HALF_OF(uart) ((hal_half){uart})
#define HAL_I2C(sda, scl, unit) ((hal_i2c){HAL_SIGNAL(sda, unit##_SDA), HAL_SIGNAL(scl, unit##_SCL), HAL_##unit})
/* A line of the bus that leads nowhere has no pin. */
#define HAL_AF_SPI1_MISO_NO_PIN 0
#define HAL_AF_SPI1_MOSI_NO_PIN 0
#define HAL_AF_SPI2_MISO_NO_PIN 0
#define HAL_AF_SPI2_MOSI_NO_PIN 0
#define HAL_AF_SPI3_MISO_NO_PIN 0
#define HAL_AF_SPI3_MOSI_NO_PIN 0
#define HAL_SPI(sck, mosi, miso, unit)                                                                                 \
    ((hal_spi){HAL_SIGNAL(sck, unit##_SCK), HAL_SIGNAL(mosi, unit##_MOSI), HAL_SIGNAL(miso, unit##_MISO), HAL_##unit})
#define HAL_CAN(tx, rx, unit) ((hal_can){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})
#define HAL_USBFS(dp, dm, unit) ((hal_usb){HAL_SIGNAL(dp, unit##_DP), HAL_SIGNAL(dm, unit##_DM)})

#endif
