/* hal_mcu.h - the handles of hal.h for the ESP32-C3, and what is special here.
 *
 * Clock: 80 MHz from the PLL, which follows the 40 MHz crystal of the module. The core could run
 * at 160 MHz, but the maker's software raises its voltage for that, by values from the eFuses.
 *
 * The program is executed out of the serial flash through a cache of 16 KiB. For every 32 bytes that it does not
 * hold the core waits 2 us, or 14 us if hal_flash_is_fast() says no. The drivers and their interrupts run in RAM; a
 * function of the program does if HAL_IN_RAM stands before it. What it calls, and constants that it reads, may still
 * be in flash. That matters to a control loop: on a real chip a beat of 20 kHz, 4000 cycles, came 3767 to 4120 cycles
 * after the one before while main() read constants that the cache did not hold, and 2358 to 5895 with the slow flash.
 *
 * Starting: the program in the ROM needs some milliseconds before main() runs, and tells
 * something about itself on IO21 (U0TXD) and on the USB port. The end of that is still on its way when main() begins:
 * hal_uart_init() of HAL_UART0 waits for it, up to 7 ms, and a program that gives IO21 another task cuts it short. IO9
 * has to be high then, otherwise the chip waits for a new program; so has IO8, for otherwise it could not be given one.
 *
 * hal_idle(): time goes on once per millisecond, so it returns after one at the latest.
 *
 * UART: two of them, on any pins, from 40 Bd to 5 MBd. HAL_UART_BUFFER - 1 received bytes wait
 * for hal_uart_get(); those that come when there is no room are lost, and so are bytes with a
 * broken frame.
 *
 * hal_half.h: the same two units. While a message goes out they hear nothing, so its echo is
 * never received.
 *
 * I2C: any two pins, driven by software, never faster than asked for: some 345 kHz for 400. The last
 * hal_i2c_init() sets the clock for every bus.
 *
 * Pulses: on every output that can do PWM, one train at a time, with periods from 800 ns to 100 ms. Pulses and
 * the pauses behind them last 150 ns at least, or nothing. Times are right to 7 ns, or to 1/32000 of the period
 * if that is more. An interrupt may take 170 periods, which is 220 us with WS2812B lamps. Other outputs notice
 * nothing. Must not be called by interrupt handlers.
 *
 * hal_can.h: classic frames only, so a second rate is HAL_ERANGE; frames of CAN FD on the bus are errors for
 * this chip, and it disturbs them. 196 bit/s to 1 Mbit/s, 16 filters, 8 frames wait to be sent and one more is
 * being sent.
 *
 * hal_spi.h: one bus on any pins, from 78.2 kHz to 40 MHz, which is 80 MHz divided by a product of 2 to
 * 64 and 1 to 16. How fast it may be depends on how late the answers come, and no document says how
 * much of that is lost in the chip. After 64 bytes the clock rests for some 10 us.
 *
 * hal_i2s.h: one bus on any pins, from 2452 to 156 250 frames in a second. All usual rates from 8 to 96 kHz are exact,
 * others are HAL_ERANGE. The buffers take 16 KiB of RAM. While hal_store.h writes, which stops all interrupts for
 * 70 ms, what was to be played is repeated and what is recorded is lost, and hal_i2s_lost() does not count it.
 *
 * PWM: six outputs on any pins, from 10 Hz to 5 MHz. 0 and 4 share a timer, so do 1 and 5. The duty
 * is right to 1/4096 up to 9.7 kHz and to frequency / 80 MHz above. A new duty begins with a
 * period; if another frequency comes with it, one period may have the old duty at the new one.
 *
 * Analog inputs: IO0 to IO4, from 0 to 2500 mV and within 35 mV, against the reference in the chip;
 * hal_adc_mv() says it like that. Above, up to some 2700 mV, nothing is promised. There is no way to
 * measure the supply: hal_supply_mv() is missing, and hal_adc_read() takes the supply for 3300 mV
 * sharp. A module that the factory has not calibrated gives HAL_ERANGE, or 0.
 *
 * hal_timer.h: the beat is made from 16 MHz. Every other interrupt goes before it, so a tick may start
 * some microseconds late, but the next one is on time again. hal_cycles() stands still in hal_idle().
 *
 * hal_store.h: in the last 8 KiB of the flash, which stay as they are when esptool writes a new program. 100 000
 * erasures of each half. After the datasheet a write usually takes 0.1 s, and interrupts wait 70 ms of it in one
 * piece; on a real chip the longest of a dozen took 40 to 58 ms.
 *
 * hal_usb.h: the serial port that the chip has by itself; it stays there while the program is reset by the
 * computer, by the watchdog, or because of an error of the core. hal_usb_connected() may take 1.1 ms, for it waits for
 * the next frame. hal_usb_given_up() counts how often the computer has begun: ask for it, or for hal_usb_connected(),
 * ten times a second. After a reset of the whole chip, by EN or by the watchdog that stands behind, the port is away
 * for a moment, and the computer decides when it takes notice: the one with a real chip mostly did at once, but
 * sometimes only 1 to 3 s later, and what the program says meanwhile is lost. Let a program wait until the computer has
 * said something, and not for a time.
 *
 * Variables in the section `.noinit` keep what they hold over a reset, but not over a loss of the supply. The
 * linker keeps them below 0x3fccae00: what is above belongs to the program in the ROM when it loads over a cable. On
 * a real chip of revision 0.4 that started from its flash it used what is above 0x3fcde400.
 *
 * Reset: the pin EN switches the chip off and on, so hal_reset_reason() calls that
 * HAL_RESET_POWER. HAL_RESET_PIN means that a computer has asked for it through the USB port.
 *
 * Watchdog: it bites 1 ms after the time asked for at the latest, by the crystal. A second one with an oscillator of
 * its own is fed with it and bites after 8 s, or twice the time asked for if that is more: it is there for a crystal
 * that stands still and for a program that switches off the clock of the first. A computer that loads a program over
 * the USB port resets the chip, which stops the first but not the second; esptool stops that when it begins. A program
 * that sets the watchdog of the RTC to a short time by itself can be loaded once and then only with IO9 held while the
 * supply comes.
 *
 * Deep sleep: hal_sleep_deep() uses the mode Light-sleep of the chip, which keeps the RAM: 130 uA for the chip and some
 * 15 for its flash. What the chip calls Deep-sleep draws 5 uA, but it loses the RAM and starts the program anew. The
 * time is that of the slow oscillator, measured with the crystal before every sleep; on a real chip 10 s were 10 ms too
 * short. The watchdog stands still meanwhile; the second one behind it counts on, so a sleep of more than 8 s, or twice
 * the time of the watchdog if that is more, ends in a reset. Up to 4 ms are waited for as hal_sleep_ms() does.
 * Each sleep takes some 50 uC more, whatever its length: simulated, one of 10 ms after the other against 100 ms.
 * While a computer is at the USB port the chip waits like that for the whole time and the port stays; the computer
 * feeds it anyway. Its pull-down at IO18 tells, and a charger has none. A cable that is plugged in during a sleep is
 * found when that is over. Without a port, after hal_pin_mode(HAL_IO18, HAL_ANALOG), nobody looks. An input with
 * nothing at it takes 90 uA, measured. So inputs without a pull are off in the sleep, unless a peripheral,
 * hal_pin_watch() or hal_pin_wakes() listens to them.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdbool.h>
#include <stdint.h>

#define HAL_IN_RAM __attribute__((section(".ramcode"), noinline))

#define HAL_UART_BUFFER 256

/* The number that Espressif gives the pin. IO11 to IO17 lead to the flash inside the module. */
typedef uint8_t hal_pin;
enum {
    HAL_IO0,
    HAL_IO1,
    HAL_IO2,
    HAL_IO3,
    HAL_IO4,
    HAL_IO5,
    HAL_IO6,
    HAL_IO7,
    HAL_IO8,
    HAL_IO9,
    HAL_IO10,
    HAL_IO18 = 18,
    HAL_IO19,
    HAL_IO20,
    HAL_IO21,
    HAL_NO_PIN = 255,
};
enum { HAL_UART0, HAL_UART1 };
enum { HAL_LEDC0, HAL_LEDC1, HAL_LEDC2, HAL_LEDC3 }; /* timers of the PWM */

typedef struct {
    hal_pin sda, scl;
} hal_i2c;
typedef struct {
    hal_pin tx, rx;
    uint8_t unit;
} hal_uart;
/* One pin that is both, or with a transceiver between two */
#define HAL_HAS_HALF
typedef hal_uart hal_half;
#define HAL_HAS_USB
#define HAL_HAS_TIMER
#define HAL_HAS_SLEEP
#define HAL_HAS_PULSES
#define HAL_HAS_CAN
#define HAL_CAN_BUFFER 32
typedef struct {
    hal_pin tx, rx;
} hal_can;
#define HAL_HAS_STORE
#define HAL_STORE_BYTES 2040
#define HAL_STORE_MS 700 /* DS table 5-10, the longest: 500 for a sector and 5 for each of 32 pieces; and checksums */
#define HAL_HAS_SPI
typedef struct {
    hal_pin sck, mosi, miso;
} hal_spi;
#define HAL_HAS_I2S
#define HAL_I2S_WAIT 768
#define HAL_I2S_LATE 256
typedef struct {
    hal_pin bck, ws, play, record;
} hal_i2s;
typedef struct {
    hal_pin dp, dm;
} hal_usb;
typedef struct {
    hal_pin pin;
    uint8_t timer, channel;
} hal_pwm;
typedef struct {
    hal_pin pin;
    uint8_t channel;
} hal_adc;

/* Only here, for hal.h has nothing like it: `handler` is called from an interrupt when the level of
 * the pin changes that way, until HAL_EDGE_NONE. Changes that follow each other faster than the
 * handler returns are one. */
typedef enum { HAL_EDGE_NONE, HAL_EDGE_RISING, HAL_EDGE_FALLING, HAL_EDGE_BOTH } hal_edge;
void hal_pin_watch(hal_pin pin, hal_edge edge, void (*handler)(void));

/* Millivolts, or HAL_ERANGE. Takes some 20 us, in which interrupts have to wait. */
int hal_adc_mv(hal_adc in);
/* startup.c has made the flash fast, and read it right after that. If not, the program runs as slowly as the ROM left
 * it. */
bool hal_flash_is_fast(void);

#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_I2C(sda, scl, unit) ((hal_i2c){HAL_##sda, HAL_##scl})
#define HAL_UART(tx, rx, unit) ((hal_uart){HAL_##tx, HAL_##rx, HAL_##unit})
#define HAL_PWM(pin, timer, channel, complementary) ((hal_pwm){HAL_##pin, HAL_##timer, channel})
#define HAL_USBFS(dp, dm, unit) ((hal_usb){HAL_##dp, HAL_##dm})
#define HAL_CAN(tx, rx, unit) ((hal_can){HAL_##tx, HAL_##rx})
#define HAL_SPI(sck, mosi, miso, unit) ((hal_spi){HAL_##sck, HAL_##mosi, HAL_##miso})
#define HAL_I2S(bck, ws, play, record, unit) ((hal_i2s){HAL_##bck, HAL_##ws, HAL_##play, HAL_##record})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin, channel})
#define HAL_HALF(data, unit) ((hal_half){HAL_##data, HAL_##data, HAL_##unit})
#define HAL_HALF_OF(port) (port)

#endif
