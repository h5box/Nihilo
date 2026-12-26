/* hal_mcu.h - the handles of hal.h for the RP2040, and what is special here.
 *
 * Clock: 125 MHz from the crystal of 12 MHz at XIN and XOUT, which has to be there: the oscillator inside is anywhere
 * from a third to twice its frequency.
 *
 * Pins: outputs have the strength that the datasheet calls 12 mA. No pin stands 5 V.
 *
 * Only one of the two cores is used. It has no division, which takes some 100 cycles, and no floating point.
 *
 * The program is executed out of a W25Q16JV beside the chip, through a cache of 16 KiB; one that runs for the first
 * time is slower, by tens of microseconds for a driver. A function with HAL_IN_RAM before it is not; what it calls may
 * still be in flash. With `memory = "ram"` in nihilo.toml the program is a file that is copied onto the chip while
 * BOOTSEL is held, and gone when the supply is: then nothing is slow, and hal_store.h writes to the end of whatever the
 * flash holds.
 *
 * hal_cycles(): from two counters, some 60 cycles for a call.
 *
 * hal_idle(): returns after a millisecond at the latest.
 *
 * UART: HAL_UART_BUFFER received bytes wait for hal_uart_get(), besides the 32 that the hardware keeps;
 * those that come when there is no room are lost, and so are bytes with a broken frame. 120 Bd to 7.8 MBd.
 *
 * hal_half.h: `mcu.half(..)` takes any pin, twice in a device, and belongs to PIO1: 239 Bd to 15 MBd. With a
 * transceiver it is an `mcu.uart(..)`. HAL_UART_BUFFER bytes wait here too.
 *
 * PWM: changes take effect when the running period ends. 8 Hz to 62.5 MHz; a call with less does nothing. The
 * pins 2n and 2n + 1 belong to one slice, and so do 16 pins higher: they have one frequency, that of the last call.
 *
 * Pulses: on every pin, with periods from 800 ns to 100 ms and pulses from 8 ns to 40 ns less than the period. Times
 * are right to 8 ns if the shorter pulse is not longer than 8.1 us, otherwise to 1/1000 of that. An interrupt may
 * take as long as 100 pulses. Machine 0 of PIO0 belongs to it; other outputs of the slice go on meanwhile.
 *
 * ADC: 12 bits, GPIO26 to GPIO29. The chip has no reference beside its supply ADC_AVDD, so there is no
 * hal_supply_mv().
 *
 * Beat (hal_timer.h): machine 1 of PIO0, in steps of 8 ns. 1 Hz to 125 kHz.
 *
 * Watchdog: 1 to 8388 ms. It resets everything but the oscillators.
 *
 * A program that crashes starts the core anew, and hal_init() then resets all blocks. WATCHDOG_SCRATCH3 holds
 * a mark by which hal_reset_reason() knows that: leave it alone.
 *
 * SPI: 2 kHz to 62.5 MHz. In modes 0 and 2 the clock pauses for one and a half periods after each byte.
 *
 * I2C: driven by software, never faster than asked for; the units are left alone.
 *
 * Settings (hal_store.h): the last two sectors of the flash, 8 KiB, which the program leaves free. No interrupt is
 * served while they are written: 50 ms typically. 100 000 writes to each.
 *
 * USB (hal_usb.h): `mcu.usbfs(..)`, a 27 ohm resistor in each of the two wires. A computer knows the device by
 * `usb-vendor` and `usb-product` of the part, which are numbers for trials until the source tells others, and by the
 * number of its flash. The pull-up stands whether the cable has its 5 V or not: a device with a supply of its own
 * that must not feed a computer that is off calls hal_usb_init() once it sees them.
 *
 * Without drivers so far: USB as a host, DMA, the machines 2 and 3 of PIO0, whose memory for programs is free from 17
 * to 28 then. A program works these by their registers.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#define HAL_IN_RAM __attribute__((section(".ramcode"), noinline))

#define HAL_UART_BUFFER 256

#define HAL_HAS_TIMER
#define HAL_HAS_PULSES
#define HAL_HAS_HALF
#define HAL_HAS_SPI
#define HAL_HAS_STORE
#define HAL_HAS_USB
#define HAL_STORE_BYTES 2040
#define HAL_STORE_MS 430 /* W25Q16JV 9.6, the longest: 400 for a sector and 3 for each of 8 pages; and checksums */

/* The number of the GPIO */
typedef uint8_t hal_pin;
enum { HAL_NO_PIN = 0xff };
enum { HAL_I2C0, HAL_I2C1 };
enum { HAL_SPI0, HAL_SPI1, HAL_SPI_BUSES };
enum { HAL_USB };
enum { HAL_UART0, HAL_UART1, HAL_SERIAL_PORTS, HAL_PIO1_A = HAL_SERIAL_PORTS, HAL_PIO1_B };

typedef struct {
    hal_pin tx, rx;
    uint8_t unit;
} hal_uart;
/* Of a PIO1 the two pins are the same. */
typedef hal_uart hal_half;
/* The slice and its output follow from the pin. */
typedef struct {
    hal_pin pin;
} hal_pwm;
typedef struct {
    hal_pin pin;
} hal_adc;
typedef struct {
    hal_pin sda, scl;
    uint8_t unit;
} hal_i2c;

typedef struct {
    hal_pin sck, mosi, miso;
    uint8_t unit;
} hal_spi;

/* Its pins do nothing else. */
typedef struct {
    uint8_t unit;
} hal_usb;

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_##tx, HAL_##rx, HAL_##unit})
#define HAL_HALF(data, unit) ((hal_half){HAL_##data, HAL_##data, HAL_##unit})
#define HAL_HALF_OF(port) (port)
#define HAL_I2C(sda, scl, unit) ((hal_i2c){HAL_##sda, HAL_##scl, HAL_##unit})
#define HAL_SPI(sck, mosi, miso, unit) ((hal_spi){HAL_##sck, HAL_##mosi, HAL_##miso, HAL_##unit})
#define HAL_USBFS(dp, dm, unit) ((hal_usb){HAL_##unit})
#define HAL_PWM(pin, timer, channel, complementary) ((hal_pwm){HAL_##pin})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin})

enum {
    HAL_GPIO0,
    HAL_GPIO1,
    HAL_GPIO2,
    HAL_GPIO3,
    HAL_GPIO4,
    HAL_GPIO5,
    HAL_GPIO6,
    HAL_GPIO7,
    HAL_GPIO8,
    HAL_GPIO9,
    HAL_GPIO10,
    HAL_GPIO11,
    HAL_GPIO12,
    HAL_GPIO13,
    HAL_GPIO14,
    HAL_GPIO15,
    HAL_GPIO16,
    HAL_GPIO17,
    HAL_GPIO18,
    HAL_GPIO19,
    HAL_GPIO20,
    HAL_GPIO21,
    HAL_GPIO22,
    HAL_GPIO23,
    HAL_GPIO24,
    HAL_GPIO25,
    HAL_GPIO26,
    HAL_GPIO27,
    HAL_GPIO28,
    HAL_GPIO29,
};

#endif
