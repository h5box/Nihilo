/* The second round of questions to the chip that it runs on. Sent a letter, it
 * answers with lines `name value`, then `done`. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_timer.h"
#include "hal_usb.h"

__attribute__((always_inline)) static inline uint32_t now(void) {
    uint32_t v;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(v));
    return v;
}

/* Not those of irq.h, which would bring everything here into RAM. */
__attribute__((always_inline)) static inline uint32_t irq_off(void) {
    uint32_t was;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(was) : : "memory");
    return was & 8;
}

__attribute__((always_inline)) static inline void irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

static void number(int32_t value) {
    char text[12];
    int at = sizeof text - 1;
    uint32_t rest = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest);
    if (value < 0)
        text[--at] = '-';
    hal_usb_puts(BOARD_HOST, text + at);
}

static void say(const char *name, int32_t value) {
    hal_usb_puts(BOARD_HOST, name);
    hal_usb_puts(BOARD_HOST, " ");
    number(value);
    hal_usb_puts(BOARD_HOST, "\r\n");
}

typedef uint32_t block(void *p, uint32_t x, uint32_t y);

/* Cycles from in front of the first to behind the last of `count` times `body`;
 * all instructions of 32 bits unless they say otherwise, and in front of them
 * the start of a line of the cache. */
#define BLOCK(name, where, count, body)                                                                                \
    __attribute__((naked, noinline, used, section(where))) static uint32_t name(                                       \
        __attribute__((unused)) void *p, __attribute__((unused)) uint32_t x, __attribute__((unused)) uint32_t y) {     \
        __asm__(".option push\n .option norvc\n j 1f\n .balign 32\n nop\n nop\n "                                      \
                "nop\n nop\n nop\n nop\n nop\n"                                                                        \
                "1: csrr a4, 0x7e2\n .rept " #count "\n" body "\n .endr\n csrr a5, 0x7e2\n sub a0, a5, a4\n ret\n"     \
                " 9: jr t0\n .option pop");                                                                            \
    }

BLOCK(ram_divu, ".ramcode", 64, "divu a3, a1, a2")
BLOCK(ram_div, ".ramcode", 64, "div a3, a1, a2")
BLOCK(ram_remu, ".ramcode", 64, "remu a3, a1, a2")
BLOCK(ram_div_use, ".ramcode", 64, "divu a3, a1, a2\n add a3, a3, a1")
BLOCK(ram_lw, ".ramcode", 64, "lw a3, 0(a0)")
BLOCK(ram_lh, ".ramcode", 64, "lh a3, 0(a0)")
BLOCK(ram_sw, ".ramcode", 64, "sw a1, 0(a0)")

/* What is mapped at 0x3c000000 are the first bytes of the flash, 64 KiB for
 * each page of the unit that maps. */
#define FLASH 0x3c000000u
#define WAY                                                                                                            \
    2048u /* 16 KiB in 8 ways of lines of 32 bytes: so far apart are lines that                                        \
             take the same place */

HAL_IN_RAM static uint32_t cost(uint32_t address) {
    uint32_t from = now();
    (void)*(const volatile uint32_t *)address;
    __asm__ volatile("fence");
    return now() - from;
}

static void flash(void) {
    say("spi0_clock", (int32_t)REG(0x60003014));
    say("spi0_user2", (int32_t)REG(0x60003020));
    uint32_t before = irq_off(), least = ~0u, most = 0;
    for (uint32_t i = 0; i < 512; i++)
        cost(FLASH + 0x8000 + 32 * i);
    for (uint32_t i = 0; i < 512; i++) {
        uint32_t c = cost(FLASH + 32 * i);
        least = c < least ? c : least;
        most = c > most ? c : most;
    }
    irq_on(before);
    say("missing_line_least", (int32_t)least);
    say("missing_line_most", (int32_t)most);
}

/* Which of nine lines that share eight places is gone after the ninth: a digit
 * for each, how often out of 9. */
HAL_IN_RAM static void gone(uint32_t set, int again, uint8_t *count) {
    const uint32_t a = FLASH + 0x4000 + 32 * set, b = a + 9 * WAY;
    for (int probe = 0; probe < 9; probe++) {
        count[probe] = 0;
        for (int round = 0; round < 9; round++) {
            uint32_t before = irq_off();
            for (uint32_t i = 0; i < 24; i++)
                cost(b + i % 12 * WAY);
            for (uint32_t i = 0; i < 8; i++)
                cost(a + i * WAY);
            if (again >= 0)
                cost(a + (uint32_t)again * WAY);
            cost(a + 8 * WAY);
            count[probe] += cost(a + (uint32_t)probe * WAY) > 60;
            irq_on(before);
        }
    }
}

static void ways(void) {
    static const char *const names[] = {"gone_of_9", "gone_of_9_first_used_again", "gone_of_9_fourth_used_again"};
    static const int again[] = {-1, 0, 3};
    for (int k = 0; k < 3; k++) {
        uint8_t count[9];
        gone(17, again[k], count);
        hal_usb_puts(BOARD_HOST, names[k]);
        for (int i = 0; i < 9; i++) {
            char digit[] = {' ', (char)('0' + count[i]), 0};
            hal_usb_puts(BOARD_HOST, digit);
        }
        hal_usb_puts(BOARD_HOST, "\r\n");
    }
}

static void divisions(void) {
    static const uint32_t pairs[][2] = {
        {0, 1},
        {1, 1},
        {77, 7},
        {7, 77},
        {65535, 3},
        {0x7fffffff, 3},
        {0xffffffff, 1},
        {0xffffffff, 0xffffffff},
        {0x80000000, 0xffffffff},
        {5, 0},
    };
    static uint32_t cell[2];
    for (size_t i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        uint32_t x = pairs[i][0], y = pairs[i][1], before = irq_off();
        uint32_t u = ram_divu(cell, x, y), s = ram_div(cell, x, y), r = ram_remu(cell, x, y),
                 use = ram_div_use(cell, x, y);
        irq_on(before);
        say("dividend", (int32_t)x);
        say(" divisor", (int32_t)y);
        say(" divu", (int32_t)u);
        say(" div", (int32_t)s);
        say(" remu", (int32_t)r);
        say(" divu_use", (int32_t)use);
    }
}

/* The beat of a control loop: how far apart two of them are, at least and at
 * most, while main() does something. */
static struct {
    volatile uint32_t count;
    uint32_t last, least, most;
} beat;

HAL_IN_RAM static void on_beat(void *context) {
    (void)context;
    uint32_t t = now(), d = t - beat.last;
    beat.last = t;
    if (beat.count++ > 1) {
        beat.least = d < beat.least ? d : beat.least;
        beat.most = d > beat.most ? d : beat.most;
    }
}

static void beats_while(const char *what, void (*work)(void)) {
    uint32_t before = irq_off();
    beat.count = 0;
    beat.least = ~0u;
    beat.most = 0;
    irq_on(before);
    while (beat.count < 20000)
        work();
    uint32_t least = beat.least, most = beat.most;
    say(what, (int32_t)least);
    say(" most", (int32_t)most);
}

HAL_IN_RAM static void nothing(void) {}
HAL_IN_RAM static void divides(void) {
    static volatile uint32_t x = 0xffffffff, y = 3;
    for (int i = 0; i < 32; i++)
        x = x / y | 0x80000000;
}
static void misses(void) {
    static uint32_t at;
    at = (at + 9 * 32) % 0x20000;
    (void)*(const volatile uint32_t *)(FLASH + at);
}
static void counts_bits(void) {
    uint32_t before = irq_off();
    irq_on(before);
}
static void asks_time(void) {
    (void)hal_micros();
    (void)hal_millis();
}

static void beats(void) {
    hal_every(20000, on_beat, NULL);
    beats_while("every_4000_least_idle", nothing);
    beats_while("every_4000_least_dividing", divides);
    beats_while("every_4000_least_missing_lines", misses);
    beats_while("every_4000_least_interrupts_off_and_on", counts_bits);
    beats_while("every_4000_least_asking_the_time", asks_time);
    hal_every(0, NULL, NULL);
}

/* I2C with nobody there: only the weak resistors of the pins hold the lines up,
 * or one of them down. */
static void wires(void) {
    static const hal_i2c bus = {HAL_IO4, HAL_IO5};
    static const uint32_t rates[] = {100000, 400000};
    uint8_t byte = 0;
    for (size_t r = 0; r < 2; r++) {
        for (int k = 0; k < 3; k++) {
            hal_i2c_init(bus, rates[r]);
            IO_MUX_GPIO(HAL_IO4) = (IO_MUX_GPIO(HAL_IO4) & ~(FUN_WPU | FUN_WPD)) | (k == 1 ? FUN_WPD : FUN_WPU);
            IO_MUX_GPIO(HAL_IO5) = (IO_MUX_GPIO(HAL_IO5) & ~(FUN_WPU | FUN_WPD)) | (k == 2 ? FUN_WPD : FUN_WPU);
            hal_delay_us(200);
            uint32_t from = now();
            int e = hal_i2c_read(bus, 0x44, &byte, 1);
            uint32_t took = now() - from;
            say(k == 0 ? "i2c_nobody" : k == 1 ? "i2c_sda_low" : "i2c_scl_low", e);
            say(" hertz", (int32_t)rates[r]);
            say(" cycles", (int32_t)took);
        }
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
    hal_pin_mode(HAL_IO5, HAL_IN);
}

static void unaligned(void) {
    static uint32_t cell[4];
    char *at = (char *)cell;
    uint32_t before = irq_off();
    uint32_t w0 = ram_lw(at, 0, 0), w1 = ram_lw(at + 1, 0, 0), w2 = ram_lw(at + 2, 0, 0), h1 = ram_lh(at + 1, 0, 0),
             h3 = ram_lh(at + 3, 0, 0), s2 = ram_sw(at + 2, 0, 0);
    irq_on(before);
    say("lw_at_0", (int32_t)w0);
    say("lw_at_1", (int32_t)w1);
    say("lw_at_2", (int32_t)w2);
    say("lh_at_1", (int32_t)h1);
    say("lh_at_3", (int32_t)h3);
    say("sw_at_2", (int32_t)s2);
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    for (;;) {
        int c = hal_usb_get(BOARD_HOST);
        if (c < 0) {
            hal_idle();
            continue;
        }
        switch (c) {
        case 'f':
            flash();
            break;
        case 'w':
            ways();
            break;
        case 'd':
            divisions();
            break;
        case 'b':
            beats();
            break;
        case 'i':
            wires();
            break;
        case 'x':
            unaligned();
            break;
        default:
            continue;
        }
        hal_usb_puts(BOARD_HOST, "done\r\n");
    }
}
