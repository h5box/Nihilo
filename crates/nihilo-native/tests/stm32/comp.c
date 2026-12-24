/* comp.c - the comparators: thresholds, outputs, breaks, blanking. RM chapter 24. */
#include "rig.h"

#define COMP(x) (0x40010200u + 4 * ((x) - 1))
#define DAC1 0x50000800u
#define DAC3 0x50001000u
enum { EN = 1, INPSEL = 1 << 8, POL = 1 << 15, BRGEN = 1 << 22, SCALEN = 1 << 23, VALUE = 1 << 30 };
#define INMSEL(n) ((uint32_t)(n) << 4)
#define HYST(n) ((uint32_t)(n) << 16)
#define BLANKSEL(n) ((uint32_t)(n) << 19)
#define LOCK BIT(31)
enum { CEN = 1, ARPE = 128, CENTRED = 32, PWM1 = 0x68, BIF = 128 };
enum { OSSI = 1 << 10, OSSR = 1 << 11, BKE = 1 << 12, BKP = 1 << 13, MOE = 1 << 15 };
#define TIM_AF1(tim) ((tim) + 0x60)
#define TIM_CCMR3(tim) ((tim) + 0x50)
#define TIM_CCR5(tim) ((tim) + 0x48)

/* PA1 against channel 1 of DAC3, at 1.65 V */
static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB2ENR, 5u << 16);
    set_bits(RCC_APB2ENR, BIT(0) | BIT(11));
    set(DAC3 + 0x3c, 2 << 14 | 3 | 3 << 16);
    set(DAC3, 1);
    run_for(2 * NH_US);
    set(DAC3 + 0x08, 2048);
}

static bool value(int x) {
    return get(COMP(x)) & VALUE;
}

TEST(thresholds) {
    start();
    bench_volts(b, PIN_PA1, 1.7);
    set(COMP(1), EN | INMSEL(4));
    CHECK(!value(1)); /* DS table 73: it starts within 5 us */
    run_for(6 * NH_US);
    CHECK(value(1));
    bench_volts(b, PIN_PA1, 1.64);
    run_for(2 * NH_US);
    CHECK(!value(1));
    /* A step of the converter is seen at once, but for the delay. */
    set(DAC3 + 0x08, 2000);
    run_for(30 * NH_NS);
    CHECK(value(1));
    /* 24.3.5: hysteresis acts on the way down only; the fourth is 36 mV. */
    set(DAC3 + 0x08, 2048);
    set(COMP(1), EN | INMSEL(4) | HYST(4));
    run_for(2 * NH_US);
    static const struct {
        double volts;
        bool high;
    } steps[] = {{1.649, false}, {1.651, true}, {1.62, true}, {1.61, false}, {1.649, false}};
    for (int i = 0; i < 5; i++) {
        bench_volts(b, PIN_PA1, steps[i].volts);
        run_for(2 * NH_US);
        CHECK(value(1) == steps[i].high);
    }
    /* Table 200: parts of VREFINT, 1.212 V here, once the scaler has started. */
    for (uint32_t k = 0; k < 4; k++) {
        set(COMP(2), 0);
        set(COMP(2), EN | INMSEL(k) | SCALEN | BRGEN);
        double limit = 1.212 * (k + 1) / 4;
        bench_volts(b, PIN_PA7, limit + 0.001);
        run_for(110 * NH_US);
        CHECK(value(2));
        bench_volts(b, PIN_PA7, limit - 0.001);
        run_for(2 * NH_US);
        CHECK(!value(2));
    }
    /* Pins on both sides */
    set(COMP(2), EN | INMSEL(7) | INPSEL);
    bench_volts(b, PIN_PA3, 2.0);
    bench_volts(b, PIN_PA2, 1.9);
    run_for(6 * NH_US);
    CHECK(value(2));
}

static nh_time turned;
static void output(int pin, bool high) {
    if (pin == PIN_PA6 && high)
        turned = bench_now(b);
}
/* RM table 287: a pulse of a comparator, measured by TIM2 with both edges */
TEST(timed) {
    start();
    set_bits(RCC_APB1ENR, 1);
    set(TIM2 + 0x5c, 1 | 1 << 8);
    set(CCMR(TIM2, 1), 1 | 1 << 8);
    set(CCER(TIM2), 1 | 3 << 4);
    set(CR1(TIM2), CEN);
    bench_volts(b, PIN_PA1, 1.0);
    set(COMP(1), EN | INMSEL(4));
    run_for(10 * NH_US);
    CHECK(!(get(SR(TIM2)) & 6));
    bench_volts(b, PIN_PA1, 2.0);
    run_for(100 * NH_US);
    CHECK((get(SR(TIM2)) & 6) == 2);
    bench_volts(b, PIN_PA1, 1.0);
    run_for(100 * NH_US);
    CHECK(get(SR(TIM2)) & 4);
    CHECK_NEAR(get(CCR(TIM2, 2)) - get(CCR(TIM2, 1)), 17000, 170); /* it looks every microsecond */
    /* Of a chip with four, the fifth is none. */
    set(TIM2 + 0x5c, 7);
#ifdef BIG
    no_fault();
#else
    expect_fault("reserved");
#endif
}

/* 0.1 V in each microsecond */
static double ramp;
static void climb(void *unused) {
    (void)unused;
    bench_volts(b, PIN_PA1, ramp += 0.001);
    if (ramp < 2)
        at(bench_now(b) + 10 * NH_NS, climb, NULL);
}

TEST(outputs) {
    start();
    pin_function(A, 6, 8);
    CHECK(!bench_level(b, PIN_PA6));
    bench_volts(b, PIN_PA1, 1);
    set(COMP(1), EN | INMSEL(4));
    run_for(6 * NH_US);
    /* A slope is met where it crosses. */
    ramp = 1;
    watch(output);
    nh_time begun = bench_now(b);
    climb(NULL);
    run_for(12 * NH_US);
    double late = (double)(turned - begun) / 1e3 - 6500;
    CHECK(late > 15 && late < 50); /* ns */
    CHECK(bench_level(b, PIN_PA6));
    CHECK(value(1));
    /* POL turns the output round, but not VALUE. */
    set_bits(COMP(1), POL);
    CHECK(!bench_level(b, PIN_PA6) && value(1));
    /* Line 21 of EXTI, and interrupt 64 */
    set(EXTI_FTSR1, BIT(21));
    set(EXTI_IMR1, BIT(21));
    clear_bits(COMP(1), POL);
    CHECK(!(get(EXTI_PR1) & BIT(21)));
    enable(64);
    bench_volts(b, PIN_PA1, 1);
    run_for(2 * NH_US);
    CHECK(entered() == 64);
    CHECK(get(EXTI_PR1) & BIT(21));
    set(EXTI_PR1, BIT(21));
    leave();
    /* 24.3.4 */
    set_bits(COMP(1), LOCK);
    uint32_t was = get(COMP(1));
    set(COMP(1), 0);
    expect_fault("locked until the next reset");
    CHECK(get(COMP(1)) == was);
}

static void pwm(uint32_t breaks) {
    pin_function(A, 8, 6);
    set(PSC(TIM1), 0);
    set(ARR(TIM1), 4250);
    set(CCR(TIM1, 1), 2125);
    set(CCMR(TIM1, 1), PWM1);
    set(CCER(TIM1), 1);
    set(BDTR(TIM1), breaks | OSSI | OSSR);
    set(EGR(TIM1), 1);
    set(CR1(TIM1), ARPE | CENTRED);
    set(SR(TIM1), 0);
    set_bits(BDTR(TIM1), MOE);
    set_bits(CR1(TIM1), CEN);
}

/* 29.3.18: too much current ends the pulses without the core, through the filter as well. */
TEST(trips_a_timer) {
    for (int filter = 0; filter < 2; filter++) {
        start();
        bench_volts(b, PIN_PA1, 1);
        set(COMP(1), EN | INMSEL(4));
        run_for(6 * NH_US);
        set(TIM_AF1(TIM1), 2);
        pwm(BKE | BKP | (filter ? 3 << 16 : 0));
        run_for(101 * NH_US); /* a bit after a turn: high */
        CHECK(bench_level(b, PIN_PA8));
        CHECK(!(get(SR(TIM1)) & BIF));
        bench_volts(b, PIN_PA1, 2);
        run_for(NH_US + 50 * NH_NS + (filter ? 50 * NH_NS : 0)); /* 8 clocks */
        CHECK(!bench_level(b, PIN_PA8));
        CHECK(get(SR(TIM1)) & BIF && !(get(BDTR(TIM1)) & MOE));
        set_bits(BDTR(TIM1), MOE);
        CHECK(!(get(BDTR(TIM1)) & MOE));
        bench_volts(b, PIN_PA1, 1);
        run_for(2 * NH_US);
        set_bits(BDTR(TIM1), MOE);
        run_for(100 * NH_US);
        CHECK(bench_level(b, PIN_PA8));
        /* The same signal, active low */
        set(TIM_AF1(TIM1), 2 | BIT(10));
        CHECK(!bench_level(b, PIN_PA8) || filter);
        run_for(100 * NH_NS);
        CHECK(!(get(BDTR(TIM1)) & MOE));
        rig_end();
    }
}

/* Figure 170: around the bottom of the counter, where OC5 is high, the output is low. */
TEST(blanking) {
    start();
    pin_function(A, 6, 8);
    pwm(0);
    set(TIM_CCMR3(TIM1), 0x68);
    set(TIM_CCR5(TIM1), 425);
    bench_volts(b, PIN_PA1, 2);
    set(COMP(1), EN | INMSEL(4) | BLANKSEL(1));
    run_for(120 * NH_US);
    int high = 0, wrong = 0;
    for (int i = 0; i < 1000; i++) {
        run_for(237 * NH_NS);
        bool level = bench_level(b, PIN_PA6);
        uint32_t count = get(CNT(TIM1));
        high += level;
        wrong += count > 430 ? !level : count < 420 && level;
        CHECK(value(1));
    }
    CHECK(wrong == 0);
    CHECK_NEAR(high, 900, 15);
}

int main(void) {
    RUN(thresholds);
    RUN(outputs);
    RUN(timed);
    RUN(trips_a_timer);
    RUN(blanking);
    return verdict();
}
