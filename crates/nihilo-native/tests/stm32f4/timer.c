/* timer.c - waveforms, triggers, inputs and the break of the timers. RM chapters 17 to 20. */
#include "rig.h"

#include <stdio.h>

enum { CEN = 1, UDIS = 2, URS = 4, OPM = 8, DIR = 16, CENTRED = 32, ARPE = 128 };
enum { UIF = 1, CC1IF = 2, CC4IF = 16, TIF = 64, BIF = 128, CC1OF = 512 };
enum { OSSI = 1 << 10, OSSR = 1 << 11, BKE = 1 << 12, BKP = 1 << 13, AOE = 1 << 14, MOE = 1 << 15 };
enum { PWM1 = 0x68, PWM2 = 0x78 }; /* with preload */
#define FS_CYCLE (1e15 / 168e6)

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB2ENR, BIT(0) | BIT(1) | BIT(16) | BIT(17) | BIT(18));
    set_bits(RCC_APB1ENR, 0x1ff);
}

/* ------------------------------------------------------------ every clock */

/* The counter with channel 1 as figures 87 to 105 of the manual draw it, one clock after the other, in registers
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
        pin_function(A, 8, 1);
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
        pin_function(A, 8 + i, 1);
        pin_function(B, 13 + i, 1);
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

/* 20 kHz at 168 MHz: 4200 counts each way. The high time is 2 * CCR - 1 less the dead time, because at
 * the way up the output goes when CNT reaches CCR, and on the way down it comes when CNT is there again
 * (17.4.7). */
TEST(motor_waveform) {
    three_bridges(4200, 84); /* 500 ns, 17.4.18 */
    static const uint32_t duties[] = {1000, 2100, 4000};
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
        CHECK_NEAR((double)high, (2.0 * duties[i] - 84) * FS_CYCLE / 1e3, FS_CYCLE / 1e3 + 10);
        CHECK_NEAR((double)low, (8400 - 2.0 * duties[i] - 84) * FS_CYCLE / 1e3, FS_CYCLE / 1e3 + 10);
    }
    CHECK(!both);
    CHECK_NEAR((double)least, 500e3, 2);
}

/* 17.4.18, DTG: the four ranges */
TEST(dead_times) {
    static const struct {
        uint32_t code, clocks;
    } of[] = {{0x7f, 127}, {0x80, 128}, {0xbf, 254}, {0xc0, 256}, {0xdf, 504}, {0xe0, 512}, {0xff, 1008}};
    for (size_t i = 0; i < sizeof of / sizeof *of; i++) {
        three_bridges(4200, of[i].code);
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
 * the update takes place once in a period (17.3.3). */
static uint32_t counts_at_update[64];
static int updates;
TEST(updates_at_the_underflow) {
    three_bridges(4200, 10);
    enable(25); /* TIM1_UP_TIM10 */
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

/* 17.3.12: everything goes off without the core, and stays so until the program allows it. */
static nh_time went_off;
static void goes(int pin, bool high) {
    if (pin == PIN_PA8 && !high)
        went_off = bench_now(b);
}
static void trip(void *level) {
    bench_wire(b, PIN_PB12, level ? NH_HIGH : NH_LOW);
}

TEST(brake) {
    three_bridges(4200, 84);
    pin_function(B, 12, 1);
    bench_wire(b, PIN_PB12, NH_LOW);
    for (int i = 1; i < 4; i++)
        set(CCR(TIM1, i), 4200);
    set(BDTR(TIM1), 84 | OSSI | OSSR | BKE | BKP | MOE);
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

/* Table 96 with OSSI: off, the outputs take their idle levels after the dead time; without, no level. */
TEST(idle_levels) {
    three_bridges(4200, 84);
    set(CR2(TIM1), 1 << 9 | 1 << 11 | 1 << 13); /* the lower transistors on */
    for (int i = 1; i < 4; i++)
        set(CCR(TIM1, i), 4200);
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

/* 18.3.12: a wheel with 4 counts for each period of its signals, forth and back, past zero */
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
    CHECK_NEAR(get(CCR(TIM2, 1)) - from, 8.4e6, 3); /* a clock counts whole femtoseconds */
}

/* 18.3.15: the enable of TIM2 starts TIM3; an update of TIM2 clocks it. */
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
    set(ARR(TIM2), 839);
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
    three_bridges(4200, 84);
    int before = rig_wakes();
    clear_bits(BDTR(TIM1), MOE);
    set_bits(CR1(TIM1), CEN);
    run_for(100 * NH_MS);
    CHECK(rig_wakes() - before < 10);
    CHECK(get(CNT(TIM1)) < 4201);
}

/* Tables 95, 99 and 102 for some: who a trigger comes from depends on both timers. */
TEST(triggers) {
    static const struct {
        uint32_t slave, input, master;
    } of[] = {{TIM1, 0, TIM5}, {TIM1, 3, TIM4}, {TIM2, 1, TIM8}, {TIM3, 2, TIM5},  {TIM4, 3, TIM8}, {TIM5, 0, TIM2},
              {TIM8, 2, TIM4}, {TIM9, 0, TIM2}, {TIM9, 1, TIM3}, {TIM12, 0, TIM4}, {TIM12, 1, TIM5}};
    static const uint32_t masters[] = {TIM1, TIM2, TIM3, TIM4, TIM5, TIM8};
    for (size_t i = 0; i < sizeof of / sizeof *of; i++)
        for (size_t k = 0; k < sizeof masters / sizeof *masters; k++) {
            if (masters[k] == of[i].slave)
                continue;
            start();
            set(CR2(masters[k]), 1 << 4);
            set(SMCR(of[i].slave), of[i].input << 4 | 6);
            set(CR1(masters[k]), CEN);
            CHECK((get(CR1(of[i].slave)) & CEN) == (masters[k] == of[i].master));
            rig_end();
        }
}

/* Table 102: TIM10 and TIM11 have no trigger output, TIM9 counts the pulses at their channel 1. */
TEST(output_as_trigger) {
    start();
    set(ARR(TIM10), 1679); /* 100 kHz */
    set(CCR(TIM10, 1), 100);
    set(CCMR(TIM10, 1), PWM1);
    set(CCER(TIM10), 1);
    set(EGR(TIM10), 1);
    set(SMCR(TIM9), 2 << 4 | 7);
    set(CR1(TIM9), CEN);
    set(CR1(TIM10), CEN);
    run_for(995 * NH_US);
    CHECK_NEAR(get(CNT(TIM9)), 100, 1);
}

/* Table 61: TIM1 and TIM10 share an interrupt, which stays while one of them asks. */
TEST(shared_interrupt) {
    start();
    enable(25);
    set(DIER(TIM1), UIF);
    set(DIER(TIM10), UIF);
    set(EGR(TIM1), 1);
    set(EGR(TIM10), 1);
    CHECK(entered() == 25);
    set(SR(TIM1), 0);
    leave();
    CHECK(entered() == 25);
    set(SR(TIM10), 0);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* What the small ones do not have: TIM6 has one flag, TIM9 counts upwards only. */
TEST(small_ones) {
    start();
    set(ARR(TIM6), 99);
    set(CR1(TIM6), CEN);
    run_for(10 * NH_US);
    CHECK(get(SR(TIM6)) == UIF);
    set(CR1(TIM9), 0xffff);
    CHECK(get(CR1(TIM9)) == 0x38f);
    get(CR2(TIM9));
    expect_fault("TIM9 has no such register");
    set(SMCR(TIM9), 3);
    expect_fault("TIM9 has neither an encoder mode nor");
    get(CCR(TIM6, 1));
    expect_fault("TIM6 has no such register");
    /* As ST's library does when it switches the timer off, and when it sets CR2 */
    CHECK(get(CCER(TIM6)) == 0);
    CHECK(get(SMCR(TIM6)) == 0);
    CHECK(get(CCER(TIM6)) == 0); /* and when it stops any timer; reserved in RM0090 20.4.9 */
    no_fault();
    set(SMCR(TIM6), 0);
    expect_fault("TIM6 has no such register");
}

TEST(not_modelled) {
    start();
    /* 17.4.7 and 17.4.19: neither says anything without a trigger, and without DMAR. */
    set(DCR(TIM1), 0x500);
    set(CCMR(TIM1, 1), 0x6c);
    CHECK(get(DCR(TIM1)) == 0x500 && get(CCMR(TIM1, 1)) == 0x6c);
    no_fault();
    set(DCR(TIM1) + 4, 0);
    expect_fault("a burst of a timer's DMA requests");
    set(SMCR(TIM1), 5 << 4 | 6);
    expect_fault("an output that a trigger speeds up");
    set(OR(TIM5), 0x40);
    expect_fault("TIMx_OR");
    set(CR1(TIM1), CEN);
    set(CR1(TIM1), CEN | CENTRED);
    expect_fault("switched to centre-aligned mode");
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
    RUN(timers_in_a_chain);
    RUN(triggers);
    RUN(output_as_trigger);
    RUN(shared_interrupt);
    RUN(small_ones);
    RUN(cost);
    RUN(not_modelled);
    return verdict();
}
