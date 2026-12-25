/* Measures the STM32G431 that it runs on. Sent a letter, it answers with lines `name value`, then `done`.
 * RM is RM0440 Rev 8, DS the datasheet DS12589 Rev 6. */
#include "board.h"
#include "hal.h"
#include "hal_store.h"
#include "stm32.h"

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
    hal_uart_puts(BOARD_HOST, text + at);
}

static void say2(const char *group, const char *name, uint32_t value) {
    hal_uart_puts(BOARD_HOST, group);
    hal_uart_puts(BOARD_HOST, name);
    hal_uart_puts(BOARD_HOST, " ");
    number((int32_t)value);
    hal_uart_puts(BOARD_HOST, "\r\n");
}

static void say(const char *name, uint32_t value) {
    say2("", name, value);
}

/* The smallest, the median and the largest; sorts them. */
static void spread(const char *name, uint16_t *values, int n) {
    for (int i = 1; i < n; i++) {
        uint16_t v = values[i];
        int k = i;
        for (; k && values[k - 1] > v; k--)
            values[k] = values[k - 1];
        values[k] = v;
    }
    say2(name, "_least", values[0]);
    say2(name, "_median", values[n / 2]);
    say2(name, "_most", values[n - 1]);
}

__attribute__((always_inline)) static inline uint32_t now(void) {
    return *(volatile uint32_t *)DWT_CYCCNT;
}

/* ---------------------------------------------------------- instructions */

typedef uint32_t block(void *p, uint32_t x, uint32_t y);

/* Cycles from in front of the first to behind the last of `count` times `body`, which begins at a line of the
 * cache. r0 to r2 hold the arguments, r3, r6, r12 and s0 to s7 are free. */
#define BLOCK(name, where, count, body)                                                                                \
    __attribute__((naked, noinline, used, section(where))) static uint32_t name(                                       \
        __attribute__((unused)) void *p, __attribute__((unused)) uint32_t x, __attribute__((unused)) uint32_t y) {     \
        __asm__(".syntax unified\n push {r4-r7, lr}\n movw r4, #0x1004\n movt r4, #0xe000\n b.w 1f\n .balign 32\n"     \
                " nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n nop.w\n"                                             \
                "1: ldr.w r5, [r4]\n .rept " #count "\n" body "\n .endr\n ldr.w r7, [r4]\n subs r0, r7, r5\n"          \
                " pop {r4-r7, pc}\n 9: bx lr");                                                                        \
    }

#define BLOCKS(X)                                                                                                      \
    X(nothing, "")                                                                                                     \
    X(nop, "nop")                                                                                                      \
    X(add16, "adds r3, r1, r2")                                                                                        \
    X(add32, "add.w r3, r1, r2")                                                                                       \
    X(chain, "add.w r3, r3, r2")                                                                                       \
    X(mul, "mul r3, r1, r2")                                                                                           \
    X(mla, "mla r3, r1, r2, r3")                                                                                       \
    X(umull, "umull r3, r12, r1, r2")                                                                                  \
    X(udiv, "udiv r3, r1, r2")                                                                                         \
    X(sdiv, "sdiv r3, r1, r2")                                                                                         \
    X(ldr, "ldr.w r3, [r0]")                                                                                           \
    X(ldr_use, "ldr.w r3, [r0]\n add.w r3, r3, r1")                                                                    \
    X(ldr_nop_use, "ldr.w r3, [r0]\n add.w r12, r1, r2\n add.w r3, r3, r1")                                            \
    X(ldrb, "ldrb.w r3, [r0, #1]")                                                                                     \
    X(str, "str.w r1, [r0]")                                                                                           \
    X(str_ldr, "str.w r1, [r0]\n ldr.w r3, [r0]")                                                                      \
    X(ldm4, "ldm.w r0, {r3, r6, r7, r12}")                                                                             \
    X(push_pop, "push {r1, r2}\n pop {r1, r2}")                                                                        \
    X(not_taken, "cmp r1, r1\n bne.w 1f\n 1:")                                                                         \
    X(taken, "b.w 1f\n 1:")                                                                                            \
    X(taken_over, "b.w 1f\n nop.w\n 1:")                                                                               \
    X(it, "cmp r1, r1\n it ne\n addne r3, r1, r2")                                                                     \
    X(call_return, "bl 9f")                                                                                            \
    X(vadd, "vadd.f32 s0, s1, s2")                                                                                     \
    X(vadd_chain, "vadd.f32 s0, s0, s2")                                                                               \
    X(vmul, "vmul.f32 s0, s1, s2")                                                                                     \
    X(vmul_chain, "vmul.f32 s0, s0, s2")                                                                               \
    X(vfma, "vfma.f32 s0, s1, s2")                                                                                     \
    X(vdiv, "vdiv.f32 s0, s1, s2")                                                                                     \
    X(vdiv_use, "vdiv.f32 s0, s1, s2\n vadd.f32 s3, s0, s1")                                                           \
    X(vsqrt, "vsqrt.f32 s0, s1")                                                                                       \
    X(vcvt, "vcvt.s32.f32 s0, s1")                                                                                     \
    X(vldr, "vldr.32 s0, [r0]")                                                                                        \
    X(vcmp, "vcmp.f32 s1, s2\n vmrs APSR_nzcv, fpscr")

#define TWICE(name, body) BLOCK(ram_##name, ".ramcode", 32, body) BLOCK(rom_##name, ".text.truth", 32, body)
BLOCKS(TWICE)

static uint32_t cell[4];
static const uint32_t constant[4] = {1, 2, 3, 4};

static void instructions(void) {
    static const struct {
        const char *name;
        block *ram, *rom;
    } blocks[] = {
#define ROW(name, body) {#name, ram_##name, rom_##name},
        BLOCKS(ROW)};
    for (size_t i = 0; i < COUNT(blocks); i++) {
        uint32_t old = irqs_off();
        blocks[i].ram(cell, 77, 7);
        uint32_t ram = blocks[i].ram(cell, 77, 7);
        blocks[i].rom(cell, 77, 7);
        uint32_t rom = blocks[i].rom(cell, 77, 7);
        irqs_back(old);
        say2("ram_", blocks[i].name, ram);
        say2("cached_", blocks[i].name, rom);
    }
    static const struct {
        const char *name;
        uint32_t x, y;
    } divisions[] = {
        {"equal", 7, 7},   {"small_by_large", 7, 1000000}, {"large_by_3", 0xfffffff1, 3}, {"large_by_1", 0xffffffff, 1},
        {"by_zero", 9, 0}, {"by_65536", 0xffffffff, 65536}};
    for (size_t i = 0; i < COUNT(divisions); i++) {
        uint32_t old = irqs_off();
        rom_udiv(cell, divisions[i].x, divisions[i].y);
        uint32_t u = rom_udiv(cell, divisions[i].x, divisions[i].y);
        rom_sdiv(cell, divisions[i].x, divisions[i].y);
        uint32_t s = rom_sdiv(cell, divisions[i].x, divisions[i].y);
        irqs_back(old);
        say2("udiv_", divisions[i].name, u);
        say2("sdiv_", divisions[i].name, s);
    }
    /* Registers of units on each bus, and a constant in flash */
    static const struct {
        const char *name;
        uint32_t address;
    } places[] = {{"gpio", 0x48000010}, {"adc", 0x50000000}, {"rcc", RCC_CR},
                  {"tim6", 0x40001024}, {"dwt", DWT_CYCCNT}, {"flash", 0}};
    timer_on(HAL_TIM7);
    adc_on();
    io_set(RCC_APB1ENR1, BIT(4)); /* TIM6 */
    io_get(RCC_APB1ENR1);
    for (size_t i = 0; i < COUNT(places); i++) {
        void *at = places[i].address ? (void *)places[i].address : (void *)(uintptr_t)constant;
        uint32_t old = irqs_off();
        rom_ldr(at, 0, 0);
        uint32_t took = rom_ldr(at, 0, 0);
        irqs_back(old);
        say2("ldr_", places[i].name, took);
    }
}

/* ----------------------------------------------------------------- flash */

BLOCK(line_code, ".text.truth", 1024, "nop")
__attribute__((naked, noinline, used, section(".text.truth"))) static uint32_t jumps(void) {
    /* Into 32 pieces of 32 bytes, from the start of one to the start of the next */
    __asm__(".syntax unified\n push {r4-r7, lr}\n movw r4, #0x1004\n movt r4, #0xe000\n b.w 1f\n .balign 32\n"
            "1: ldr.w r5, [r4]\n b.w 1f\n .balign 32\n .rept 31\n 1: b.w 1f\n .balign 32\n .endr\n"
            "1: ldr.w r7, [r4]\n subs r0, r7, r5\n pop {r4-r7, pc}");
}
#define FOUR(n) (n) * 0x9e3779b9u, (n) * 0x7f4a7c15u, (n) * 0xf39cc060u, (n) * 0x106aa070u
#define SIXTEEN(n) FOUR(n), FOUR(n + 1), FOUR(n + 2), FOUR(n + 3)
#define MANY(n) SIXTEEN(n), SIXTEEN(n + 4), SIXTEEN(n + 8), SIXTEEN(n + 12)
__attribute__((aligned(32))) static const uint32_t table[256] = {MANY(1), MANY(17), MANY(33), MANY(49)};

/* 32 words of the table, `step` words apart. */
IN_RAM static uint32_t reads(uint32_t step) {
    const volatile uint32_t *from = table;
    uint32_t began = now();
    for (uint32_t i = 0; i < 32; i++)
        (void)from[i * step % 256];
    return now() - began;
}

#define PRFTEN BIT(8)
#define ICEN BIT(9)
#define DCEN BIT(10)
#define ICRST BIT(11)
#define DCRST BIT(12)
#define ALL (PRFTEN | ICEN | DCEN)

/* Empties both caches, which may only be done while they are off (RM 5.7.1), and lets them on as asked. */
IN_RAM static void caches(uint32_t on) {
    uint32_t acr = *(volatile uint32_t *)FLASH_ACR & ~ALL;
    *(volatile uint32_t *)FLASH_ACR = acr;
    *(volatile uint32_t *)FLASH_ACR = acr | ICRST | DCRST;
    *(volatile uint32_t *)FLASH_ACR = acr;
    *(volatile uint32_t *)FLASH_ACR = acr | on;
    (void)*(volatile uint32_t *)FLASH_ACR;
}

static void flash(void) {
    static const struct {
        const char *name;
        uint32_t on;
    } ways[] = {{"bare_", 0}, {"prefetch_", PRFTEN}, {"cache_", ICEN | DCEN}, {"all_", ALL}};
    for (size_t i = 0; i < COUNT(ways); i++) {
        uint32_t got[8];
        uint32_t old = irqs_off();
        caches(ways[i].on);
        got[0] = line_code(0, 0, 0);
        got[1] = line_code(0, 0, 0);
        caches(ways[i].on);
        got[2] = jumps();
        got[3] = jumps();
        caches(ways[i].on);
        got[4] = reads(1);
        got[5] = reads(1);
        caches(ways[i].on);
        got[6] = reads(6);
        got[7] = reads(6);
        caches(ALL);
        irqs_back(old);
        static const char *const names[] = {"code_2k_first", "code_2k_again", "jumps_first",     "jumps_again",
                                            "reads_first",   "reads_again",   "far_reads_first", "far_reads_again"};
        for (int k = 0; k < 8; k++)
            say2(ways[i].name, names[k], got[k]);
    }
    /* What hal_store.h does: erases a page and writes. In milliseconds, by the clock that goes on meanwhile. */
    uint32_t block[4] = {1, 2, 3, 4}, began = hal_millis();
    int done = hal_store_write(block, sizeof block);
    say("store_result", (uint32_t)done);
    say("store_ms", hal_millis() - began);
}

/* --------------------------------------------------------- a control step */

/* A step of current control as motors need it: two currents and an angle go in, three duties come out. */
typedef struct {
    float id, iq, duty[3];
} control;
typedef void a_step(control *c, float a, float b, float turn, float want);

static float sines[65]; /* of a quarter turn */

/* From the start of a line, so that a change elsewhere in this file does not change what it takes */
#define LINE __attribute__((noinline, aligned(32)))

/* Of a turn, 0 to 1 */
__attribute__((always_inline)) static inline float sine(float turn) {
    turn -= (float)(int32_t)turn;
    float sign = 1;
    if (turn >= 0.5f) {
        turn -= 0.5f;
        sign = -1;
    }
    if (turn > 0.25f)
        turn = 0.5f - turn;
    float at = turn * 256;
    int32_t i = (int32_t)at;
    i = i > 63 ? 63 : i;
    return sign * (sines[i] + (at - (float)i) * (sines[i + 1] - sines[i]));
}

__attribute__((always_inline)) static inline float limited(float x, float most) {
    return x > most ? most : x < -most ? -most : x;
}

__attribute__((always_inline)) static inline void step(control *c, float a, float b, float turn, float want) {
    float s = sine(turn), co = sine(turn + 0.25f);
    float alpha = a, beta = 0.57735027f * (a + 2 * b);
    float d = alpha * co + beta * s, q = beta * co - alpha * s;
    float ed = -d, eq = want - q;
    c->id = limited(c->id + 0.01f * ed, 1);
    c->iq = limited(c->iq + 0.01f * eq, 1);
    float ud = c->id + 0.1f * ed, uq = c->iq + 0.1f * eq, size = ud * ud + uq * uq;
    if (size > 1) {
        float k = 1 / __builtin_sqrtf(size);
        ud *= k;
        uq *= k;
    }
    float ua = ud * co - uq * s, ub = 0.8660254f * (ud * s + uq * co);
    float u[3] = {ua, -0.5f * ua + ub, -0.5f * ua - ub}, low = u[0], high = u[0];
    for (int i = 1; i < 3; i++) {
        low = u[i] < low ? u[i] : low;
        high = u[i] > high ? u[i] : high;
    }
    for (int i = 0; i < 3; i++)
        c->duty[i] = 0.5f + 0.5f * (u[i] - 0.5f * (low + high));
}

LINE static void step_in_flash(control *c, float a, float b, float turn, float want) {
    step(c, a, b, turn, want);
}
IN_RAM static void step_in_ram(control *c, float a, float b, float turn, float want) {
    step(c, a, b, turn, want);
}

enum { TIMES = 256 };
static uint16_t took[TIMES];

static void steps(const char *name, a_step *how, bool emptied) {
    control c = {0};
    for (int i = -1; i < TIMES; i++) { /* the first fills the cache and does not count */
        float turn = (float)(i & 127) * (1 / 128.f), a = sine(turn + 0.27f), b = sine(turn + 0.6f);
        uint32_t old = irqs_off();
        if (emptied)
            caches(ALL);
        uint32_t began = now();
        how(&c, a, b, turn, 0.5f);
        uint32_t lasted = now() - began;
        irqs_back(old);
        if (i >= 0)
            took[i] = (uint16_t)lasted;
    }
    spread(name, took, TIMES);
    /* That all of them have computed the same */
    say2(name, "_duty", (uint32_t)(c.duty[0] * 10000));
}

static void motor(void) {
    /* sin(x) by its series, exact enough for a quarter turn */
    for (int i = 0; i <= 64; i++) {
        float x = (float)i * (1.5707964f / 64), xx = x * x;
        sines[i] = x * (1 - xx / 6 * (1 - xx / 20 * (1 - xx / 42 * (1 - xx / 72))));
    }
    steps("step_flash", step_in_flash, false);
    steps("step_flash_emptied", step_in_flash, true);
    steps("step_ram", step_in_ram, false);
    steps("step_ram_emptied", step_in_ram, true);
}

/* ------------------------------------------------------------ interrupts */

#define TIM6 0x40001000u
enum { IRQ_TIM6 = 54 };
static volatile uint32_t entered, seen;

void TIM6_DAC_IRQHandler(void);
LINE void TIM6_DAC_IRQHandler(void) {
    uint32_t at = *(volatile uint32_t *)TIM_CNT(TIM6);
    entered = now();
    *(volatile uint32_t *)TIM_SR(TIM6) = 0;
    if (seen < TIMES)
        took[seen] = (uint16_t)at;
    seen++;
    io_barrier();
}

/* Different work each time: divisions, words of the flash, many registers at once, floating point */
LINE static uint32_t work(uint32_t x) {
    static volatile float f = 1.5f;
    uint32_t sum = x;
    for (uint32_t i = 1; i < 9; i++)
        sum += table[(sum + i * 37) % 256] / (i * i);
    f = 3 / (f + 1);
    return sum;
}

enum { WAITING, WORKING, ASLEEP };

LINE static void beats(const char *name, int how) {
    uint32_t x = 1;
    seen = 0;
    io_put(TIM_CNT(TIM6), 0);
    io_put(TIM_CR1(TIM6), 1);
    while (seen < TIMES) {
        if (how == WORKING)
            x = work(x);
        if (how == ASLEEP)
            __asm__ volatile("wfi");
    }
    io_put(TIM_CR1(TIM6), 0);
    io_put(TIM_SR(TIM6), 0);
    spread(name, took, TIMES);
}

LINE static void interrupts(void) {
    io_set(RCC_APB1ENR1, BIT(4));
    io_get(RCC_APB1ENR1);
    /* The counter runs at 170 MHz and starts again at 0 with each event: what it shows is how long ago that was. */
    io_put(TIM_PSC(TIM6), 0);
    io_put(TIM_ARR(TIM6), 4999);
    io_put(TIM_EGR(TIM6), TIM_UG);
    io_put(TIM_SR(TIM6), 0);
    io_put(TIM_DIER(TIM6), TIM_UIF);
    irq_enable(IRQ_TIM6, FIRST_MOTOR);
    beats("into_waiting", WAITING);
    beats("into_working", WORKING);
    beats("into_asleep", ASLEEP);
    io_put(TIM_DIER(TIM6), 0);

    /* Asked for by the program itself: the way in, and in and out again */
    uint32_t in = 0, round = 0;
    for (int i = 0; i < 4; i++) {
        uint32_t old = irqs_off();
        *(volatile uint32_t *)0xe000e204 = BIT(IRQ_TIM6 - 32); /* NVIC_ISPR1 */
        io_barrier();
        irqs_back(old);
        uint32_t began = now();
        *(volatile uint32_t *)0xe000e204 = BIT(IRQ_TIM6 - 32);
        __asm__ volatile("dsb\n isb");
        round = now() - began;
        in = entered - began;
    }
    say("pended_in", in);
    say("pended_round", round);
}

/* ------------------------------------------------------------- converter */

static void converter(void) {
    enum { VREFINT = 18, READINGS = 4096 };
    say("supply_mv", hal_supply_mv()); /* switches the converter on, and the reference */
    static uint16_t seen_at[64];       /* how often each value came, from `base` on */
    for (size_t i = 0; i < COUNT(seen_at); i++)
        seen_at[i] = 0;
    io_put(ADC_SQR1(ADC1), VREFINT << 6);
    int32_t base = 0;
    uint32_t outside = 0;
    int32_t sum = 0;
    uint32_t squares = 0, took_all = 0;
    for (int i = -1; i < READINGS; i++) {
        uint32_t old = irqs_off(), began = now();
        *(volatile uint32_t *)ADC_CR(ADC1) = BIT(28) | ADSTART;
        while (!(*(volatile uint32_t *)ADC_ISR(ADC1) & EOC)) {
        }
        uint32_t end = now();
        int32_t value = (int32_t) * (volatile uint32_t *)ADC_DR(ADC1);
        irqs_back(old);
        if (i < 0) {
            base = value - 32;
            continue;
        }
        took_all += end - began;
        int32_t d = value - base;
        sum += d;
        squares += (uint32_t)(d * d);
        if (d < 0 || d > 63)
            outside++;
        else
            seen_at[d]++;
    }
    int32_t least = -1, most = -1;
    for (int d = 0; d < 64; d++)
        if (seen_at[d]) {
            least = least < 0 ? d : least;
            most = d;
        }
    say("reference_mean_milli", (uint32_t)(base * 1000 + sum * 125 / (READINGS / 8)));
    /* The mean square less the square of the mean, in thousandths of a step squared */
    int64_t spread_of = (int64_t)squares * READINGS - (int64_t)sum * sum;
    say("reference_variance_milli", (uint32_t)(spread_of * 1000 / (READINGS * READINGS)));
    say("reference_least", (uint32_t)(base + least));
    say("reference_most", (uint32_t)(base + most));
    say("reference_outside", outside);
    say("conversion_247_cycles", took_all / READINGS);
}

/* ---------------------------------------------------------------- clocks */

static void clocks(void) {
    /* The slow oscillator at the input of TIM16, RM table 305 */
    uint32_t tim = timer_fresh(HAL_TIM16);
    io_set(RCC_CSR, 1);
    turns(RCC_CSR, 2, 2, 1000);
    io_put(tim + 0x5c, 6);                 /* TISEL: LSI */
    io_put(TIM_CCMR(tim, 1), 1 | 3u << 2); /* every eighth edge */
    io_put(TIM_PSC(tim), 3);               /* or the counter would be round before */
    io_put(TIM_EGR(tim), TIM_UG);
    io_put(TIM_CCER(tim), 1);
    io_put(TIM_CR1(tim), 1);
    uint32_t last = 0, sum = 0;
    for (int i = -2; i < 64; i++) {
        if (!turns(TIM_SR(tim), 2, 2, 1000))
            break;
        uint32_t at = io_get(TIM_CCR(tim, 1)); /* clears the flag */
        if (i >= 0) {
            took[i] = (uint16_t)(at - last);
            sum += took[i];
        }
        last = at;
    }
    io_put(TIM_CR1(tim), 0);
    say("lsi_by_170_mhz", sum ? (uint32_t)(170000000ull / 4 * 8 * 64 / sum) : 0);
    spread("lsi_eight_periods_by_4", took, 64);

    static uint32_t us[] = {0, 1, 2, 10, 100};
    static const char *const names[] = {"delay_0_us", "delay_1_us", "delay_2_us", "delay_10_us", "delay_100_us"};
    for (size_t i = 0; i < COUNT(us); i++) {
        uint32_t old = irqs_off();
        hal_delay_us(us[i]);
        uint32_t began = now();
        hal_delay_us(us[i]);
        uint32_t lasted = now() - began;
        irqs_back(old);
        say(names[i], lasted);
    }
    uint32_t old = irqs_off();
    hal_micros();
    uint32_t began = now();
    hal_micros();
    uint32_t lasted = now() - began;
    irqs_back(old);
    say("micros_cycles", lasted);
}

/* -------------------------------------------------------------- settings */

static void settings(void) {
    say("cpuid", io_get(0xe000ed00));
    say("device_id", io_get(0xe0042000) & 0xfff);
    say("revision_id", io_get(0xe0042000) >> 16);
    say("flash_kib", io_get16(0x1fff75e0));
    say("flash_optr", io_get(FLASH_ + 0x20));
    say("flash_acr", io_get(FLASH_ACR));
    say("rcc_cr", io_get(RCC_CR));
    say("rcc_cfgr", io_get(RCC_CFGR));
    say("vrefint_cal", io_get16(0x1fff75aa));
    say("ts_cal1", io_get16(0x1fff75a8));
    say("ts_cal2", io_get16(0x1fff75ca));
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    io_set(DEMCR, BIT(24));
    io_set(DWT_CTRL, 1);
    hal_uart_puts(BOARD_HOST, "stm32g4\r\n");
    for (;;) {
        int letter = hal_uart_get(BOARD_HOST);
        switch (letter) {
        case '?':
            settings();
            break;
        case 'i':
            instructions();
            break;
        case 'f':
            flash();
            break;
        case 'm':
            motor();
            break;
        case 'n':
            interrupts();
            break;
        case 'a':
            converter();
            break;
        case 'c':
            clocks();
            break;
        default:
            hal_idle();
            continue;
        }
        hal_uart_puts(BOARD_HOST, "done\r\n");
    }
}
