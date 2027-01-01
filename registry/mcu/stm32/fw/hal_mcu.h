/* hal_mcu.h - the handles of hal.h for the STM32, and what is special here. What the STM32G031 does in
 * another way stands at the end.
 *
 * Clock: a G4 runs at 170 MHz. A crystal between PF0 and PF1 is told to the part in the source,
 * `hse: 8MHz`, and then everything counts by it. Without one it is the internal oscillator, which
 * is up to 1 % off from 0 to 85 C and up to 2 % beyond (DS12589 table 42): hal_millis() and all
 * delays, baud rates and frequencies are as good as that, and it is too coarse for CAN.
 * If a crystal stops, the bridge of a motor goes off, and the device starts anew until the crystal runs again.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest. Interrupts
 * that are off, or a callback of hal_motor.h that runs, for longer than a millisecond make the
 * clock lose time.
 *
 * Interrupts: priorities stand in stm32.h. hal_motor.h comes first, then time and received bytes
 * and frames, then the beat of hal_timer.h.
 *
 * UART: HAL_UART_BUFFER - 1 received bytes wait for hal_uart_get(); those that come when there is
 * no room are lost, and so are bytes with a broken frame. USART1 to 3, UART4 and UART5 make 11 Bd to
 * 10 MBd, LPUART1 200 Bd to 10 MBd.
 *
 * CAN (hal_can.h): needs a crystal, `hse`; without one hal_can_init() returns HAL_ERANGE. Of the usual
 * second rates 170 MHz make 1, 2, 2.5 and 5 Mbit/s, but not 3, 4 and 8. Three frames wait to be sent
 * and HAL_CAN_BUFFER received ones to be fetched. 28 filters for short identifiers, 8 for long ones.
 *
 * I2C: 21 to 400 kHz, up to 10 % slower than asked for. A transfer without a byte for 5 ms is given up.
 *
 * SPI: 664 kHz to 42.5 MHz, each step twice the one before.
 *
 * Watchdog: 30 s at the most, and up to 16 % later than asked for. It counts on while hal_idle() sleeps.
 *
 * USB (hal_usb.h): a serial port (CDC-ACM), for which computers have a driver already. PA11 and PA12 go
 * straight to the socket, the pull-up is inside; no crystal is needed. The computer knows the
 * device by the number that each chip has, and by `usb-vendor` and `usb-product` of the part: the numbers that
 * stand there already are for trials only, whoever sells a device needs their own (https://pid.codes, or
 * usb.org). One packet of 64 bytes waits in each direction, so a write
 * returns when its last packet waits. `connected` is false while the computer sleeps.
 *
 * Deep sleep (hal_sleep.h): 60 uA for the STM32G431 and 81 for the STM32G474 (DS12589 table 29, DS12288 table 30),
 * and what the pins, the DACs and the inputs behind them draw. hal_motor.h keeps the converters on, and they draw
 * too; without it they are off, and the next reading starts them again. Each sleep takes 60 uC more with a crystal,
 * whatever its length: simulated, one of 10 ms after the other against 100 ms.
 * LSI gives the time, measured anew against the fast clock before each sleep, which takes 2 ms of it:
 * hal_millis() stays right to some 0.1 %, as far as that clock is and the temperature does not change during a
 * sleep. Where a crystal takes longer to start than the last time the sleep is longer by that, as is the first one.
 * RTC belongs to it, so a program must not use that. Pins of the same number exclude each other in
 * hal_pin_wakes().
 *
 * PWM: changes take effect when the running period ends, without a broken pulse in between. The
 * inactive level is low, also for complementary outputs. From 1 Hz to 85 MHz.
 *
 * Pulses: on every output that can do PWM, with periods from 800 ns to 100 ms and pulses from nothing to
 * a whole period. Times are right to 6 ns if the period is not longer than 385 us, otherwise to
 * 1/65535 of the period. An interrupt may take as long as 100 pulses. Channel 6 of DMA2 belongs to it.
 *
 * ADC: 12 bits. The pin is connected for 1.7 us, for which it needs a source of 4 kOhm at the most
 * (DS12589 table 61), or a capacitor beside it. Readings are parts of VREF+, and hal_supply_mv() is the
 * voltage there, so the two together give a voltage. Where VREF+ has a source of its own that is not the
 * supply of the chip, which cannot be measured. hal_adc_read() is for main(), not for callbacks. After a
 * millisecond without a conversion it makes two and gives the second. What is said here about sources holds
 * for a supply of 2.4 V and more; below, nothing switches BOOSTEN on.
 *
 * DAC (hal_dac.h): 12 bits, a part of VREF+, through the buffer of the chip: from 0.2 V to 0.2 V below the
 * supply, with 5 kOhm and more behind it and no more than 50 pF (DS12589 table 68). hal_dac_write() waits
 * until the output has started, 8 us, the first time.
 *
 * Motor (hal_motor.h): TIM1 or TIM8, u v w on its channels 1, 2 and 3. Two inputs are
 * sampled at a time, so u and v need one that ADC1 reaches and one that ADC2 reaches, and of three
 * currents w is sampled 0.9 us later. A current is connected for 0.44 us and needs a source of 1.2 kOhm at the
 * most, an input for 0.87 us and 1.8 kOhm (DS12589 table 61), or a capacitor beside the pin. A
 * period must be twice as long as all of that takes. 1300 Hz and more; the dead time is 5.9 us at the
 * most, in steps of 5.9 ns that grow with it. The trip input has no resistor inside. A callback
 * that takes longer than a millisecond makes `missed` too small. hal_supply_mv() needs 9 us between
 * the conversions of two periods: up to 65 kHz it has them with any inputs. Where it does not find
 * them it returns 0 after a millisecond; call it before hal_motor_init() then.
 *   `over`: comparators hear the pins themselves, before any gain: one PA1 or PB1, one PA3 or PA7, one PA0 or PC1 and
 * one PB0, on the STM32G474 PB11, PB13 and PB14 as well. Two pins of the same one cannot both be watched. The threshold
 * has steps of 0.8 mV and is rounded up. PA0, PA1, PB1 and PC1 share one, and so do PA3, PA7 and PB0, PB13 and PB14:
 * they trip at the higher of the two, which differ by as much as the pins do at rest. A comparator is 9 mV off at the
 * most (DS12589 table 73). It takes 0.2 us. DAC3 and on the STM32G474 DAC4 belong to it. hal_motor_init() measures the
 * rest: the motor has to stand still.
 *
 * Encoder (hal_encoder.h): two pins on channels 1 and 2 of a timer. Edges closer together than 47 ns
 * are taken for noise. 65536 counts in a turn at the most, 4294967295 with TIM2 and TIM5.
 *
 * Beat (hal_timer.h): TIM7, which nothing else uses. 1 Hz to 340 kHz.
 *
 * Settings (hal_store.h): the last two pages of the flash, 4 KiB, which the program leaves free. On the
 * STM32G474 this is the first of its two banks; the program does not reach the second, for with 128 KiB
 * there is a gap between them (RM0440 table 7). Each
 * write erases one of them, which bears 10000 times (DS12589 table 47): 20000 writes. The supply has
 * to stay above 1.71 V. NMI_Handler() belongs to it: a write that lost its supply can leave words that
 * raise an NMI when they are read. An NMI for another reason starts the device anew.
 *
 * First switch-on of a board with a G4. This follows the manual; no real chip has run this package yet.
 * Connect SWDIO (PA13), SWCLK (PA14), NRST, ground and the supply of the board as the reference of the
 * probe. PB8 is BOOT0: if it is high when a reset ends, the boot loader of ST runs and not the program,
 * hence its pull-down (RM0440 2.6.1). The option bytes have to be those with which ST delivers the chip, 0xffeff8aa
 * (RM0440 5.4.1): start from the flash as PB8 says, no protection against reading, watchdogs that
 * only the program starts, and on the STM32G474 two banks (DBANK), without which hal_store.h would erase
 * the wrong pages. If the debugger does not get through, connect under reset, for which the probe has to
 * have NRST: `st-flash --connect-under-reset write IMAGE 0x08000000`. That works whatever the program does,
 * for the core has not begun it; a program that sleeps, uses PA13 or PA14, or clears DBG_SWEN in
 * FLASH_ACR shuts the debugger out. Without NRST at the probe, hold PB8 high during a reset: the
 * boot loader does not start the program either. Try a bridge for a motor first with a supply that
 * limits its current.
 *
 * STM32G031: 64 MHz from the internal oscillator, 1 % off at 30 C and up to 2 % more over the
 * temperature (DS12992 table 39); its package has no pins for a crystal. It has no CAN, no USB and
 * no hal_motor.h.
 * UART: 977 Bd to 4 MBd with USART2, which has no FIFO: another interrupt of its priority must not take
 * longer than a byte. USART1 11 Bd to 4 MBd, LPUART1 200 Bd to 10 MBd.
 * SPI: 250 kHz to 32 MHz.
 * PWM: from 1 Hz to 32 MHz. Pulses: right to 16 ns up to a period of 1 ms, and channel 5 of DMA1 belongs
 * to them.
 * ADC: a pin is connected for 1.2 us, a source below some 15 kOhm.
 * Encoder: TIM1, TIM2 and TIM3, 65536 counts at the most and 4294967295 with TIM2; edges closer together
 * than 125 ns are taken for noise.
 * Beat: TIM14, 1 Hz to 32 MHz, as far as the core follows. hal_cycles() goes on while the core sleeps.
 * Deep sleep: 4 uA (DS12992 table 29), and 12 uC for each, simulated.
 * Settings: the last two pages, 4 KiB; each bears 10000 erasures (DS12992 table 45).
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
#define HAL_CAN_BUFFER 16

#define HAL_HAS_SUPPLY
#define HAL_HAS_SPI
#define HAL_HAS_HALF
#define HAL_HAS_ENCODER
#define HAL_HAS_TIMER
#define HAL_HAS_PULSES
#define HAL_HAS_STORE
#define HAL_HAS_SLEEP
#define HAL_STORE_BYTES 2040
#ifdef STM32G031
#define HAL_STORE_MS 90 /* DS12992 table 44: 40 for the page, 256 * 0.125, and for the checksums */
#else
#define HAL_STORE_MS 55 /* DS12589 table 46: 24.5 for the page, 256 * 0.083, and for the checksums */
#define HAL_HAS_DAC
#define HAL_HAS_CAN
#define HAL_HAS_USB
#define HAL_HAS_MOTOR
#endif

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
#ifdef STM32G031
enum { HAL_USART1, HAL_USART2, HAL_LPUART1, HAL_SERIAL_PORTS };
enum { HAL_SPI1, HAL_SPI2, HAL_SPI_BUSES };
enum { HAL_I2C1, HAL_I2C2, HAL_I2C_BUSES };
enum { HAL_TIM1, HAL_TIM2, HAL_TIM3, HAL_TIM16, HAL_TIM17, HAL_TIM14, HAL_TIMERS };
#else
enum { HAL_USART1, HAL_USART2, HAL_USART3, HAL_UART4, HAL_UART5, HAL_LPUART1, HAL_SERIAL_PORTS };
enum { HAL_SPI1, HAL_SPI2, HAL_SPI3, HAL_SPI_BUSES };
#ifdef STM32G474
enum { HAL_FDCAN1, HAL_FDCAN2, HAL_FDCAN3, HAL_CAN_BUSES };
#else
enum { HAL_FDCAN1, HAL_CAN_BUSES };
#endif
enum { HAL_I2C1, HAL_I2C2, HAL_I2C3, HAL_I2C4, HAL_I2C_BUSES };
enum {
    HAL_TIM1,
    HAL_TIM2,
    HAL_TIM3,
    HAL_TIM4,
    HAL_TIM8,
    HAL_TIM15,
    HAL_TIM16,
    HAL_TIM17,
    HAL_TIM5,
    HAL_TIM20,
    HAL_TIM7,
    HAL_TIMERS
};
#endif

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
    hal_signal tx, rx;
    uint8_t unit;
} hal_can;
typedef struct {
    hal_pin dp, dm;
} hal_usb;
typedef struct {
    hal_signal out;
    uint8_t timer, channel, complementary;
} hal_pwm;
typedef struct {
    hal_pin pin;
    uint8_t channel;
} hal_adc;

typedef struct {
    hal_signal out[6]; /* uh ul vh vl wh wl */
    uint8_t timer;
} hal_motor;
typedef struct {
    hal_signal a, b;
    uint8_t timer;
} hal_encoder;

#if defined STM32G431 || defined STM32G474
enum { HAL_DAC1, HAL_DAC2 };
typedef struct {
    hal_pin pin;
    uint8_t unit, channel;
} hal_dac;
#define HAL_DAC(pin, unit, channel) ((hal_dac){HAL_##pin, HAL_##unit, channel})
#endif

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_I2C(sda, scl, unit) ((hal_i2c){HAL_SIGNAL(sda, unit##_SDA), HAL_SIGNAL(scl, unit##_SCL), HAL_##unit})
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})
#define HAL_HALF(data, unit) ((hal_half){{HAL_SIGNAL(data, unit##_TX), HAL_NO_SIGNAL, HAL_##unit}})
#define HAL_HALF_OF(uart) ((hal_half){uart})
/* A line of the bus that leads nowhere has no pin. */
#define HAL_AF_SPI1_MISO_NO_PIN 0
#define HAL_AF_SPI1_MOSI_NO_PIN 0
#define HAL_AF_SPI2_MISO_NO_PIN 0
#define HAL_AF_SPI2_MOSI_NO_PIN 0
#define HAL_AF_SPI3_MISO_NO_PIN 0
#define HAL_AF_SPI3_MOSI_NO_PIN 0
#define HAL_AF_SPI4_MISO_NO_PIN 0
#define HAL_AF_SPI4_MOSI_NO_PIN 0
#define HAL_SPI(sck, mosi, miso, unit)                                                                                 \
    ((hal_spi){HAL_SIGNAL(sck, unit##_SCK), HAL_SIGNAL(mosi, unit##_MOSI), HAL_SIGNAL(miso, unit##_MISO), HAL_##unit})
#define HAL_CAN(tx, rx, unit) ((hal_can){HAL_SIGNAL(tx, unit##_TX), HAL_SIGNAL(rx, unit##_RX), HAL_##unit})
#define HAL_USBFS(dp, dm, unit) ((hal_usb){HAL_##dp, HAL_##dm})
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

#endif
