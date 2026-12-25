/* What the ROM of an ESP32-C3 leaves to a program that it starts from flash, and what the system timer, the calibration
 * of the slow oscillator and the converter do when they are set as Espressif's software sets them.
 *
 * Every 3 s it says all of it on USB, lines `name value ..` from `begin` to `done`. It writes no flash and no eFuse,
 * drives no pin, and keeps the radio off. IO2 gets its pull-up and IO3 its pull-down. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_usb.h"

__attribute__((always_inline)) static inline uint32_t now(void) {
    uint32_t v;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(v));
    return v;
}

__attribute__((always_inline)) static inline uint32_t irq_off(void) {
    uint32_t was;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(was) : : "memory");
    return was & 8;
}
__attribute__((always_inline)) static inline void irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

static void say(const char *text) {
    hal_usb_puts(BOARD_HOST, text);
}
static void number(uint32_t v) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do
        text[--at] = (char)('0' + v % 10);
    while (v /= 10);
    text[--at] = ' ';
    say(text + at);
}
static void hex(uint32_t v) {
    char text[10];
    for (int i = 0; i < 8; i++)
        text[1 + i] = "0123456789abcdef"[v >> (28 - 4 * i) & 15];
    text[0] = ' ', text[9] = 0;
    say(text);
}
static void end(void) {
    say("\r\n");
}

/* ------------------------------------------------------------------ the first moment */

enum { MSTATUS, CYCLES, MTVEC, MSCRATCH, MEPC, MCAUSE, STACK, BACK, FIRST };
static const char *const first_names[FIRST] = {"mstatus", "cycles", "mtvec", "mscratch", "mepc", "mcause", "sp", "ra"};

static const struct {
    const char *name;
    uint32_t base, words;
} units[] = {
    {"interrupts", 0x600c2000, 0x66}, {"system", 0x600c0000, 0x29}, {"systimer", 0x60023000, 0x1d},
    {"timg0", 0x6001f048, 15},        {"timg1", 0x60020048, 15},    {"saradc", 0x60040000, 0x18},
    {"rtc", 0x60008000, 0x48},        {"usb", 0x60043004, 0x14},    {"uart0", 0x60000004, 0x1f},
    {"spi0", 0x60003000, 0x18},       {"cache", 0x600c4000, 0x40},  {"syscon", 0x60026000, 0x2c},
};
enum { UNITS = sizeof units / sizeof units[0], WORDS = 520 };

__attribute__((section(".noinit"), used)) static uint32_t at_first[FIRST], found[WORDS];

__attribute__((used, noinline)) static void look(void) {
    uint32_t *to = found;
    for (int i = 0; i < UNITS; i++)
        for (uint32_t k = 0; k < units[i].words; k++)
            *to++ = REG(units[i].base + 4 * k);
}

/* This lies between the two words that the ROM looks for and the start of startup.c, which it then goes to: files of
 * the package are linked first. The first instruction reads mstatus. */
__attribute__((naked, used, section(".magic"))) static void before_start(void) {
    __asm__("csrr t1, mstatus\n"
            "csrr t2, 0x7e2\n"
            "csrci mstatus, 8\n"
            "lui t0, %hi(at_first)\n"
            "addi t0, t0, %lo(at_first)\n"
            "sw t1, 0(t0)\n"
            "sw t2, 4(t0)\n"
            "csrr t1, mtvec\n"
            "sw t1, 8(t0)\n"
            "csrr t1, mscratch\n"
            "sw t1, 12(t0)\n"
            "csrr t1, mepc\n"
            "sw t1, 16(t0)\n"
            "csrr t1, mcause\n"
            "sw t1, 20(t0)\n"
            "sw sp, 24(t0)\n"
            "sw ra, 28(t0)\n"
            "lui sp, %hi(_estack)\n"
            "addi sp, sp, %lo(_estack)\n"
            "call look\n"
            "tail _start\n");
}

/* Which registers of the core there are: an exception steps over the reading. */
__attribute__((naked, used, aligned(256))) static void steps_over(void) {
    __asm__("csrw mscratch, t0\n"
            "csrr t0, mepc\n"
            "addi t0, t0, 4\n"
            "csrw mepc, t0\n"
            "csrr t0, mscratch\n"
            "li a1, 1\n"
            "mret\n");
}
#define CORE(name)                                                                                                     \
    do {                                                                                                               \
        uint32_t was, vectors;                                                                                         \
        register uint32_t v __asm__("a0") = 0;                                                                         \
        register uint32_t none __asm__("a1") = 0;                                                                      \
        __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(was));                                                         \
        __asm__ volatile("csrrw %0, mtvec, %1" : "=r"(vectors) : "r"((uint32_t)steps_over | 1));                       \
        __asm__ volatile(".option push\n.option norvc\ncsrr %0, " #name "\n.option pop" : "+r"(v), "+r"(none));        \
        __asm__ volatile("csrw mtvec, %0" : : "r"(vectors));                                                           \
        uint32_t value = v, missing = none;                                                                            \
        __asm__ volatile("csrs mstatus, %0" : : "r"(was & 8));                                                         \
        say("csr " #name);                                                                                             \
        missing ? say(" none") : hex(value);                                                                           \
        end();                                                                                                         \
    } while (0)

static void handed_over(void) {
    for (int i = 0; i < FIRST; i++)
        say("first "), say(first_names[i]), hex(at_first[i]), end();
    const uint32_t *from = found;
    for (int i = 0; i < UNITS; i++) {
        for (uint32_t k = 0; k < units[i].words; k++)
            if (from[k])
                say(units[i].name), hex(units[i].base + 4 * k), hex(from[k]), end();
        from += units[i].words;
        say(units[i].name), say(" the_rest 0"), end();
    }
    CORE(0x301);
    CORE(0x302);
    CORE(0x303);
    CORE(0x304);
    CORE(0x306);
    CORE(0x320);
    CORE(0x343);
    CORE(0x344);
    CORE(0x3a0);
    CORE(0x3b0);
    CORE(0x7a0);
    CORE(0x7a1);
    CORE(0x7a2);
    CORE(0x7a5);
    CORE(0x7b0);
    CORE(0x7e0);
    CORE(0x7e1);
    CORE(0x800);
    CORE(0x803);
    CORE(0x804);
    CORE(0x805);
    CORE(0xb00);
    CORE(0xc00);
    CORE(0xf11);
    CORE(0xf12);
    CORE(0xf13);
    CORE(0xf14);
}

/* ------------------------------------------------------------------ the system timer */

#define TARGET 2 /* that of hal_delay_us(), which sets it anew each time */
#define ON BIT(24 - TARGET)
#define PERIOD BIT(30)
#define MS 16000u

static uint32_t seen[8];
static int seen_count;

/* The moments at which the target reports, in cycles from `from` on */
static void watch(uint32_t from, int count, uint32_t cycles) {
    while (seen_count < count && now() - from < cycles)
        if (SYSTIMER_INT_RAW & BIT(TARGET)) {
            seen[seen_count++] = now() - from;
            SYSTIMER_INT_CLR = BIT(TARGET);
        }
}
static void timer_quiet(void) {
    SYSTIMER_CONF &= ~ON;
    SYSTIMER_TARGET_CONF(TARGET) = 0;
    SYSTIMER_TARGET_HI(TARGET) = 0xfffff;
    SYSTIMER_TARGET_LO(TARGET) = ~0u;
    SYSTIMER_COMP_LOAD(TARGET) = 1;
    SYSTIMER_INT_CLR = BIT(TARGET);
    seen_count = 0;
}
static void moments(const char *name) {
    say("systimer "), say(name);
    for (int i = 0; i < seen_count; i++)
        number(seen[i]);
    seen_count ? (void)0 : say(" none");
    end();
    timer_quiet();
}

static void system_timer(void) {
    uint32_t before, from;
#define CONF SYSTIMER_TARGET_CONF(TARGET)
#define LOAD SYSTIMER_COMP_LOAD(TARGET) = 1
#define CASE(name, ...)                                                                                                \
    timer_quiet();                                                                                                     \
    before = irq_off();                                                                                                \
    from = now();                                                                                                      \
    __VA_ARGS__;                                                                                                       \
    irq_on(before);                                                                                                    \
    moments(name)
#define WAIT(cycles)                                                                                                   \
    for (uint32_t w = now(); now() - w < (cycles);) {                                                                  \
    }
    CASE("as_the_manual", CONF = MS; LOAD; CONF = MS | PERIOD; SYSTIMER_CONF |= ON; watch(from, 4, 500000));
    CASE("mode_with_length", CONF = MS | PERIOD; LOAD; SYSTIMER_CONF |= ON; watch(from, 4, 500000));
    CASE("mode_before_length", CONF = PERIOD; CONF = MS | PERIOD; LOAD; SYSTIMER_CONF |= ON; watch(from, 4, 500000));
    CASE("on_before_length", CONF = PERIOD; SYSTIMER_CONF |= ON; CONF = MS | PERIOD; LOAD; watch(from, 4, 500000));
    CASE("not_loaded", CONF = MS | PERIOD; SYSTIMER_CONF |= ON; watch(from, 4, 500000));
    CASE("mode_after_on", CONF = MS; LOAD; SYSTIMER_CONF |= ON; WAIT(40000) CONF = MS | PERIOD; watch(from, 4, 500000));
    CASE("on_half_later", CONF = MS | PERIOD; LOAD; WAIT(40000) SYSTIMER_CONF |= ON; watch(from, 4, 500000));
    CASE("on_two_and_a_half_later", CONF = MS | PERIOD; LOAD; WAIT(200000) SYSTIMER_CONF |= ON; watch(from, 4, 700000));
    CASE("mode_half_later", CONF = MS; LOAD; WAIT(40000) CONF = MS | PERIOD; SYSTIMER_CONF |= ON;
         watch(from, 4, 500000));
    CASE("other_length_not_loaded", CONF = MS | PERIOD; LOAD; SYSTIMER_CONF |= ON; watch(from, 2, 500000);
         CONF = MS / 2 | PERIOD; watch(from, 6, 700000));
    CASE("other_length_loaded", CONF = MS | PERIOD; LOAD; SYSTIMER_CONF |= ON; watch(from, 2, 500000);
         CONF = MS / 2 | PERIOD; LOAD; watch(from, 6, 700000));
    CASE("length_of_0", CONF = PERIOD; LOAD; SYSTIMER_CONF |= ON; watch(from, 6, 200000));
    CASE("length_of_1", CONF = 1 | PERIOD; LOAD; SYSTIMER_CONF |= ON; watch(from, 6, 200000));
}

/* ------------------------------------------------------------------ the calibration */

#define CFG REG(0x6001f068)
#define CFG1 REG(0x6001f06c)
#define CFG2 REG(0x6001f080)
#define CYCLING BIT(12)
#define READY BIT(15)
#define START BIT(31)

/* What is in the three registers whenever one of them changes */
static void changes(const char *name, uint32_t cycles, int most) {
    static struct {
        uint32_t at, r[3];
    } log[12];
    uint32_t from = now();
    int count = 0;
    do {
        uint32_t r[3] = {CFG, CFG1, CFG2};
        if (!count || r[0] != log[count - 1].r[0] || r[1] != log[count - 1].r[1] || r[2] != log[count - 1].r[2]) {
            log[count].at = now() - from;
            for (int i = 0; i < 3; i++)
                log[count].r[i] = r[i];
            count++;
        }
    } while (count < most && now() - from < cycles);
    for (int i = 0; i < count; i++) {
        say("calibration "), say(name), number(log[i].at);
        for (int k = 0; k < 3; k++)
            hex(log[i].r[k]);
        end();
    }
}

static void calibration(void) {
    static bool again;
    /* As the ROM left it, or as this left it the last time */
    if (!again)
        changes("as_found", 4000000, 8);
    again = true;
    CFG = 1u << 16 | CYCLING;
    CFG2 = 0x1ffffffu << 7 | 3u << 3;
    changes("cycling", 4000000, 8);
    /* ESP-IDF's rtc_clk_cal_internal(): it ends the cycles with a short limit */
    CFG2 = 1u << 7 | 3u << 3;
    changes("cycling_with_limit_1", 4000000, 8);
    static const struct {
        const char *name;
        uint32_t clock, periods, limit;
    } asked[] = {{"slow_100", 0, 100, 0x1ffffff},         {"slow_100_limit_1000", 0, 100, 1000},
                 {"slow_100_limit_10000", 0, 100, 10000}, {"slow_1000", 0, 1000, 0x1ffffff},
                 {"fast_100", 1, 100, 1000000},           {"crystal_32k_100", 2, 100, 100000},
                 {"none_3_100", 3, 100, 100000}};
    for (unsigned i = 0; i < sizeof asked / sizeof asked[0]; i++) {
        CFG = asked[i].periods << 16 | asked[i].clock << 13;
        CFG2 = asked[i].limit << 7 | 3u << 3;
        CFG |= START;
        changes(asked[i].name, 4000000, 6);
        CFG &= ~START;
        changes("start_taken_away", 80000, 4);
    }
    /* As the ROM leaves it, for the next round */
    CFG = 1u << 16 | CYCLING;
    CFG2 = 0x1ffffffu << 7 | 3u << 3;
}

/* ------------------------------------------------------------------ the converter */

static void converts(uint32_t select, uint32_t number_, uint32_t b, uint32_t a, uint32_t divider, uint32_t channel) {
    SARADC_CLKM_CONF = select << 21 | SARADC_CLK_EN | a << 14 | b << 8 | number_;
    SARADC_CTRL = (SARADC_CTRL & ~SARADC_DIV_MASK) | divider << 7;
    uint32_t least = ~0u, most = 0, low = ~0u, high = 0, sum = 0, missing = 0;
    uint32_t before = irq_off();
    for (int i = 0; i < 20; i++) {
        uint32_t sample = SARADC1_ONETIME | channel << 25 | SARADC_ATTEN_12DB;
        SARADC_ONETIME = sample;
        SARADC_INT_CLR = SARADC1_DONE;
        for (uint32_t from = now(); now() - from < 2000;) {
        }
        uint32_t from = now(), took;
        SARADC_ONETIME = sample | SARADC_ONETIME_START;
        do
            took = now() - from;
        while (!(SARADC_INT_RAW & SARADC1_DONE) && took < 400000);
        uint32_t code = SARADC1_DATA & 0xfff;
        SARADC_ONETIME = 0;
        if (took >= 400000) {
            missing++;
            break;
        }
        least = took < least ? took : least, most = took > most ? took : most;
        low = code < low ? code : low, high = code > high ? code : high, sum += code;
    }
    irq_on(before);
    say("adc");
    number(channel), number(select), number(number_), number(b), number(a), number(divider), say(" :");
    if (missing)
        say(" never");
    else
        number(least), number(most), number(low), number(sum / 20), number(high);
    end();
}

static void converter(void) {
    static const uint8_t with[][5] = {
        /* select, number, b, a, divider */
        {2, 15, 0, 0, 2}, {2, 15, 1, 0, 1}, {2, 15, 1, 0, 2}, {2, 15, 0, 0, 1}, {2, 15, 0, 0, 0},
        {2, 15, 0, 0, 3}, {2, 15, 1, 1, 2}, {2, 15, 1, 2, 1}, {2, 15, 1, 4, 1}, {2, 15, 3, 4, 1},
        {2, 15, 5, 0, 1}, {2, 7, 1, 0, 1},  {2, 4, 1, 0, 1},
    };
    hal_adc_mv((hal_adc){HAL_IO2, 2});
    hal_adc_mv((hal_adc){HAL_IO3, 3});
    uint32_t clock = SARADC_CLKM_CONF, control = SARADC_CTRL;
    IO_MUX_GPIO(2) |= FUN_WPU;
    IO_MUX_GPIO(3) |= FUN_WPD;
    for (uint32_t channel = 2; channel < 4; channel++)
        for (unsigned i = 0; i < sizeof with / sizeof with[0]; i++)
            converts(with[i][0], with[i][1], with[i][2], with[i][3], with[i][4], channel);
    /* Last, for these may never end. */
    for (uint32_t select = 0; select < 4; select++)
        select == 2 ? (void)0 : converts(select, 15, 1, 0, 1, 2);
    IO_MUX_GPIO(2) &= ~FUN_WPU;
    IO_MUX_GPIO(3) &= ~FUN_WPD;
    SARADC_CLKM_CONF = clock;
    SARADC_CTRL = control;
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    for (;;) {
        say("begin\r\n");
        handed_over();
        system_timer();
        calibration();
        converter();
        say("done\r\n");
        hal_sleep_ms(3000);
    }
}
