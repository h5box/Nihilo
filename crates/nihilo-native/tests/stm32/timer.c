/* timer.c - waveforms, triggers, inputs and the break of the timers. RM chapters 29 and 30. */
#include "rig.h"

#include <math.h>
#include <stdio.h>

enum { CEN = 1, UDIS = 2, URS = 4, OPM = 8, DIR = 16, CENTRED = 32, ARPE = 128 };
enum { UIF = 1, CC1IF = 2, CC4IF = 16, TIF = 64, BIF = 128, B2IF = 256, CC1OF = 512 };
enum { OSSI = 1 << 10, OSSR = 1 << 11, BKE = 1 << 12, BKP = 1 << 13, AOE = 1 << 14, MOE = 1 << 15 };
enum { PWM1 = 0x68, PWM2 = 0x78 }; /* with preload */
#define FS_CYCLE (1e15 / 170e6)

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB2ENR, BIT(11) | BIT(13) | BIT(16) | BIT(17));
    set_bits(RCC_APB1ENR, 0x37);
}

/* ------------------------------------------------------------ every clock */

/* The counter with channel 1 as figures 289 to 303 draw it, one clock after the other, in registers
 * that count from the next update on. */
typedef struct stepped {
    int centred, psc, arr, rcr, ccr, mode; /* as written */
    int arr_now, ccr_now, psc_now;
    int tick, cnt, down, turns_left;
    bool uif, cc1;
} stepped;

static void step_update(stepped *s) {
    if (s->turns_left-- > 0)
        return;
    s->turns_left = s->rcr;
    s->arr_now = s->arr, s->ccr_now = s->ccr, s->psc_now = s->psc;
    s->uif = true;
}

static void step(stepped *s) {
    if (s->tick++ < s->psc_now)
        return;
    s->tick = 0;
    bool was_down = s->down;
    if (!s->centred) {
        if (s->cnt == s->arr_now)
            step_update(s), s->cnt = 0;
        else
            s->cnt++;
    } else if (!s->down) {
        if (++s->cnt == s->arr_now)
            step_update(s), s->cnt = s->arr_now, s->down = 1;
    } else if (--s->cnt == 0) {
        step_update(s), s->down = 0;
    }
    bool turning = s->down != was_down || s->cnt == 0 || s->cnt == s->arr_now;
    if (s->cnt == s->ccr_now && (!s->centred || turning || (s->centred & (was_down ? 1 : 2))))
        s->cc1 = true;
}

static bool step_output(const stepped *s) {
    bool one = s->down ? s->cnt <= s->ccr_now : s->cnt < s->ccr_now;
    return one == (s->mode == PWM1);
}

TEST(against_single_steps) {
    uint32_t seed = 7;
    for (int round = 0; round < 300; round++) {
        start();
        pin_function(A, 8, 6);
        stepped s = {.centred = (int)random_below(&seed, 4),
                     .psc = (int)random_below(&seed, 3),
                     .arr = 3 + (int)random_below(&seed, 40),
                     .rcr = (int)random_below(&seed, 4),
                     .mode = random_below(&seed, 2) ? PWM1 : PWM2};
        s.ccr = (int)random_below(&seed, (uint32_t)s.arr + 1);
        set(PSC(TIM1), (uint32_t)s.psc);
        set(ARR(TIM1), (uint32_t)s.arr);
        set(RCR(TIM1), (uint32_t)s.rcr);
        set(CCR(TIM1, 1), (uint32_t)s.ccr);
        set(CCMR(TIM1, 1), (uint32_t)s.mode);
        set(CCER(TIM1), 1);
        set(BDTR(TIM1), MOE);
        set(CR1(TIM1), ARPE | (uint32_t)s.centred << 5);
        set(EGR(TIM1), 1);
        set(SR(TIM1), 0);
        s.arr_now = s.arr, s.ccr_now = s.ccr, s.psc_now = s.psc, s.turns_left = s.rcr;
        /* In the middle between two clocks, so that rounding to picoseconds does no harm */
        run_for(1003);
        set_bits(CR1(TIM1), CEN);
        double began = (double)bench_now(b);
        uint64_t cycle = 0, first = (uint64_t)((began * 1e3) / FS_CYCLE);
        for (int k = 0; k < 60; k++) {
            uint64_t next = cycle + 1 + random_below(&seed, 90);
            for (; cycle < next; cycle++) {
                step(&s);
                run_to((nh_time)(((double)(first + cycle + 1) + 0.5) * FS_CYCLE / 1e3));
                CHECK(bench_level(b, PIN_PA8) == step_output(&s));
            }
            uint32_t cnt = get(CNT(TIM1)), flags = get(SR(TIM1));
            CHECK((int)cnt == s.cnt);
            CHECK(!(get(CR1(TIM1)) & DIR) == !s.down);
            CHECK((flags & UIF) == s.uif && !(flags & CC1IF) == !s.cc1);
            if (bench_faults(b) || (int)cnt != s.cnt || (flags & UIF) != s.uif || !(flags & CC1IF) != !s.cc1) {
                printf("round %d, cycle %d: cms %d psc %d arr %d rcr %d ccr %d: %u, not %d, flags %x\n", round,
                       (int)cycle, s.centred, s.psc, s.arr_now, s.rcr, s.ccr_now, (unsigned)cnt, s.cnt,
                       (unsigned)flags);
                return;
            }
            set(SR(TIM1), 0);
            s.uif = s.cc1 = false;
            if (random_below(&seed, 3) == 0) {
                s.ccr = (int)random_below(&seed, (uint32_t)s.arr + 1);
                set(CCR(TIM1, 1), (uint32_t)s.ccr);
            }
        }
        rig_end();
    }
}

/* -------------------------------------------------------- half bridges */

static const int uppers[] = {PIN_PA8, PIN_PA9, PIN_PA10}, lowers[] = {PIN_PB13, PIN_PB14, PIN_PB15};
static bool both;     /* transistors of a half bridge were on together */
static nh_time least; /* time between them */
static nh_time off_at[3][2];

static void bridges(int pin, bool high) {
    for (int i = 0; i < 3; i++) {
        int low = pin == lowers[i];
        if (!low && pin != uppers[i])
            continue;
        if (!high) {
            off_at[i][low] = bench_now(b);
            continue;
        }
        both |= bench_level(b, low ? uppers[i] : lowers[i]);
        nh_time gap = bench_now(b) - off_at[i][!low];
        least = off_at[i][!low] && gap < least ? gap : least;
    }
}

static void three_bridges(uint32_t arr, uint32_t dead) {
    start();
    for (int i = 0; i < 3; i++) {
        pin_function(A, 8 + i, 6);
        pin_function(B, 13 + i, i == 2 ? 4 : 6);
        off_at[i][0] = off_at[i][1] = 0;
    }
    set(ARR(TIM1), arr);
    set(RCR(TIM1), 1);
    set(CCMR(TIM1, 1), PWM1 | PWM1 << 8);
    set(CCMR(TIM1, 3), PWM1);
    set(CCER(TIM1), 0x555);
    set(CR1(TIM1), ARPE | CENTRED);
    set(EGR(TIM1), 1);
    set(BDTR(TIM1), dead | OSSI | OSSR | MOE);
    both = false;
    least = NH_S;
    watch(bridges);
}

/* 20 kHz at 170 MHz: 4250 counts each way. The high time is 2 * CCR - 1 less the dead time, because at
 * the way up the output goes when CNT reaches CCR, and on the way down it comes when CNT is there again
 * (29.6.8). */
TEST(motor_waveform) {
    three_bridges(4250, 85); /* 500 ns, 29.6.20 */
    static const uint32_t duties[] = {1000, 2125, 4000};
    for (int i = 0; i < 3; i++)
        set(CCR(TIM1, i + 1), duties[i]);
    set_bits(CR1(TIM1), CEN);
    run_for(NH_MS);
    for (int i = 0; i < 3; i++) {
        nh_time high = 0, low = 0, up = 0, rise = 0, period = 0;
        const bench_edge *e;
        int n = bench_edges(b, &e);
        for (int k = 0; k < n; k++) {
            if (e[k].pin == uppers[i]) {
                if (e[k].high)
                    period = e[k].at - rise, rise = e[k].at;
                else
                    high = e[k].at - rise;
            } else if (e[k].pin == lowers[i]) {
                if (e[k].high)
                    up = e[k].at;
                else
                    low = e[k].at - up;
            }
        }
        CHECK_NEAR((double)period, 50e6, 10); /* ps; a clock counts whole femtoseconds */
        CHECK_NEAR((double)high, (2.0 * duties[i] - 85) * FS_CYCLE / 1e3, FS_CYCLE / 1e3 + 10);
        CHECK_NEAR((double)low, (8500 - 2.0 * duties[i] - 85) * FS_CYCLE / 1e3, FS_CYCLE / 1e3 + 10);
    }
    CHECK(!both);
    CHECK_NEAR((double)least, 500e3, 2);
}

/* 29.6.20, DTG: the four ranges */
TEST(dead_times) {
    static const struct {
        uint32_t code, clocks;
    } of[] = {{0x7f, 127}, {0x80, 128}, {0xbf, 254}, {0xc0, 256}, {0xdf, 504}, {0xe0, 512}, {0xff, 1008}};
    for (size_t i = 0; i < sizeof of / sizeof *of; i++) {
        three_bridges(4250, of[i].code);
        for (int k = 1; k < 4; k++)
            set(CCR(TIM1, k), 2000);
        set_bits(CR1(TIM1), CEN);
        run_for(NH_MS);
        CHECK(!both);
        CHECK_NEAR((double)least, of[i].clocks * FS_CYCLE / 1e3, 2);
        rig_end();
    }
}

/* Duties of one period come into force together at an underflow, whenever they are written: with RCR = 1
 * the update takes place once in a period (29.3.5). */
static uint32_t counts_at_update[64];
static int updates;
TEST(updates_at_the_underflow) {
    three_bridges(4250, 10);
    enable(25); /* TIM1_UP_TIM16 */
    set(SR(TIM1), 0);
    set(DIER(TIM1), UIF);
    set_bits(CR1(TIM1), CEN);
    updates = 0;
    nh_time first = 0, last = 0;
    while (updates < 40) {
        run_for(NH_US);
        if (entered() != 25)
            continue;
        counts_at_update[updates++] = get(CNT(TIM1)) | (get(CR1(TIM1)) & DIR) << 16;
        last = bench_now(b);
        first = first ? first : last;
        CHECK(get(SR(TIM1)) & UIF);
        set(SR(TIM1), 0);
        leave();
    }
    CHECK_NEAR((double)(last - first), 39 * 50e6, 1.1e6);
    for (int i = 0; i < updates; i++)
        CHECK(counts_at_update[i] < 250); /* up, and shortly after 0 */
}

/* 29.3.18: everything goes off without the core, and stays so until the program allows it. */
static nh_time went_off;
static void goes(int pin, bool high) {
    if (pin == PIN_PA8 && !high)
        went_off = bench_now(b);
}
static void trip(void *level) {
    bench_wire(b, PIN_PB12, level ? NH_HIGH : NH_LOW);
}

TEST(brake) {
    three_bridges(4250, 85);
    pin_function(B, 12, 6);
    bench_wire(b, PIN_PB12, NH_LOW);
    for (int i = 1; i < 4; i++)
        set(CCR(TIM1, i), 4250);
    set(BDTR(TIM1), 85 | OSSI | OSSR | BKE | BKP | MOE);
    set(DIER(TIM1), BIF);
    enable(24);
    set_bits(CR1(TIM1), CEN);
    run_for(120 * NH_US);
    CHECK(bench_level(b, PIN_PA8));
    watch(goes);
    nh_time when = bench_now(b) + 3 * NH_US;
    at(when, trip, &both);
    run_for(4 * NH_US);
    CHECK(went_off - when < 10 * NH_NS);
    CHECK(entered() == 24);
    for (int i = 0; i < 3; i++)
        CHECK(!bench_level(b, uppers[i]) && !bench_level(b, lowers[i]));
    CHECK(!(get(BDTR(TIM1)) & MOE));
    /* It cannot be switched on, nor can the flag be cleared, while the input is active. */
    set_bits(BDTR(TIM1), MOE);
    CHECK(!(get(BDTR(TIM1)) & MOE));
    set(SR(TIM1), 0);
    CHECK(get(SR(TIM1)) & BIF);
    trip(NULL);
    set(SR(TIM1), 0);
    CHECK(!(get(SR(TIM1)) & BIF));
    leave();
    run_for(200 * NH_US);
    CHECK(!bench_level(b, PIN_PA8));
    set_bits(BDTR(TIM1), MOE);
    run_for(120 * NH_US);
    CHECK(bench_level(b, PIN_PA8));
}

/* Table 282 with OSSI: off, the outputs take their idle levels after the dead time; without, no level. */
TEST(idle_levels) {
    three_bridges(4250, 85);
    set(CR2(TIM1), 1 << 9 | 1 << 11 | 1 << 13); /* the lower transistors on */
    for (int i = 1; i < 4; i++)
        set(CCR(TIM1, i), 4250);
    set_bits(CR1(TIM1), CEN);
    run_for(120 * NH_US);
    clear_bits(BDTR(TIM1), MOE);
    CHECK(!bench_level(b, PIN_PA8) && !bench_level(b, PIN_PB13));
    run_for(400 * NH_NS);
    CHECK(!bench_level(b, PIN_PB13));
    run_for(200 * NH_NS);
    CHECK(bench_level(b, PIN_PB13) && !bench_level(b, PIN_PA8));
    CHECK(!both);
    clear_bits(BDTR(TIM1), OSSI);
    CHECK(bench_drives(b, PIN_PB13) == NH_Z);
}

/* --------------------------------------------------------------- inputs */

/* 30.4.16: a wheel with 4 counts for each period of its signals, forth and back, past zero */
static int wheel;
static void turn_wheel(int by) {
    static const uint8_t phases[] = {0, 1, 3, 2};
    for (int i = 0; i < (by < 0 ? -by : by); i++) {
        wheel += by < 0 ? -1 : 1;
        bench_wire(b, PIN_PB6, phases[wheel & 3] & 1 ? NH_HIGH : NH_LOW);
        bench_wire(b, PIN_PB7, phases[wheel & 3] & 2 ? NH_HIGH : NH_LOW);
        run_for(NH_US);
    }
}

TEST(encoder) {
    start();
    wheel = 0;
    bench_wire(b, PIN_PB6, NH_LOW);
    bench_wire(b, PIN_PB7, NH_LOW);
    pin_function(B, 6, 2);
    pin_function(B, 7, 2);
    set(ARR(TIM4), 0xffff);
    set(CCMR(TIM4, 1), 0x0101);
    set(SMCR(TIM4), 3);
    set(CR1(TIM4), CEN);
    turn_wheel(1000);
    CHECK(get(CNT(TIM4)) == 1000);
    CHECK(!(get(CR1(TIM4)) & DIR));
    turn_wheel(-1500);
    CHECK((int16_t)get(CNT(TIM4)) == -500);
    CHECK(get(CR1(TIM4)) & DIR);
    /* One of the phases twisted turns the direction round. */
    set(CCER(TIM4), 2);
    turn_wheel(100);
    CHECK((int16_t)get(CNT(TIM4)) == -600);
}

/* TIM2 has 32 bits and measures a period that a timer of 16 bits could not. */
TEST(capture) {
    start();
    pin_function(A, 0, 1);
    bench_wire(b, PIN_PA0, NH_LOW);
    set(CCMR(TIM2, 1), 1);
    set(CCER(TIM2), 1);
    set(CR1(TIM2), CEN);
    bench_wire(b, PIN_PA0, NH_HIGH);
    CHECK(get(SR(TIM2)) & CC1IF);
    uint32_t from = get(CCR(TIM2, 1));
    CHECK(!(get(SR(TIM2)) & CC1IF));
    bench_wire(b, PIN_PA0, NH_LOW);
    run_for(100 * NH_MS);
    CHECK(!(get(SR(TIM2)) & CC1IF));
    bench_wire(b, PIN_PA0, NH_HIGH);
    CHECK_NEAR(get(CCR(TIM2, 1)) - from, 17e6, 3); /* a clock counts whole femtoseconds */
}

#define TISEL(tim) ((tim) + 0x5c)
#define OR1(tim) ((tim) + 0x68)
/* Cycles of HCLK between 80 rising edges, from capture to capture of 8 */
static double ten_captures(uint32_t tim) {
    set(CCMR(tim, 1), 1 | 3 << 2);
    set(CCER(tim), 1);
    set(ARR(tim), 0xffff);
    set(CR1(tim), CEN);
    uint32_t last = 0;
    double sum = 0;
    for (int i = -1; i < 10; i++) {
        for (int k = 0; !(get(SR(tim)) & CC1IF) && k < 10000; k++)
            run_for(100 * NH_NS);
        CHECK(get(SR(tim)) & CC1IF);
        uint32_t now = get(CCR(tim, 1));
        sum += i < 0 ? 0 : (uint16_t)(now - last);
        last = now;
    }
    return sum;
}

/* RM 7.2.16: how fast LSI is, measured with TIM16 or TIM17, and what HSE / 32 is. */
TEST(clocks_as_inputs) {
    rig_start_with(24e6);
    rig_fast();
    bench_stimulus(b, STIM_SLOW_CLOCK, 31.3e3);
    set_bits(RCC_APB2ENR, BIT(17) | BIT(18));
    set(TISEL(TIM16), 6);
    set_bits(RCC_CSR, 1);
    run_for(100 * NH_US);
    CHECK_NEAR(ten_captures(TIM16), 80 * 170e6 / 31.3e3, 2);
    clear_bits(RCC_CSR, 1);
    set(SR(TIM16), 0);
    run_for(10 * NH_MS);
    CHECK(!(get(SR(TIM16)) & CC1IF));
    int before = rig_wakes();
    run_for(100 * NH_MS);
    CHECK(rig_wakes() - before < 10);

    set(TISEL(TIM17), 3);
    set_bits(RCC_CR, 1 << 16);
    run_for(3 * NH_MS);
    set(CCMR(TIM17, 1), 1);
    set(CCER(TIM17), 1);
    set(CR1(TIM17), CEN);
    run_for(100 * NH_US);
    CHECK(!(get(SR(TIM17)) & CC1IF)); /* 31.8.19: HSE32EN lets it through */
    set(OR1(TIM17), 1);
    CHECK(get(OR1(TIM17)) == 1);
    CHECK_NEAR(ten_captures(TIM17), 80 * 32 * 170.0 / 24, 2);
    set(TISEL(TIM17), 0);
    before = rig_wakes();
    run_for(20 * NH_MS);
    CHECK(rig_wakes() - before < 10);
}

/* Inputs that a chip does not have, table 305, and those that nothing here knows */
TEST(other_inputs) {
    start();
    set(TISEL(TIM16), 7);
    expect_fault("TI1SEL in TIM16_TISEL chooses an input that is reserved");
    set(TISEL(TIM3), 1 << 24);
    expect_fault("TI4SEL in TIM3_TISEL chooses an input that is reserved");
    set(TISEL(TIM16), 2);
    expect_fault("MCO");
}

/* 30.4.23: the enable of TIM2 starts TIM3; an update of TIM2 clocks it. */
TEST(timers_in_a_chain) {
    start();
    set(CR2(TIM2), 1 << 4);
    set(SMCR(TIM3), 1 << 4 | 6);
    set(CR1(TIM2), CEN);
    CHECK(get(CR1(TIM3)) & CEN);
    run_for(10 * NH_US);
    CHECK(get(CNT(TIM3)) == get(CNT(TIM2)));
    start();
    set(CR2(TIM2), 2 << 4);
    set(ARR(TIM2), 1699);
    set(CR1(TIM2), ARPE);
    set(EGR(TIM2), 1);
    set(SMCR(TIM3), 1 << 4 | 7);
    set(CR1(TIM3), CEN);
    set_bits(CR1(TIM2), CEN);
    run_for(995 * NH_US);
    CHECK(get(CNT(TIM3)) == 99);
}

/* A timer that nobody watches costs nothing, one with an output two alarms in a period. */
TEST(cost) {
    three_bridges(4250, 85);
    int before = rig_wakes();
    clear_bits(BDTR(TIM1), MOE);
    set_bits(CR1(TIM1), CEN);
    run_for(100 * NH_MS);
    CHECK(rig_wakes() - before < 10);
    CHECK(get(CNT(TIM1)) < 4251);
}

TEST(not_modelled) {
    start();
    set(CR1(TIM1), 1 << 12);
    expect_fault("dithering");
    set(TIM1 + 0x58, 1);
    expect_fault("index");
    set(SMCR(TIM6), 0); /* as ST's library does */
    CHECK(get(SMCR(TIM6)) == 0);
    no_fault();
    set(SMCR(TIM6), 7);
    expect_fault("TIM6 has no such register");
    get(TIM6 + 0x34);
    expect_fault("TIM6 has no such register");
    /* As ST's library does when it sets CR2 */
    CHECK(get(TIM6 + 0x08) == 0);
    no_fault();
    set(TIM6 + 0x08, 0);
    expect_fault("TIM6 has no such register");
    set(CR1(TIM1), CEN);
    set(CR1(TIM1), CEN | CENTRED);
    expect_fault("switched to centre-aligned mode");
}

/* ------------------------------------------------------- pulses as a whole */

enum { SAMPLES = 400 };
typedef struct setting {
    uint32_t cms, arr, psc, rcr, ccr, mode, enable, dead;
} setting;

static bool shown(int pin, nh_time later) {
    bench_train t = bench_pulses(b, pin);
    if (!t.hertz)
        return bench_level(b, pin);
    double period = 1e12 / t.hertz, high = period * t.duty;
    double at = fmod((double)(bench_now(b) - later - t.at), period);
    return t.around ? at < high / 2 || at >= period - high / 2 : at >= (period - high) / 2 && at < (period + high) / 2;
}

/* The levels at PA8 and PB13 at random moments, while the program writes new widths */
static void samples(const setting *s, uint32_t seed, bool heard, uint8_t *levels) {
    start();
    const int pins[] = {PIN_PA8, PIN_PB13};
    for (int i = 0; i < 2; i++)
        bench_hears_pulses(b, pins[i], heard);
    pin_function(A, 8, 6);
    pin_function(B, 13, 6);
    set(PSC(TIM1), s->psc);
    set(ARR(TIM1), s->arr);
    set(RCR(TIM1), s->rcr);
    set(CCR(TIM1, 1), s->ccr);
    set(CCMR(TIM1, 1), s->mode);
    set(CCER(TIM1), s->enable);
    set(BDTR(TIM1), MOE | OSSI | OSSR | s->dead);
    set(CR1(TIM1), ARPE | s->cms << 5);
    set(EGR(TIM1), 1);
    run_for(1003);
    set_bits(CR1(TIM1), CEN);
    nh_time period = (nh_time)(2 * s->arr * (s->psc + 1) * FS_CYCLE / 1e3), dead = (nh_time)(s->dead * FS_CYCLE / 1e3);
    run_for(2 * period);
    for (int k = 0; k < SAMPLES; k++) {
        uint32_t cycles = 1 + random_below(&seed, 2 * s->arr);
        run_for((nh_time)(cycles * FS_CYCLE / 1e3));
        for (int i = 0; i < 2; i++)
            levels[2 * k + i] = shown(pins[i], heard && (s->enable & 5) == 5 ? dead / 2 : 0);
        if (!s->dead && random_below(&seed, 6) == 0)
            set(CCR(TIM1, 1), random_below(&seed, s->arr + 2));
        if (!s->dead && random_below(&seed, 40) == 0)
            set(BDTR(TIM1), get(BDTR(TIM1)) ^ MOE);
        if (!s->dead && random_below(&seed, 40) == 0)
            set(CNT(TIM1), random_below(&seed, s->arr));
    }
    if (heard) /* there was something to compare */
        CHECK(bench_pulses(b, PIN_PA8).times > 0 || bench_pulses(b, PIN_PB13).times > 0);
    rig_end();
}

/* Trains have the levels that the edges have, but for half a dead time. */
TEST(trains_are_what_edges_are) {
    uint32_t seed = 11;
    uint8_t edges[2 * SAMPLES], trains[2 * SAMPLES];
    static const uint8_t enables[] = {1, 4, 5, 5, 5, 7, 13, 15};
    for (int round = 0; round < 60; round++) {
        setting s = {.cms = 1 + random_below(&seed, 3),
                     .arr = 60 + random_below(&seed, 300),
                     .psc = random_below(&seed, 2),
                     .rcr = random_below(&seed, 3),
                     .mode = random_below(&seed, 2) ? PWM1 : PWM2,
                     .enable = enables[random_below(&seed, 8)],
                     .dead = random_below(&seed, 2) ? 0 : 2 * random_below(&seed, 15)};
        s.ccr = random_below(&seed, s.arr + 2);
        samples(&s, seed, false, edges);
        samples(&s, seed, true, trains);
        int wrong = 0;
        for (int i = 0; i < 2 * SAMPLES; i++)
            wrong += edges[i] != trains[i];
        /* A sample may fall on an edge, which stands on a cycle. */
        if (wrong > 2 * SAMPLES / 50) {
            printf("round %d: cms %u arr %u psc %u rcr %u ccr %u mode %x ccer %x dead %u: %d wrong\n", round,
                   (unsigned)s.cms, (unsigned)s.arr, (unsigned)s.psc, (unsigned)s.rcr, (unsigned)s.ccr,
                   (unsigned)s.mode, (unsigned)s.enable, (unsigned)s.dead, wrong);
            CHECK(false);
            return;
        }
    }
}

/* As long as nothing changes nobody is told, nor is the chip woken. */
TEST(trains_cost_nothing) {
    setting s = {.cms = 1, .arr = 4250, .rcr = 1, .ccr = 1000, .mode = PWM1, .enable = 5};
    uint8_t levels[2 * SAMPLES];
    samples(&s, 1, true, levels);
    start();
    bench_hears_pulses(b, PIN_PA8, true);
    pin_function(A, 8, 6);
    set(ARR(TIM1), 4250);
    set(RCR(TIM1), 1);
    set(CCR(TIM1, 1), 1000);
    set(CCMR(TIM1, 1), PWM1);
    set(CCER(TIM1), 1);
    set(BDTR(TIM1), MOE);
    set(CR1(TIM1), ARPE | CENTRED);
    set(EGR(TIM1), 1);
    set_bits(CR1(TIM1), CEN);
    run_for(200 * NH_US);
    int told = bench_pulses(b, PIN_PA8).times, woken = rig_wakes();
    CHECK(told == 1);
    CHECK_NEAR(bench_pulses(b, PIN_PA8).hertz, 20e3, 0.01); /* a cycle is a whole number of femtoseconds */
    CHECK_NEAR(bench_pulses(b, PIN_PA8).duty, 1000. / 4250, 1e-12);
    run_for(10 * NH_MS);
    CHECK(bench_pulses(b, PIN_PA8).times == told && rig_wakes() - woken <= 1);
    set(CCR(TIM1, 1), 2000);
    run_for(60 * NH_US);
    CHECK(bench_pulses(b, PIN_PA8).times == told + 1);
    CHECK_NEAR(bench_pulses(b, PIN_PA8).duty, 2000. / 4250, 1e-12);
    /* An open drain is no output for pulses. */
    set_bits(OTYPER(A), BIT(8));
    run_for(60 * NH_US);
    CHECK(bench_pulses(b, PIN_PA8).hertz == 0);
}

int main(void) {
    RUN(against_single_steps);
    RUN(motor_waveform);
    RUN(dead_times);
    RUN(updates_at_the_underflow);
    RUN(brake);
    RUN(idle_levels);
    RUN(encoder);
    RUN(capture);
    RUN(clocks_as_inputs);
    RUN(other_inputs);
    RUN(timers_in_a_chain);
    RUN(cost);
    RUN(trains_are_what_edges_are);
    RUN(trains_cost_nothing);
    RUN(not_modelled);
    return verdict();
}
