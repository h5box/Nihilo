/* What do the pins of an RP2040 do with nothing at them? How fast their own resistors pull them, how soon a pin is read
 * back that the chip drives itself, whether both resistors keep a level, what I2C and the converter make of it: of
 * all this the datasheet gives ranges or nothing, and the model has the middle of a range or an estimate.
 *
 * GPIO2, 3, 5, 15, 26 and 27 have to be open: they are driven, for some microseconds each time. The program lies in the
 * RAM, writes no flash, leaves the core voltage alone and stays at 125 MHz. Half a minute after the results began,
 * which the computer hears at a serial port over USB every two seconds, the chip is the drive RPI-RP2 again. */
#include <stdbool.h>
#include <stdint.h>

#include "board.h"
#include "hal.h"
#include "hal_usb.h"
#include "rp2040.h"

#define COUNT(a) (sizeof(a) / sizeof *(a))
#define REG(address) (*(volatile uint32_t *)(address))
#define SET(address) REG((address) + 0x2000)
#define CLEAR(address) REG((address) + 0x3000)
/* PADS_BANK0, DS 2.19.6.3 */
enum { FAST = 1, SCHMITT = 2, DOWN = 4, UP = 8, MA_4 = 1 << 4, HEARS = 1 << 6 };
#define SYNC_BYPASS 0x4000400cu
enum { RESET_SYSCFG = 18 };
enum { SIO = 5, NOBODY = 31, SDA = 2, SCL = 3 };

static char text[8192];
static uint32_t length;

static void put(const char *s) {
    for (; *s && length < sizeof text; s++)
        text[length++] = *s;
}
static void put_number(uint32_t value) {
    char digits[11];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    put(digits + at);
}
static void say(const char *group, const char *name, uint32_t value) {
    put(group);
    put(name);
    put(" ");
    put_number(value);
    put("\r\n");
}
/* A line for each pin or speed: `group_12_name value` */
static void say_of(const char *group, uint32_t which, const char *name, uint32_t value) {
    put(group);
    put_number(which);
    say("_", name, value);
}

__attribute__((always_inline)) static inline uint32_t now(void) {
    return REG(SYST_CVR);
}
__attribute__((always_inline)) static inline uint32_t between(uint32_t first, uint32_t second) {
    return (first - second) & 0xffffff;
}

/* -------------------------------------------------------- pins by themselves */

static void pad(uint32_t pin, uint32_t pulls) {
    REG(PADS_GPIO(pin)) = MA_4 | HEARS | SCHMITT | pulls;
    REG(IO_CTRL(pin)) = SIO;
}
static void lets_go(uint32_t pin) {
    REG(SIO_GPIO_OE_CLR) = BIT(pin);
}
static void drives(uint32_t pin, bool high) {
    REG(high ? SIO_GPIO_OUT_SET : SIO_GPIO_OUT_CLR) = BIT(pin);
    REG(SIO_GPIO_OE_SET) = BIT(pin);
}

/* Writes a word and returns what the word at `from` says after `nops` cycles and a few that are always the same. */
enum { NOPS = 1024 };
__attribute__((noinline, naked)) static uint32_t after(uint32_t at, uint32_t value, uint32_t nops, uint32_t from) {
    __asm__ volatile("push {r4, lr}\n ldr r4, 1f\n lsls r2, r2, #1\n subs r4, r4, r2\n str r1, [r0]\n bx r4\n"
                     ".balign 4\n 1: .word 2f + 1\n .rept %c0\n nop\n .endr\n 2: ldr r0, [r3]\n pop {r4, pc}"
                     :
                     : "i"(NOPS));
}

/* A pin that was held at one level is left to its resistor. After how many cycles is it seen at the other one? */
static void ask_pull(uint32_t pin, bool up) {
    uint32_t first = NOPS, sure = 0;
    pad(pin, up ? UP : DOWN);
    for (uint32_t round = 0; round < 4; round++)
        for (uint32_t n = 0; n < NOPS; n++) {
            drives(pin, !up);
            hal_delay_us(2);
            bool high = after(SIO_GPIO_OE_CLR, BIT(pin), n, SIO_GPIO_IN) & BIT(pin);
            if (high == up && n < first)
                first = n;
            if (high != up && n >= sure)
                sure = n + 1;
        }
    say_of("pin_", pin, up ? "pulled_up_first" : "pulled_down_first", first);
    say_of("pin_", pin, up ? "pulled_up_always" : "pulled_down_always", sure);
}

/* The level that it has kept for `us` after it was held, with these resistors */
static bool keeps(uint32_t pin, uint32_t pulls, bool high, uint32_t us) {
    pad(pin, pulls);
    drives(pin, high);
    hal_delay_us(5);
    lets_go(pin);
    hal_delay_us(us);
    return REG(SIO_GPIO_IN) & BIT(pin);
}

/* What the pin says in each of ten cycles after the write, the first in bit 0 */
#define FIVE "ldr %0, [%4]\n ldr %1, [%4]\n ldr %2, [%4]\n ldr %3, [%4]\n ldr %4, [%4]"
#define FIVE_ARE(a, b, c, d, e, at, value)                                                                             \
    "=&l"(a), "=&l"(b), "=&l"(c), "=&l"(d), "+l"(e) : "l"(value), "l"(at) : "memory"
__attribute__((noinline)) static uint32_t follows(uint32_t at, uint32_t back, uint32_t pin) {
    uint32_t a, b, c, d, e = SIO_GPIO_IN, f = SIO_GPIO_IN;
    __asm__ volatile("str %5, [%6]\n" FIVE : FIVE_ARE(a, b, c, d, e, at, BIT(pin)));
    uint32_t seen =
        (a >> pin & 1) | (b >> pin & 1) << 1 | (c >> pin & 1) << 2 | (d >> pin & 1) << 3 | (e >> pin & 1) << 4;
    REG(back) = BIT(pin);
    hal_delay_us(5);
    __asm__ volatile("str %5, [%6]\n nop\n nop\n nop\n nop\n nop\n" FIVE : FIVE_ARE(a, b, c, d, f, at, BIT(pin)));
    return seen | (a >> pin & 1) << 5 | (b >> pin & 1) << 6 | (c >> pin & 1) << 7 | (d >> pin & 1) << 8 |
           (f >> pin & 1) << 9;
}
static void ask_echo(uint32_t pin, const char *rises, const char *falls, uint32_t strength) {
    REG(PADS_GPIO(pin)) = HEARS | SCHMITT | strength;
    REG(IO_CTRL(pin)) = SIO;
    drives(pin, false);
    hal_delay_us(5);
    say_of("pin_", pin, rises, follows(SIO_GPIO_OUT_SET, SIO_GPIO_OUT_CLR, pin));
    hal_delay_us(5);
    say_of("pin_", pin, falls, follows(SIO_GPIO_OUT_CLR, SIO_GPIO_OUT_SET, pin));
    lets_go(pin);
}

/* Asleep, from the write that raises the pin to behind its interrupt */
static void ask_edge(uint32_t pin) {
    enum { IRQ = 13, INTE = 0x40014100, INTR = 0x400140f0, RISES = 8 };
    uint32_t word = 4 * (pin / 8), bit = (uint32_t)RISES << 4 * (pin % 8), before, later;
    pad(pin, 0);
    drives(pin, false);
    hal_delay_us(5);
    REG(INTR + word) = bit;
    SET(INTE + word) = bit;
    REG(NVIC_ISPR(IRQ) + 0x80) = BIT(IRQ);
    REG(NVIC_ISER(IRQ)) = BIT(IRQ);
    __asm__ volatile("ldr %0, [%2]\n str %3, [%4]\n wfi\n ldr %1, [%2]"
                     : "=&l"(before), "=&l"(later)
                     : "l"(SYST_CVR), "l"(BIT(pin)), "l"(SIO_GPIO_OUT_SET)
                     : "memory");
    say_of("pin_", pin, "edge_wakes", between(before, later));
    say_of("pin_", pin, "edge_told", REG(INTR + word) >> 4 * (pin % 8) & 15);
    REG(NVIC_ISER(IRQ) + 0x80) = BIT(IRQ);
    CLEAR(INTE + word) = bit;
    REG(INTR + word) = bit;
    REG(NVIC_ISPR(IRQ) + 0x80) = BIT(IRQ);
    lets_go(pin);
}

static void ask_pins(void) {
    static const uint8_t pins[] = {SDA, SCL, 5, 15, 26, 27};
    for (uint32_t i = 0; i < COUNT(pins); i++) {
        uint32_t pin = pins[i];
        ask_pull(pin, true);
        ask_pull(pin, false);
        /* Both resistors: the pad keeps the level that is there (DS 2.19.4.1). */
        say_of("pin_", pin, "both_from_low", keeps(pin, UP | DOWN, false, 100));
        say_of("pin_", pin, "both_from_high", keeps(pin, UP | DOWN, true, 100));
        /* Nothing holds it but what it has: the sooner it forgets, the more leaks. */
        for (uint32_t us = 100; us <= 10000; us *= 10) {
            say_of("pin_", pin, "alone_low_after_us_", us);
            length -= 2;
            put(keeps(pin, 0, false, us) ? " 1\r\n" : " 0\r\n");
            say_of("pin_", pin, "alone_high_after_us_", us);
            length -= 2;
            put(keeps(pin, 0, true, us) ? " 1\r\n" : " 0\r\n");
        }
        pad(pin, 0);
    }
    ask_echo(5, "rises_2ma_slow", "falls_2ma_slow", 0);
    ask_echo(5, "rises_4ma_slow", "falls_4ma_slow", MA_4);
    ask_echo(5, "rises_12ma_fast", "falls_12ma_fast", 3 << 4 | FAST);
    ask_echo(15, "rises_4ma_slow", "falls_4ma_slow", MA_4);
    /* Without the two flip-flops between the pins and the core (DS 2.21, PROC_IN_SYNC_BYPASS) */
    CLEAR(RESETS_RESET) = BIT(RESET_SYSCFG);
    while (!(REG(RESETS_DONE) & BIT(RESET_SYSCFG))) {
    }
    SET(SYNC_BYPASS) = BIT(5);
    ask_echo(5, "rises_bypassed", "falls_bypassed", MA_4);
    CLEAR(SYNC_BYPASS) = BIT(5);
    ask_edge(5);
    ask_edge(15);
}

/* ------------------------------------------------------------ the converter */

static uint32_t convert(uint32_t channel) {
    REG(ADC_CS) = 1 | 1 << 2 | channel << 12;
    while (!(REG(ADC_CS) & BIT(8))) {
    }
    return REG(ADC_RESULT);
}

/* The mean of 256 in thousandths, and the least and the most */
static void ask_level(uint32_t pin, const char *what, uint32_t pulls) {
    uint32_t sum = 0, least = 4095, most = 0;
    REG(IO_CTRL(pin)) = NOBODY;
    REG(PADS_GPIO(pin)) = 1 << 7 | pulls;
    hal_delay_us(1000);
    uint32_t first = convert(pin - 26);
    for (uint32_t i = 0; i < 256; i++) {
        uint32_t code = convert(pin - 26);
        sum += code;
        least = code < least ? code : least;
        most = code > most ? code : most;
    }
    put("adc_");
    say_of("", pin, what, sum * 125 / 32);
    static const char *const names[] = {"_first", "_least", "_most"};
    uint32_t values[] = {first, least, most};
    for (uint32_t i = 0; i < COUNT(names); i++) {
        put("adc_");
        put_number(pin);
        put("_");
        say(what, names[i], values[i]);
    }
}

static void ask_converter(void) {
    hal_adc_read((hal_adc){.pin = 26}); /* sets it up */
    for (uint32_t pin = 26; pin <= 27; pin++) {
        ask_level(pin, "up", UP);
        ask_level(pin, "down", DOWN);
        ask_level(pin, "both", UP | DOWN);
    }
    /* What a conversion takes with it from the pin before it, against the resistor of the next */
    REG(PADS_GPIO(26)) = 1 << 7 | UP;
    REG(PADS_GPIO(27)) = 1 << 7 | DOWN;
    hal_delay_us(1000);
    convert(0);
    say("adc_", "low_behind_high", convert(1));
    say("adc_", "low_again", convert(1));
    say("adc_", "high_behind_low", convert(0));
    say("adc_", "high_again", convert(0));
}

/* ---------------------------------------------------------------------- I2C */

enum {
    I2C = 0x40048000,
    I2C_CON = I2C + 0x00,
    I2C_TAR = I2C + 0x04,
    I2C_DATA = I2C + 0x10,
    I2C_FS_HIGH = I2C + 0x1c,
    I2C_RAW = I2C + 0x34,
    I2C_ENABLE = I2C + 0x6c,
    I2C_STATUS = I2C + 0x70,
    I2C_HOLD = I2C + 0x7c,
    I2C_SOURCE = I2C + 0x80,
    I2C_SPIKES = I2C + 0xa0,
    ABRT = 1 << 6,
    I2C_RESET = 4,
};

static void bus_pins(uint32_t sda_over, uint32_t scl_over) {
    lets_go(SDA);
    lets_go(SCL);
    REG(PADS_GPIO(SDA)) = MA_4 | HEARS | SCHMITT | UP;
    REG(PADS_GPIO(SCL)) = MA_4 | HEARS | SCHMITT | UP;
    REG(IO_CTRL(SDA)) = sda_over << 16 | 3;
    REG(IO_CTRL(SCL)) = scl_over << 16 | 3;
    hal_delay_us(10);
}

/* The numbers of the SDK of Raspberry Pi for these speeds: 2/5 of a period high, and spikes of 1/16 of the low part.
 * `high` and `low` in cycles of 8 ns */
static void unit_starts(uint32_t hertz) {
    uint32_t period = (HERTZ + hertz / 2) / hertz, low = period * 3 / 5;
    SET(RESETS_RESET) = BIT(I2C_RESET);
    CLEAR(RESETS_RESET) = BIT(I2C_RESET);
    while (!(REG(RESETS_DONE) & BIT(I2C_RESET))) {
    }
    REG(I2C_ENABLE) = 0;
    REG(I2C_CON) = BIT(6) | BIT(5) | 2 << 1 | 1; /* "fast" for all, as there */
    REG(I2C_TAR) = 0x42;
    REG(I2C_FS_HIGH) = period - low;
    REG(I2C_FS_HIGH + 4) = low;
    REG(I2C_SPIKES) = low < 16 ? 1 : low / 16;
    REG(I2C_HOLD) = hertz < 1000000 ? HERTZ * 3 / 10000000 + 1 : HERTZ * 3 / 25000000 + 1;
    REG(I2C_ENABLE) = 1;
}

/* The pins every three cycles, 1.5 bytes at 100 kHz */
enum { SAMPLES = 6144 };
static uint32_t samples[SAMPLES];
__attribute__((noinline)) static void watches(void) {
    uint32_t *to = samples, *end = samples + SAMPLES, from = SIO_GPIO_IN, word;
    __asm__ volatile("1:\n .rept 32\n ldr %1, [%2]\n stmia %0!, {%1}\n .endr\n cmp %0, %3\n bne 1b"
                     : "+l"(to), "=&l"(word)
                     : "l"(from), "l"(end)
                     : "cc", "memory");
}

/* Nobody answers. How long is SCL low and high, in samples, and what does the unit say? */
static void ask_unit(uint32_t hertz) {
    uint32_t khz = hertz / 1000, least[2] = {~0u, ~0u}, most[2] = {0, 0}, edges = 0, since = 0;
    unit_starts(hertz);
    bus_pins(0, 0);
    REG(I2C_DATA) = BIT(9) | 0x55;
    watches();
    for (uint32_t i = 1; i < SAMPLES; i++) {
        uint32_t was = samples[i - 1] >> SCL & 1;
        if (was == (samples[i] >> SCL & 1))
            continue;
        edges++;
        if (edges > 1 && edges <= 18) { /* the nine clocks of the address; before the first edge it is at rest */
            least[was] = i - since < least[was] ? i - since : least[was];
            most[was] = i - since > most[was] ? i - since : most[was];
        }
        since = i;
    }
    hal_delay_us(200);
    say_of("i2c_", khz, "edges", edges);
    say_of("i2c_", khz, "low_least", least[0]);
    say_of("i2c_", khz, "low_most", most[0]);
    say_of("i2c_", khz, "high_least", least[1]);
    say_of("i2c_", khz, "high_most", most[1]);
    say_of("i2c_", khz, "aborted", REG(I2C_RAW) >> 6 & 1);
    say_of("i2c_", khz, "source", REG(I2C_SOURCE) & 0x1ffff);
    say_of("i2c_", khz, "status", REG(I2C_STATUS));
}

/* One wire is low for the unit, whatever it does: it hears so (DS 2.19.6.1, INOVER). */
static void ask_stuck(const char *group, uint32_t sda_over, uint32_t scl_over) {
    unit_starts(100000);
    bus_pins(sda_over, scl_over);
    hal_delay_us(100);
    say(group, "status_before", REG(I2C_STATUS));
    REG(I2C_DATA) = BIT(9) | 0x55;
    hal_delay_us(1000);
    say(group, "status", REG(I2C_STATUS));
    say(group, "raw", REG(I2C_RAW));
    say(group, "source", REG(I2C_SOURCE) & 0x1ffff);
    say(group, "pins", REG(SIO_GPIO_IN) >> SDA & 3);
    REG(I2C_ENABLE) = 0;
}

/* Our driver on the same open wires, with the resistors of the chip only */
static void ask_driver(uint32_t hertz) {
    hal_i2c bus = {.sda = SDA, .scl = SCL, .unit = HAL_I2C1};
    static const uint8_t bytes[] = {0x55};
    uint32_t khz = hertz / 1000;
    hal_i2c_init(bus, hertz);
    SET(PADS_GPIO(SDA)) = UP;
    SET(PADS_GPIO(SCL)) = UP;
    hal_delay_us(10);
    uint32_t began = now();
    int e = hal_i2c_write(bus, 0x42, bytes, sizeof bytes);
    uint32_t lasts = between(began, now());
    say_of("driver_", khz, "nobody", e == HAL_ENACK);
    say_of("driver_", khz, "cycles", lasts);
}

static void ask_i2c(void) {
    static const uint32_t speeds[] = {100000, 400000, 1000000};
    for (uint32_t i = 0; i < COUNT(speeds); i++)
        ask_unit(speeds[i]);
    ask_stuck("i2c_scl_low_", 0, 2);
    ask_stuck("i2c_sda_low_", 2, 0);
    SET(RESETS_RESET) = BIT(I2C_RESET);
    ask_driver(100000);
    ask_driver(400000);
}

/* --------------------------------------------------------------- the result */

static _Noreturn void leaves(void) {
    io_rom_call(io_rom_find("UB"), 0, 0, 0, 0);
    for (;;)
        hal_idle();
}

/* Nothing to show without interrupts, but the board is ready for the next program. */
void HardFault_Handler(void);
void HardFault_Handler(void) {
    leaves();
}

int main(void) {
    enum { SHOWN_MS = 30000, EACH_MS = 2000 };
    hal_init();
    REG(SYST_RVR) = 0xffffff;
    REG(SYST_CVR) = 0;
    REG(SYST_CSR) = 5;
    put("# An RP2040 has asked its own pins: https://github.com/h5box/nihilo, examples/truth/rp2040-pins\r\n");
    uint32_t old = io_irq_off();
    ask_pins();
    ask_converter();
    ask_i2c();
    static const uint8_t used[] = {SDA, SCL, 5, 15, 26, 27};
    for (uint32_t i = 0; i < COUNT(used); i++)
        hal_pin_mode(used[i], HAL_ANALOG);
    io_irq_restore(old);
    say("", "pins_done", 1);

    hal_usb_init(BOARD_HOST);
    for (uint32_t began = hal_millis(); hal_millis() - began < SHOWN_MS; hal_sleep_ms(EACH_MS))
        hal_usb_write(BOARD_HOST, text, length);
    leaves();
}
