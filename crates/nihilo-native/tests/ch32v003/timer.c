/* timer.c - what the manual describes of TIM1 and TIM2 beyond counting: waveforms, inputs, slave
 * modes, break, interrupts. RM chapters 10 and 11. */
#include "rig.h"

#include <stdio.h>

enum { CEN = 1, URS = 4, OPM = 8, DIR = 16, ARPE = 128 };
enum { UIF = 1, CC1IF = 2, CC2IF = 4, COMIF = 32, TIF = 64, BIF = 128, CC1OF = 512, CC2OF = 1024 };
enum { OSSI = 1 << 10, OSSR = 1 << 11, BKE = 1 << 12, BKP = 1 << 13, AOE = 1 << 14, MOE = 1 << 15 };
enum { PWM1 = 6 << 4 | 8, PWM2 = 7 << 4 | 8 }; /* with preload */
#define CYCLE (125 * NH_NS)                    /* of HCLK after a reset */

static void start(void) {
    rig_play(0);
    set(RCC_APB2PCENR, ON_APB2);
    set(RCC_APB1PCENR, ON_TIM2);
}

/* CFGLR of one pin: 11 is an output of the peripheral, 4 a floating input. */
static void pin_mode(uint32_t port, int bit, uint32_t mode) {
    uint32_t reg = port + CFGLR;
    set(reg, (get(reg) & ~(15u << 4 * bit)) | mode << 4 * bit);
}

static void tim(uint32_t base, uint32_t reg, uint32_t value) {
    set16(base + reg, value);
}

static void fast_clock(void) {
    set(FLASH_ACTLR, 1);
    set(RCC_CTLR, 1 | 16 << 3 | 1 << 24);
    run_for(NH_MS);
    set(RCC_CFGR0, 2);
    run_for(NH_MS);
    CHECK(rig_hertz() > 46e6);
}

/* ------------------------------------------------------------- waveforms */

/* Period and high time of the pin from its third rising edge on */
static void measure(int pin, nh_time *period, nh_time *high) {
    nh_time from = bench_now(b);
    run_for(20 * NH_MS);
    nh_time up = edge_of(pin, true, from, 2), down = edge_of(pin, false, up, 0), next = edge_of(pin, true, up, 1);
    CHECK(next != NH_NEVER);
    *period = next - up;
    *high = down - up;
}

/* RM 10.3.5; TIM1_CH1 on PD2 at 48 MHz and at the edges of the clock's tolerance */
TEST(pwm) {
    static const double errors[] = {0, -0.022, 0.022};
    for (int i = 0; i < 3; i++) {
        start();
        bench_stimulus(b, STIM_CLOCK_ERROR, errors[i]);
        fast_clock();
        pin_mode(PORT_D, 2, 11);
        tim(TIM1, PSC, 7);
        tim(TIM1, ATRLR, 1999); /* 3 kHz */
        tim(TIM1, CH1CVR, 500);
        tim(TIM1, CHCTLR1, PWM1);
        tim(TIM1, CCER, 1);
        tim(TIM1, SWEVGR, 1);
        tim(TIM1, BDTR, MOE);
        tim(TIM1, CTLR1, ARPE | CEN);
        nh_time period, high;
        measure(PIN_PD2, &period, &high);
        CHECK_TIME(period, NH_S / 3000 / (1 + errors[i]), NH_NS);
        CHECK_TIME(high, NH_S / 12000 / (1 + errors[i]), NH_NS);
        /* The other mode, or the other polarity, makes 75 % of it, both 25 %. */
        tim(TIM1, CHCTLR1, PWM2);
        measure(PIN_PD2, &period, &high);
        CHECK_TIME(high, NH_S / 4000 / (1 + errors[i]), NH_NS);
        tim(TIM1, CCER, 3);
        measure(PIN_PD2, &period, &high);
        CHECK_TIME(high, NH_S / 12000 / (1 + errors[i]), NH_NS);
        rig_end();
    }
}

/* RM 10.4.12 and 10.4.14: preloaded values count from the next update on. */
TEST(preload) {
    start();
    pin_mode(PORT_D, 4, 11); /* TIM2_CH1 */
    tim(TIM2, ATRLR, 99);
    tim(TIM2, CH1CVR, 50);
    tim(TIM2, CHCTLR1, PWM1);
    tim(TIM2, CCER, 1);
    tim(TIM2, SWEVGR, 1);
    tim(TIM2, CTLR1, ARPE | CEN);
    nh_time begin = bench_now(b);
    run_for(20 * CYCLE);
    tim(TIM2, CH1CVR, 10);
    tim(TIM2, ATRLR, 199);
    run_for(400 * CYCLE);
    CHECK_TIME(edge_of(PIN_PD4, false, begin, 0) - begin, 50 * CYCLE, 1);
    CHECK_TIME(edge_of(PIN_PD4, true, begin + 1, 0) - begin, 100 * CYCLE, 1);
    CHECK_TIME(edge_of(PIN_PD4, false, begin, 1) - begin, 110 * CYCLE, 1);
    CHECK_TIME(edge_of(PIN_PD4, true, begin + 1, 1) - begin, 300 * CYCLE, 1);
}

/* RM 10.3.6: TIM1_CH1 on PD2 and CH1N on PD0, never on together */
TEST(dead_time) {
    static const struct {
        uint32_t dtg, cycles;
    } list[] = {{16, 16}, {0x80 | 5, 2 * 69}, {0xc0 | 3, 8 * 35}, {0xe0 | 1, 16 * 33}};
    for (int i = 0; i < 4; i++) {
        start();
        pin_mode(PORT_D, 2, 11);
        pin_mode(PORT_D, 0, 11);
        tim(TIM1, ATRLR, 3999);
        tim(TIM1, CH1CVR, 1000);
        tim(TIM1, CHCTLR1, PWM1);
        tim(TIM1, CCER, 5);
        tim(TIM1, SWEVGR, 1);
        tim(TIM1, BDTR, MOE | list[i].dtg);
        tim(TIM1, CTLR1, CEN);
        nh_time begin = bench_now(b) + 4000 * CYCLE, dead = list[i].cycles * CYCLE;
        run_for(9000 * CYCLE);
        CHECK_TIME(edge_of(PIN_PD0, false, begin, 0) - begin, 0, 1);
        CHECK_TIME(edge_of(PIN_PD2, true, begin, 0) - begin, dead, 1);
        CHECK_TIME(edge_of(PIN_PD2, false, begin, 0) - begin, 1000 * CYCLE, 1);
        CHECK_TIME(edge_of(PIN_PD0, true, begin, 0) - begin, 1000 * CYCLE + dead, 1);
        rig_end();
    }
}

/* It ends in the cycle in which the program writes to another pad of the port, which may come up to
 * 2 ps before that cycle begins: both pads change at the same moment. */
TEST(dead_time_and_port) {
    for (nh_time early = 0; early <= 2; early++) {
        start();
        pin_mode(PORT_D, 2, 11);
        pin_mode(PORT_D, 4, 3);
        tim(TIM1, ATRLR, 3999);
        tim(TIM1, CH1CVR, 1000);
        tim(TIM1, CHCTLR1, PWM1);
        tim(TIM1, CCER, 5);
        tim(TIM1, SWEVGR, 1);
        tim(TIM1, BDTR, MOE | 16);
        tim(TIM1, CTLR1, CEN);
        nh_time from = bench_now(b) + 100 * CYCLE, ends = bench_now(b) + 4016 * CYCLE;
        run_to(ends - early);
        set(PORT_D + BSHR, BIT(4));
        run_for(CYCLE);
        CHECK(edge_of(PIN_PD4, true, from, 0) == ends - early);
        CHECK(edge_of(PIN_PD2, true, from, 0) == ends - early);
        rig_end();
    }
}

/* Figure 10-3: with OCx off, OCxN follows OCxREF without being inverted. */
TEST(complementary_output_alone) {
    start();
    pin_mode(PORT_D, 0, 11);
    tim(TIM1, ATRLR, 99);
    tim(TIM1, CH1CVR, 25);
    tim(TIM1, CHCTLR1, PWM1);
    tim(TIM1, CCER, 4);
    tim(TIM1, SWEVGR, 1);
    tim(TIM1, BDTR, MOE);
    tim(TIM1, CTLR1, CEN);
    nh_time period, high;
    measure(PIN_PD0, &period, &high);
    CHECK_TIME(period, 100 * CYCLE, 1);
    CHECK_TIME(high, 25 * CYCLE, 1);
}

/* RM 10.3.8: a pulse of 30 cycles, 20 after a rising edge at TI2 (PD3) */
TEST(single_pulse) {
    start();
    pin_mode(PORT_D, 4, 11);
    tim(TIM2, ATRLR, 49);
    tim(TIM2, CH1CVR, 20);
    tim(TIM2, CHCTLR1, 7 << 4 | 1 << 8); /* PWM mode 2, IC2 on TI2 */
    tim(TIM2, CCER, 1);
    tim(TIM2, SMCFGR, 6 << 4 | 6);
    tim(TIM2, CTLR1, OPM);
    for (int i = 0; i < 3; i++) {
        run_for(200 * CYCLE);
        CHECK(!(get16(TIM2 + CTLR1) & CEN) && !bench_level(b, PIN_PD4));
        nh_time begin = bench_now(b);
        bench_wire(b, PIN_PD3, NH_HIGH);
        run_for(10 * CYCLE);
        CHECK(get16(TIM2 + CTLR1) & CEN);
        bench_wire(b, PIN_PD3, NH_LOW);
        run_for(200 * CYCLE);
        CHECK_TIME(edge_of(PIN_PD4, true, begin, 0) - begin, 20 * CYCLE, 1);
        CHECK_TIME(edge_of(PIN_PD4, false, begin, 0) - begin, 50 * CYCLE, 1);
        CHECK(edges_of(PIN_PD4, begin, bench_now(b)) == 2 && get16(TIM2 + CNT) == 0);
    }
}

/* ---------------------------------------------------------------- inputs */

/* A pulse at a pin, both levels in cycles */
static void pulse(int pin, uint32_t high, uint32_t low) {
    bench_wire(b, pin, NH_HIGH);
    run_for(high * CYCLE);
    bench_wire(b, pin, NH_LOW);
    run_for(low * CYCLE);
}

/* RM 10.3.1 */
TEST(capture) {
    start();
    enable(V_TIM2);
    tim(TIM2, CHCTLR1, 1 << 8); /* IC2 on TI2 */
    tim(TIM2, CCER, 1 << 4);
    tim(TIM2, DMAINTENR, CC2IF);
    tim(TIM2, CTLR1, CEN);
    run_for(100 * CYCLE);
    pulse(PIN_PD3, 7, 20);
    CHECK(entered() == V_TIM2 && get16(TIM2 + INTFR) == CC2IF);
    CHECK(get(TIM2 + CH2CVR) == 100 && get16(TIM2 + INTFR) == 0); /* reading clears */
    mret();
    pulse(PIN_PD3, 7, 20);
    pulse(PIN_PD3, 7, 20);
    CHECK(get16(TIM2 + INTFR) == (CC2IF | CC2OF)); /* one was lost */
    CHECK(get(TIM2 + CH2CVR) == 154);
    tim(TIM2, INTFR, 0);
    tim(TIM2, DMAINTENR, 0);
    /* The other edge */
    tim(TIM2, CCER, 3 << 4);
    pulse(PIN_PD3, 7, 20);
    CHECK(get(TIM2 + CH2CVR) == 188);
    /* RM 10.4.7, IC2PSC: every fourth */
    tim(TIM2, CCER, 0);
    tim(TIM2, CHCTLR1, (1 | 2 << 2) << 8);
    tim(TIM2, CCER, 1 << 4);
    for (int i = 0; i < 8; i++) {
        pulse(PIN_PD3, 5, 5);
        CHECK((get16(TIM2 + INTFR) & CC2IF) == (i % 4 == 3 ? CC2IF : 0));
        get(TIM2 + CH2CVR);
    }
    tim(TIM2, SWEVGR, CC2IF);
    CHECK((get16(TIM2 + INTFR) & CC2IF) && get(TIM2 + CH2CVR) == get16(TIM2 + CNT));
}

/* RM 10.4.7, IC1F = 3: 8 samples at the clock of the timer have to agree */
TEST(input_filter) {
    start();
    tim(TIM2, CHCTLR1, (1 | 3 << 4) << 8);
    tim(TIM2, CCER, 1 << 4);
    tim(TIM2, CTLR1, CEN);
    pulse(PIN_PD3, 6, 50);
    CHECK(get16(TIM2 + INTFR) == 0);
    pulse(PIN_PD3, 9, 50);
    CHECK(get16(TIM2 + INTFR) == CC2IF && get(TIM2 + CH2CVR) == 56 + 8);
}

/* RM 10.3.4, the example of the manual: TI1 of TIM2 is PD4 */
TEST(pwm_input) {
    start();
    tim(TIM2, CHCTLR1, 1 | 2 << 8);
    tim(TIM2, CCER, 1 | 3 << 4);
    tim(TIM2, SMCFGR, 5 << 4 | 4);
    tim(TIM2, CTLR1, CEN);
    for (int i = 0; i < 4; i++)
        pulse(PIN_PD4, 300, 700);
    CHECK(get(TIM2 + CH1CVR) == 1000 && get(TIM2 + CH2CVR) == 300);
}

/* RM table 10-1 */
TEST(encoder) {
    for (uint32_t mode = 1; mode < 4; mode++) {
        start();
        tim(TIM2, ATRLR, 0xffff);
        tim(TIM2, CHCTLR1, 1 | 1 << 8);
        tim(TIM2, SMCFGR, mode);
        tim(TIM2, CTLR1, CEN);
        /* PD4 is TI1, PD3 TI2; TI1 leads when it turns forwards. */
        static const int one[] = {1, 1, 0, 0}, two[] = {0, 1, 1, 0};
        uint32_t want = 0;
        for (int i = 0; i < 100; i++) {
            bool forwards = i < 60;
            int now = forwards ? i % 4 : (59 - (i - 60) + 3) % 4;
            uint32_t before = get16(TIM2 + CNT);
            bench_wire(b, PIN_PD4, one[now] ? NH_HIGH : NH_LOW);
            bench_wire(b, PIN_PD3, two[now] ? NH_HIGH : NH_LOW);
            run_for(5 * CYCLE);
            want = get16(TIM2 + CNT);
            CHECK(want == before || (want - before) % 65536 == (forwards ? 1u : 65535u));
            if (want != before)
                CHECK(((get16(TIM2 + CTLR1) & DIR) != 0) == !forwards);
        }
        CHECK(want == (mode == 3 ? 20 : 10));
        rig_end();
    }
}

/* RM 10.2.4: the pins as clock, through TI1 (mode 1) or ETR (mode 2, by 4) */
TEST(external_clock) {
    start();
    tim(TIM2, CHCTLR1, 1);
    tim(TIM2, SMCFGR, 5 << 4 | 7);
    tim(TIM2, PSC, 1);
    tim(TIM2, SWEVGR, 1);
    tim(TIM2, CTLR1, CEN);
    for (int i = 0; i < 21; i++)
        pulse(PIN_PD4, 3, 4);
    CHECK(get16(TIM2 + CNT) == 10);
    tim(TIM2, CTLR1, 0);
    tim(TIM2, SMCFGR, 0);
    tim(TIM2, SMCFGR, 1 << 14 | 2 << 12);
    tim(TIM2, PSC, 0);
    tim(TIM2, SWEVGR, 1);
    tim(TIM2, CTLR1, CEN);
    for (int i = 0; i < 40; i++)
        pulse(PIN_PD4, 3, 4);
    CHECK(get16(TIM2 + CNT) == 10);
}

/* RM 10.4.3, SMS */
TEST(gated_and_triggered) {
    start();
    tim(TIM2, CHCTLR1, 1);
    tim(TIM2, SMCFGR, 5 << 4 | 5); /* counts while TI1 is high */
    tim(TIM2, CTLR1, CEN);
    run_for(100 * CYCLE);
    CHECK(get16(TIM2 + CNT) == 0);
    pulse(PIN_PD4, 40, 100);
    CHECK(get16(TIM2 + CNT) == 40 && get16(TIM2 + INTFR) == TIF);
    /* TI1 is high already when the mode is chosen. */
    bench_wire(b, PIN_PD4, NH_HIGH);
    tim(TIM2, SMCFGR, 0);
    tim(TIM2, CNT, 0);
    tim(TIM2, SMCFGR, 5 << 4 | 5);
    run_for(30 * CYCLE);
    CHECK(get16(TIM2 + CNT) == 30);
    bench_wire(b, PIN_PD4, NH_LOW);
    tim(TIM2, CTLR1, 0);
    tim(TIM2, SMCFGR, 0);
    tim(TIM2, CNT, 0);
    tim(TIM2, SMCFGR, 5 << 4 | 6); /* starts with the edge */
    run_for(100 * CYCLE);
    CHECK(get16(TIM2 + CNT) == 0);
    pulse(PIN_PD4, 40, 100);
    CHECK(get16(TIM2 + CNT) == 140 && (get16(TIM2 + CTLR1) & CEN));
}

/* RM 11.4.3: MSM is for a slave timer, and without one the timer goes on as before. */
TEST(master_without_a_slave) {
    enum { MSM = 1 << 7 };
    start();
    tim(TIM2, CHCTLR1, 1);
    tim(TIM2, SMCFGR, MSM | 5 << 4 | 5);
    CHECK(get16(TIM2 + SMCFGR) == (MSM | 5 << 4 | 5));
    tim(TIM2, CTLR1, CEN);
    pulse(PIN_PD4, 40, 100);
    CHECK(get16(TIM2 + CNT) == 40);
}

/* TIM2 needs no MOE and has no BDTR, but WCH's examples set it there as well. */
TEST(outputs_of_tim2_switched_on) {
    start();
    pin_mode(PORT_D, 4, 11);
    tim(TIM2, CHCTLR1, 5 << 4);
    tim(TIM2, CCER, 1);
    CHECK(bench_drives(b, PIN_PD4) == NH_HIGH);
    tim(TIM2, BDTR, get16(TIM2 + BDTR) | MOE);
    CHECK(bench_drives(b, PIN_PD4) == NH_HIGH && !get16(TIM2 + BDTR));
}

/* RM 10.4.2, TI1S: an edge at any of the first three inputs */
TEST(three_inputs_as_one) {
    start();
    tim(TIM2, CTLR2, 1 << 7);
    tim(TIM2, CHCTLR1, 1);
    tim(TIM2, CCER, 1);
    tim(TIM2, CTLR1, CEN);
    run_for(10 * CYCLE);
    bench_wire(b, PIN_PC0, NH_HIGH);
    CHECK(get(TIM2 + CH1CVR) == 10);
    run_for(10 * CYCLE);
    bench_wire(b, PIN_PD3, NH_HIGH); /* two high: the exclusive or falls */
    CHECK(get(TIM2 + CH1CVR) == 10);
    run_for(10 * CYCLE);
    bench_wire(b, PIN_PD4, NH_HIGH);
    CHECK(get(TIM2 + CH1CVR) == 30);
}

/* ----------------------------------------------------------------- break */

/* RM 10.3.7: BKIN is PC2. */
TEST(brake) {
    start();
    enable(V_TIM1_BREAK);
    pin_mode(PORT_D, 2, 11);
    pin_mode(PORT_D, 0, 11);
    tim(TIM1, ATRLR, 99);
    tim(TIM1, CH1CVR, 100); /* always on */
    tim(TIM1, CHCTLR1, PWM1);
    tim(TIM1, CCER, 5);
    tim(TIM1, CTLR2, 1 << 9); /* OIS1N */
    tim(TIM1, SWEVGR, 1);
    tim(TIM1, INTFR, 0);
    tim(TIM1, DMAINTENR, BIF);
    tim(TIM1, BDTR, MOE | AOE | BKE | BKP | OSSI | 20);
    tim(TIM1, CTLR1, CEN);
    run_for(50 * CYCLE);
    CHECK(bench_drives(b, PIN_PD2) == NH_HIGH && bench_drives(b, PIN_PD0) == NH_LOW);
    bench_wire(b, PIN_PC2, NH_HIGH);
    run_for(0);
    CHECK(entered() == V_TIM1_BREAK && !(get16(TIM1 + BDTR) & MOE));
    /* Inactive for the dead time, then the idle levels */
    CHECK(bench_drives(b, PIN_PD2) == NH_LOW && bench_drives(b, PIN_PD0) == NH_LOW);
    run_for(20 * CYCLE);
    CHECK(bench_drives(b, PIN_PD2) == NH_LOW && bench_drives(b, PIN_PD0) == NH_HIGH);
    run_for(200 * CYCLE);
    tim(TIM1, BDTR, MOE | AOE | BKE | BKP | OSSI | 20);
    CHECK(!(get16(TIM1 + BDTR) & MOE)); /* not while the input is active */
    bench_wire(b, PIN_PC2, NH_LOW);
    tim(TIM1, INTFR, 0);
    mret();
    CHECK(entered() < 0 && !(get16(TIM1 + BDTR) & MOE));
    run_for(130 * CYCLE); /* AOE: with the next update */
    CHECK((get16(TIM1 + BDTR) & MOE) && bench_drives(b, PIN_PD2) == NH_HIGH);
    tim(TIM1, SWEVGR, BIF);
    CHECK(entered() == V_TIM1_BREAK);
    rig_end();
    /* What happens at the pin while the function is off counts once it is on. */
    start();
    tim(TIM1, BDTR, MOE | BKP);
    bench_wire(b, PIN_PC2, NH_HIGH);
    run_for(CYCLE);
    CHECK((get16(TIM1 + BDTR) & MOE) && !(get16(TIM1 + INTFR) & BIF));
    tim(TIM1, BDTR, MOE | BKP | BKE);
    CHECK(!(get16(TIM1 + BDTR) & MOE) && (get16(TIM1 + INTFR) & BIF));
    tim(TIM1, BDTR, MOE | BKP);
    tim(TIM1, INTFR, 0);
    bench_wire(b, PIN_PC2, NH_LOW);
    run_for(CYCLE);
    tim(TIM1, BDTR, MOE | BKP | BKE);
    CHECK((get16(TIM1 + BDTR) & MOE) && !(get16(TIM1 + INTFR) & BIF));
    bench_wire(b, PIN_PC2, NH_HIGH);
    run_for(CYCLE);
    CHECK(!(get16(TIM1 + BDTR) & MOE) && (get16(TIM1 + INTFR) & BIF));
    rig_end();
    /* RM table 10-2: without OSSI the pins are let go. */
    start();
    pin_mode(PORT_D, 2, 11);
    tim(TIM1, CCER, 1);
    CHECK(bench_drives(b, PIN_PD2) == NH_Z);
    tim(TIM1, BDTR, OSSI);
    run_for(CYCLE);
    CHECK(bench_drives(b, PIN_PD2) == NH_LOW);
}

/* RM 10.4.18 */
TEST(lock) {
    start();
    tim(TIM1, BDTR, 1 << 8 | 5);
    tim(TIM1, BDTR, 1 << 8 | 7);
    fault("TIM1_BDTR is locked at level 1");
    CHECK((get16(TIM1 + BDTR) & 0xff) == 5);
    tim(TIM1, BDTR, 1 << 8 | 5 | MOE | OSSR);
    CHECK(get16(TIM1 + BDTR) == (1 << 8 | 5 | MOE | OSSR));
}

/* RM 10.4.2, CCPC: modes and enables wait for a COM event. */
TEST(commutation) {
    start();
    enable(V_TIM1_TRIGGER);
    pin_mode(PORT_D, 2, 11);
    tim(TIM1, BDTR, MOE);
    tim(TIM1, CTLR2, 1);
    tim(TIM1, DMAINTENR, COMIF);
    tim(TIM1, CHCTLR1, 5 << 4);
    tim(TIM1, CCER, 1);
    CHECK(bench_drives(b, PIN_PD2) == NH_Z);
    tim(TIM1, SWEVGR, COMIF);
    CHECK(bench_drives(b, PIN_PD2) == NH_HIGH && entered() == V_TIM1_TRIGGER);
}

/* ------------------------------------------------------- interrupts and cost */

TEST(vectors) {
    static const struct {
        uint32_t base, flag;
        int vector;
    } list[] = {{TIM1, UIF, V_TIM1_UPDATE},  {TIM1, CC1IF, V_TIM1_COMPARE}, {TIM1, 1 << 4, V_TIM1_COMPARE},
                {TIM1, TIF, V_TIM1_TRIGGER}, {TIM2, UIF, V_TIM2},           {TIM2, CC2IF, V_TIM2}};
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        start();
        enable(list[i].vector);
        tim(list[i].base, SWEVGR, list[i].flag);
        CHECK(entered() < 0 && get16(list[i].base + INTFR) == list[i].flag);
        tim(list[i].base, DMAINTENR, list[i].flag);
        CHECK(entered() == list[i].vector);
        tim(list[i].base, INTFR, 0);
        mret();
        CHECK(entered() < 0);
        rig_end();
    }
}

/* RM 10.4.13: an update after RPTCR + 1 turns */
TEST(repetition) {
    start();
    enable(V_TIM1_UPDATE);
    tim(TIM1, ATRLR, 99);
    tim(TIM1, RPTCR, 4);
    tim(TIM1, CTLR1, URS);
    tim(TIM1, SWEVGR, 1);
    CHECK(get16(TIM1 + INTFR) == 0); /* URS: UG is no reason for the flag */
    tim(TIM1, DMAINTENR, UIF);
    tim(TIM1, CTLR1, URS | CEN);
    for (int i = 0; i < 3; i++) {
        run_for(499 * CYCLE);
        CHECK(entered() < 0);
        run_for(CYCLE);
        CHECK(entered() == V_TIM1_UPDATE);
        tim(TIM1, INTFR, 0);
        mret();
    }
}

TEST(an_interrupt_that_may_never_come) {
    start();
    tim(TIM2, ATRLR, 99);
    tim(TIM2, CH1CVR, 200);
    tim(TIM2, DMAINTENR, CC1IF | UIF);
    tim(TIM2, CTLR1, CEN);
    run_for(200 * CYCLE);
    fault("its compare value 200 is above the reload value 99");
}

/* The model asks to be woken only for what somebody notices. */
TEST(wake_ups) {
    start();
    fast_clock();
    pin_mode(PORT_D, 2, 11);
    tim(TIM1, ATRLR, 17777);
    tim(TIM1, CH1CVR, 8888);
    tim(TIM1, CHCTLR1, PWM1);
    tim(TIM1, CTLR1, CEN);
    tim(TIM2, CTLR1, CEN);
    int before = rig_wakes();
    run_for(NH_S);
    CHECK(rig_wakes() == before); /* nothing leaves the chip */
    tim(TIM1, CCER, 1);
    tim(TIM1, BDTR, MOE);
    int edges = edges_of(PIN_PD2, 0, NH_NEVER);
    run_for(NH_S);
    edges = edges_of(PIN_PD2, 0, NH_NEVER) - edges;
    CHECK_NEAR(edges, 5400, 2);
    CHECK_NEAR(rig_wakes() - before, edges, 3);
}

/* Times are rounded to picoseconds, so the core may see a cycle begin shortly before the wake-up
 * for what happens in it. The read that finds it changes more than what it reads. */
TEST(seen_first_by_the_core) {
    start();
    tim(TIM1, ATRLR, 99);
    tim(TIM1, DMAINTENR, UIF);
    tim(TIM1, CTLR1, CEN);
    run_for(100 * CYCLE - 1);
    int wakes = rig_wakes();
    CHECK(!(get(PFIC_IPR2) & BIT(V_TIM1_UPDATE - 32)));
    CHECK(get16(TIM1 + INTFR) & UIF);
    CHECK(get(PFIC_IPR2) & BIT(V_TIM1_UPDATE - 32));
    CHECK(rig_wakes() == wakes);
}

int main(void) {
    RUN(pwm);
    RUN(preload);
    RUN(dead_time);
    RUN(dead_time_and_port);
    RUN(complementary_output_alone);
    RUN(single_pulse);
    RUN(capture);
    RUN(input_filter);
    RUN(pwm_input);
    RUN(encoder);
    RUN(external_clock);
    RUN(gated_and_triggered);
    RUN(master_without_a_slave);
    RUN(outputs_of_tim2_switched_on);
    RUN(three_inputs_as_one);
    RUN(brake);
    RUN(lock);
    RUN(commutation);
    RUN(vectors);
    RUN(repetition);
    RUN(an_interrupt_that_may_never_come);
    RUN(wake_ups);
    RUN(seen_first_by_the_core);
    puts("ok");
}
