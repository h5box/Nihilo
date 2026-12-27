/* adc.c - the converters: voltages, times, groups, triggers, DMA, the watchdog. RM chapter 13. */
#include "rig.h"

#include <math.h>
#include <string.h>

enum { AWD = 1, EOC = 2, JEOC = 4, JSTRT = 8, STRT = 16, OVR = 32 };
enum { EOCIE = 1 << 5, JEOCIE = 1 << 7, SCAN = 1 << 8, AWDSGL = 1 << 9, JAUTO = 1 << 10, DISCEN = 1 << 11 };
enum { JDISCEN = 1 << 12, AWDEN = 1 << 23 };
enum { ADON = 1, CONT = 2, WITH_DMA = 1 << 8, DDS = 1 << 9, EOCS = 1 << 10, ALIGN = 1 << 11 };
enum { JSWSTART = 1 << 22, SWSTART = 1 << 30 };
enum { CEN = 1, PWM2 = 0x78, MOE = 1 << 15 };
#define CLOCK (8e12 / 168e6) /* of the converters in picoseconds: a quarter of 84 MHz */
#define RAM 0x20001000u

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, BIT(21) | BIT(22));
    set_bits(RCC_APB2ENR, 1 | 7 << 8);
    set_bits(RCC_APB1ENR, 7);
    set(MODER(A), 0xa800ffff); /* PA0 to PA7 */
    set(ADC_CCR, 1 << 16);
    for (int n = 1; n < 4; n++)
        set(ADC_CR2(n), ADON);
    run_for(3 * NH_US);
}

/* 13.13.14 with VREF+ at 3.3 V */
static uint32_t code_of(double volts) {
    return (uint32_t)fmin(4095, floor(volts / 3.3 * 4096 + 0.5));
}

static uint32_t convert(int n, uint32_t channel) {
    set(ADC_SQR3(n), channel);
    set_bits(ADC_CR2(n), SWSTART);
    CHECK(wait_bits(ADC_SR(n), EOC, EOC, 30 * NH_US));
    CHECK((get(ADC_SR(n)) & STRT) && !(get(ADC_CR2(n)) & SWSTART));
    set(ADC_SR(n), 0);
    return get(ADC_DR(n));
}

/* Until a flag comes, in picoseconds */
static double lasts(int n, uint32_t flag) {
    nh_time from = bench_now(b);
    while (!(get(ADC_SR(n)) & flag))
        run_for(100);
    return (double)(bench_now(b) - from);
}

/* Sampling is over within the first clocks: volts at the pins while it lasts, others before and after. */
static double set_to;
static void set_volts(void *volts) {
    set_to = *(const double *)volts;
    bench_volts(b, PIN_PA1, set_to);
}

TEST(voltages) {
    start();
    static const double volts[] = {0, 0.4, 1.65, 2.9, 3.3};
    for (int i = 0; i < 5; i++) {
        bench_volts(b, PIN_PA1, volts[i]);
        bench_volts(b, PIN_PA6, 3.3 - volts[i]);
        CHECK(convert(1, 1) == code_of(volts[i]));
        CHECK(convert(2, 6) == code_of(3.3 - volts[i]));
        CHECK(convert(3, 1) == code_of(volts[i]));
    }
    /* Resolution and alignment, 13.4 and 13.7 */
    bench_volts(b, PIN_PA1, 2.0);
    uint32_t code = code_of(2.0);
    for (uint32_t res = 0; res < 4; res++) {
        set(ADC_CR1(1), res << 24);
        CHECK(convert(1, 1) == code >> 2 * res);
        set_bits(ADC_CR2(1), ALIGN);
        CHECK(convert(1, 1) == (code >> 2 * res << (res == 3 ? 2 : 4 + 2 * res)));
        clear_bits(ADC_CR2(1), ALIGN);
    }
    /* Reading the data clears EOC. */
    set_bits(ADC_CR2(1), SWSTART);
    CHECK(wait_bits(ADC_SR(1), EOC, EOC, 10 * NH_US));
    get(ADC_DR(1));
    CHECK(!(get(ADC_SR(1)) & EOC));
}

/* DS tables 69 to 73: what the factory has written fits what the inner channels give. */
TEST(inner_channels) {
    start();
    bench_ambient(b, 47);
    bench_volts(b, PIN_VBAT, 2.7);
    set_bits(ADC_CCR, 3 << 22);
    set(ADC_SMPR1(1), 7u << 18 | 7 << 21 | 7 << 24);
    double vref = get16(0x1fff7a2a) * 3.3 / convert(1, 17);
    CHECK_NEAR(vref, 3.3, 0.003);
    double cold = get16(0x1fff7a2c), hot = get16(0x1fff7a2e);
    double celsius = 80 / (hot - cold) * (convert(1, 16) * vref / 3.3 - cold) + 30;
    CHECK_NEAR(celsius, 47, 0.7);
    CHECK_NEAR(convert(1, 18) * vref / 4096 * 2, 2.7, 0.002);
    convert(2, 16);
    expect_fault("ADC2 converts channel 16, which leads nowhere");
}

/* 13.5, 13.7 and DS table 67 for the latency */
TEST(times) {
    static const uint16_t sampling[] = {3, 15, 28, 56, 84, 112, 144, 480};
    start();
    set(ADC_SQR3(1), 2);
    for (uint32_t smp = 0; smp < 8; smp++)
        for (uint32_t res = 0; res < 4; res++) {
            set(ADC_SMPR2(1), smp << 6);
            set(ADC_CR1(1), res << 24);
            set_bits(ADC_CR2(1), SWSTART);
            CHECK_NEAR(lasts(1, EOC), (2 + sampling[smp] + 12 - 2 * res) * CLOCK, 6e3 + 100);
            get(ADC_DR(1));
        }
}

/* 13.3.8 and 13.8.1: a sequence into memory, again and again, with DMA2 stream 0 */
static void four_channels(uint32_t more) {
    for (int i = 0; i < 4; i++)
        bench_volts(b, PIN_PA0 + i, 0.5 * (i + 1));
    set(ADC_CR1(1), SCAN);
    set(ADC_SQR1(1), 3 << 20);
    set(ADC_SQR3(1), 3 | 1 << 5 | 0 << 10 | 2 << 15);
    set(DMA_PAR(DMA2, 0), ADC_DR(1));
    set(DMA_MAR(DMA2, 0, 0), RAM);
    set(DMA_NDTR(DMA2, 0), 8);
    set(DMA_CR(DMA2, 0), 1 << 13 | 1 << 11 | 1 << 10 | more | 1);
}

TEST(scan_with_dma) {
    static const double volts[] = {2, 1, 0.5, 1.5};
    start();
    four_channels(1 << 8);
    set(ADC_CR2(1), ADON | WITH_DMA | DDS | CONT);
    set_bits(ADC_CR2(1), SWSTART);
    CHECK_NEAR(lasts(1, EOC), (2 + 4 * 15) * CLOCK, 6e3 + 100);
    run_for(20 * NH_US);
    for (uint32_t i = 0; i < 8; i++)
        CHECK(get16(RAM + 2 * i) == code_of(volts[i % 4]));
    CHECK(!(get(ADC_SR(1)) & OVR));
    /* 13.3.5: it ends after the sequence in which CONT is cleared. */
    clear_bits(ADC_CR2(1), CONT);
    run_for(5 * NH_US);
    CHECK(get(DMA_NDTR(DMA2, 0)) % 4 == 0);
    /* With DDS clear no request comes after the last transfer, and no overrun either. */
    set(ADC_CR2(1), ADON);
    clear_bits(DMA_CR(DMA2, 0), 1);
    set(DMA2 + 8, 0x3d);
    four_channels(0);
    set(ADC_CR2(1), ADON | WITH_DMA | CONT);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(30 * NH_US);
    CHECK(get(DMA_ISR(DMA2, 0)) == 0x30);
    CHECK(!(get(ADC_SR(1)) & OVR));
}

/* 13.8.2: a result that nobody has read is lost, the older one stays, and nothing starts until the flag
 * is cleared. Without EOCS and DMA nobody counts (13.8.3). */
TEST(overrun) {
    start();
    static double one = 1, two = 2;
    set_volts(&one);
    set(ADC_SQR3(1), 1);
    set(ADC_CR2(1), ADON | EOCS);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(2 * NH_US);
    set_volts(&two);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(2 * NH_US);
    CHECK(get(ADC_SR(1)) & OVR);
    CHECK(get(ADC_DR(1)) == code_of(1));
    set_bits(ADC_CR2(1), SWSTART);
    run_for(2 * NH_US);
    CHECK(!(get(ADC_SR(1)) & EOC));
    set(ADC_SR(1), 0);
    CHECK(convert(1, 1) == code_of(2));
    set(ADC_CR2(1), ADON | CONT);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(20 * NH_US);
    CHECK(!(get(ADC_SR(1)) & OVR));
}

/* The example of 13.3.10: 8 conversions, 3 for each start, then 2, and from the beginning again */
TEST(discontinuous) {
    static const uint32_t channels[] = {0, 1, 2, 3, 6, 7, 5, 4};
    static const int parts[] = {3, 3, 2, 3};
    start();
    for (int i = 0; i < 8; i++)
        bench_volts(b, PIN_PA0 + i + (i > 3 ? 2 : 0), 0.3 * (i + 1));
    set(ADC_CR1(1), SCAN | DISCEN | 2 << 13);
    set(ADC_CR2(1), ADON | EOCS);
    set(ADC_SQR1(1), 7 << 20);
    set(ADC_SQR2(1), channels[6] | channels[7] << 5);
    set(ADC_SQR3(1),
        channels[0] | channels[1] << 5 | channels[2] << 10 | channels[3] << 15 | channels[4] << 20 | channels[5] << 25);
    int at = 0;
    for (int part = 0; part < 4; part++) {
        set_bits(ADC_CR2(1), SWSTART);
        for (int i = 0; i < parts[part]; i++, at++) {
            CHECK(wait_bits(ADC_SR(1), EOC, EOC, 2 * NH_US));
            CHECK(get(ADC_DR(1)) == code_of(0.3 * (channels[at % 8] + 1)));
        }
        run_for(3 * NH_US);
        CHECK(!(get(ADC_SR(1)) & EOC));
    }
}

/* 13.13.12: a short injected sequence is the end of JSQR; the offsets make results negative (13.4). */
TEST(injected) {
    start();
    for (int i = 0; i < 4; i++)
        bench_volts(b, PIN_PA0 + i, 0.5 * (i + 1));
    set(ADC_CR1(1), SCAN);
    set(ADC_JOFR(1, 1), 1000);
    for (uint32_t length = 1; length < 5; length++) {
        set(ADC_JSQR(1), (length - 1) << 20 | 0 | 1 << 5 | 2 << 10 | 3 << 15);
        set(ADC_SR(1), 0);
        set_bits(ADC_CR2(1), JSWSTART);
        CHECK_NEAR(lasts(1, JEOC), (3 + 15 * length) * CLOCK, 6e3 + 100);
        CHECK(get(ADC_SR(1)) == (JEOC | JSTRT));
        for (uint32_t k = 0; k < length; k++) {
            uint32_t code = code_of(0.5 * (4 - length + k + 1));
            CHECK(get(ADC_JDR(1, k + 1)) == ((code - (k ? 0 : 1000)) & 0xffff));
        }
    }
    /* 13.3.9: they interrupt a regular one, which is done again. */
    set(ADC_JOFR(1, 1), 0);
    set(ADC_JSQR(1), 1 << 20 | 2 << 10 | 2 << 15);
    set(ADC_SMPR2(1), 5 << 3); /* 112 clocks for channel 1 */
    set(ADC_SQR3(1), 1);
    set(ADC_SR(1), 0);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(4 * NH_US); /* of 6 */
    nh_time from = bench_now(b);
    set_bits(ADC_CR2(1), JSWSTART);
    lasts(1, JEOC);
    CHECK_NEAR((double)(bench_now(b) - from), (3 + 30) * CLOCK, 7e3);
    CHECK(!(get(ADC_SR(1)) & EOC));
    CHECK(get(ADC_JDR(1, 1)) == code_of(1.5) && get(ADC_JDR(1, 2)) == code_of(1.5));
    lasts(1, EOC);
    CHECK_NEAR((double)(bench_now(b) - from), (3 + 30 + 112 + 12) * CLOCK, 7e3);
    CHECK(get(ADC_DR(1)) == code_of(1));
    /* JAUTO: after the regular ones, without a start of their own */
    set(ADC_CR1(1), SCAN | JAUTO);
    set(ADC_SR(1), 0);
    set_bits(ADC_CR2(1), SWSTART);
    CHECK_NEAR(lasts(1, JEOC), (2 + 124 + 30) * CLOCK, 6e3 + 100);
}

/* As motor control does it: TIM1 counts up and down at 20 kHz, channel 4 starts the injected conversions of
 * two converters at the top, where the current is read. Table 70. */
TEST(triggered_by_the_timer) {
    start();
    static double quiet = 0.5, now = 2.5;
    set(ARR(TIM1), 4200);
    set(CCR(TIM1, 4), 4199);
    set(CCMR(TIM1, 4), PWM2 << 8);
    set(CCER(TIM1), 1 << 12);
    set(BDTR(TIM1), MOE);
    set(CR1(TIM1), 1 << 5);
    set(EGR(TIM1), 1);
    bench_volts(b, PIN_PA6, 1.25);
    set(ADC_JSQR(1), 1 << 15);
    set(ADC_JSQR(2), 6 << 15);
    set(ADC_CR1(1), JEOCIE);
    set(ADC_CR2(1), ADON | 1 << 20);
    set(ADC_CR2(2), ADON | 1 << 20);
    enable(18);
    set_volts(&quiet);
    nh_time begin = bench_now(b);
    set_bits(CR1(TIM1), CEN);
    nh_time last = 0;
    for (int i = 0; i < 20; i++) {
        nh_time top = begin + (nh_time)i * 50 * NH_US + 25 * NH_US;
        at(top - 100 * NH_NS, set_volts, &now);
        at(top + 400 * NH_NS, set_volts, &quiet); /* 3 + 3 clocks later the sample has been taken. */
        while (entered() != 18)
            run_for(20 * NH_NS);
        nh_time due = bench_now(b);
        CHECK_NEAR((double)(due - top), 18 * CLOCK, 40e3);
        CHECK(i == 0 || (due - last > 49900 * NH_NS && due - last < 50100 * NH_NS));
        last = due;
        CHECK(get(ADC_JDR(1, 1)) == code_of(2.5));
        CHECK(get(ADC_JDR(2, 1)) == code_of(1.25));
        CHECK(get(ADC_CSR) == (JEOC | JSTRT) * 0x101u);
        set(ADC_SR(1), 0);
        set(ADC_SR(2), 0);
        leave();
    }
}

/* Table 69: a trigger output of TIM3 and line 11 of EXTI start the regular group. */
TEST(other_triggers) {
    start();
    set(ADC_SQR3(1), 1);
    set(ADC_CR2(1), ADON | 1 << 28 | 8 << 24);
    set(ARR(TIM3), 839);
    set(CR2(TIM3), 2 << 4);
    set(CR1(TIM3), CEN);
    run_for(9 * NH_US);
    CHECK(!(get(ADC_SR(1)) & EOC));
    run_for(2 * NH_US);
    CHECK(get(ADC_SR(1)) & EOC);
    set(ADC_CR2(1), ADON | 2 << 28 | 15 << 24);
    set(ADC_SR(1), 0);
    bench_wire(b, PIN_PB11, NH_LOW);
    set(SYSCFG_EXTICR(11), 1 << 12);
    set(EXTI_RTSR, BIT(11));
    for (int i = 0; i < 2; i++) { /* the second edge meets a pending line */
        bench_wire(b, PIN_PB11, NH_HIGH);
        run_for(NH_US);
        CHECK(get(ADC_SR(1)) & EOC);
        set(ADC_SR(1), 0);
        bench_wire(b, PIN_PB11, NH_LOW);
        run_for(NH_US);
        CHECK(!(get(ADC_SR(1)) & EOC));
    }
}

/* 13.3.7 */
TEST(watchdog) {
    start();
    set(ADC_HTR(1), 3000);
    set(ADC_LTR(1), 1000);
    set(ADC_CR1(1), AWDEN | AWDSGL | 2);
    static const struct {
        uint32_t code;
        bool outside;
    } of[] = {{999, true}, {1000, false}, {3000, false}, {3001, true}};
    for (size_t i = 0; i < sizeof of / sizeof *of; i++)
        for (uint32_t channel = 2; channel < 4; channel++) {
            bench_volts(b, PIN_PA0 + (int)channel, of[i].code * 3.3 / 4096);
            set(ADC_SQR3(1), channel);
            set_bits(ADC_CR2(1), SWSTART);
            run_for(2 * NH_US);
            CHECK((get(ADC_SR(1)) & AWD) == (channel == 2 && of[i].outside));
            CHECK(get(ADC_DR(1)) == of[i].code);
            set(ADC_SR(1), 0);
        }
}

/* A pin that is an input, or an output for that matter, is measured all the same, and one line says so. */
TEST(digital_pin) {
    start();
    bench_volts(b, PIN_PA1, 1.1);
    pin_mode(A, 1, 0);
    for (int i = 0; i < 3; i++)
        CHECK(convert(1, 1) == code_of(1.1));
    const char *said = strstr(bench_log(b), "PA1 is converted, but it is not in analog mode");
    CHECK(said && !strstr(said + 1, "PA1 is converted"));
}

TEST(wrong_order) {
    start();
    set(ADC_CR2(1), 0);
    set(ADC_CR2(1), SWSTART);
    expect_fault("while ADON = 0");
    set(ADC_CR2(1), ADON);
    set_bits(ADC_CR2(1), SWSTART);
    expect_fault("less than 3 us after ADON");
    run_for(5 * NH_US);
    set(ADC_SQR3(1), 1);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(2 * NH_US);
    set(ADC_CCR, 0);
    set_bits(ADC_CR2(1), SWSTART);
    expect_fault("the ADC runs at 42.00 MHz");
    run_for(2 * NH_US);
    set(ADC_CCR, 1 << 16 | 0xf00); /* RM 13.13.16: DELAY is for converters that work together */
    no_fault();
    set(ADC_CCR, 1 << 16 | 7);
    expect_fault("converters that take turns");
    set(ADC_CR1(1), JAUTO | DISCEN);
    expect_fault("no discontinuous mode");
    set(ADC_CR1(1), JDISCEN | DISCEN);
    expect_fault("both groups in discontinuous mode");
}

/* 7.3.9: one bit resets all converters. */
/* 13.13.16: what all have in common is there with the clock of any of them, and goes with the last. */
TEST(one_alone) {
    for (int n = 1; n < 4; n++) {
        rig_start();
        rig_fast();
        set_bits(RCC_AHB1ENR, 1);
        set_bits(RCC_APB2ENR, 128u << n);
        set(MODER(A), 0xa800ffff);
        set(ADC_CCR, 1 << 16);
        no_fault();
        CHECK(get(ADC_CCR) == 1 << 16);
        set(ADC_CR2(n), ADON);
        run_for(3 * NH_US);
        bench_volts(b, PIN_PA1, 1.0);
        CHECK(convert(n, 1) == code_of(1.0));
        CHECK(get(ADC_CCR - 4) == 0);
        clear_bits(RCC_APB2ENR, 128u << n);
        set(ADC_CCR, 0);
        expect_fault("ADC_COMMON is used while its clock is off");
        set_bits(RCC_APB2ENR, 128u << n);
        CHECK(get(ADC_CCR) == 1 << 16);
    }
}

TEST(resets) {
    start();
    set(ADC_HTR(3), 5);
    set(RCC_APB2RSTR, BIT(8));
    CHECK(get(RCC_APB2RSTR) == BIT(8));
    set(RCC_APB2RSTR, 0);
    CHECK(get(ADC_HTR(3)) == 0xfff && get(ADC_CR2(2)) == 0);
}

/* 13.9: three converters, each with two channels, at the same moments, and their results one after the other into
 * memory, as the program of a motor controller wants them */
static void three_by_two(uint32_t multi, uint32_t dma) {
    static const uint32_t channels[3] = {0 | 3 << 5, 1 | 2 << 5, 2 | 1 << 5};
    set(ADC_CCR, 1 << 16 | multi | dma);
    for (int n = 1; n < 4; n++) {
        set(ADC_CR1(n), SCAN);
        set(ADC_SQR1(n), 1 << 20);
        set(ADC_SQR3(n), channels[n - 1]);
    }
    for (int i = 0; i < 4; i++)
        bench_volts(b, PIN_PA0 + i, 0.5 * (i + 1));
}
static void common_stream(uint32_t size, uint32_t items, uint32_t more) {
    set(DMA_PAR(DMA2, 4), ADC_CCR + 4);
    set(DMA_MAR(DMA2, 4, 0), RAM);
    set(DMA_NDTR(DMA2, 4), items);
    set(DMA_CR(DMA2, 4), size << 13 | size << 11 | 1 << 10 | more | 1);
}
enum {
    REGULAR_OF_3 = 0x16,
    INJECTED_OF_3 = 0x15,
    ALL_OF_3 = 0x11,
    REGULAR_OF_2 = 6,
    MODE_1 = 1 << 14,
    MODE_2 = 2 << 14
};
enum { COMMON_DDS = 1 << 13, ROUND = 1 << 8 };

TEST(three_at_once) {
    static const double volts[] = {0.5, 1, 1.5, 2, 1.5, 1};
    start();
    three_by_two(REGULAR_OF_3, MODE_1 | COMMON_DDS);
    common_stream(1, 6, ROUND);
    for (int turn = 0; turn < 3; turn++) {
        bench_volts(b, PIN_PA0, 0.5 + 0.1 * turn);
        set_bits(ADC_CR2(1), SWSTART);
        CHECK_NEAR(lasts(1, EOC), (2 + 2 * 15) * CLOCK, 6e3 + 100);
        run_for(NH_US);
        CHECK(!((get(ADC_SR(2)) | get(ADC_SR(3)) | get(ADC_SR(1))) & (OVR | EOC)));
        for (uint32_t i = 0; i < 6; i++)
            CHECK(get16(RAM + 2 * i) == code_of(volts[i] + (i ? 0 : 0.1 * turn)));
        CHECK(get(DMA_NDTR(DMA2, 4)) == 6 && get(DMA_ISR(DMA2, 4)) & 0x20);
        set(DMA2 + 0xc, 0x3d);
    }
    no_fault();
    /* Without DDS no request comes after the last transfer. */
    clear_bits(DMA_CR(DMA2, 4), 1);
    set(DMA2 + 0xc, 0x3d);
    set(ADC_CCR, 1 << 16 | REGULAR_OF_3);
    three_by_two(REGULAR_OF_3, MODE_1);
    common_stream(1, 6, ROUND);
    for (int turn = 0; turn < 2; turn++) {
        set_bits(ADC_CR2(1), SWSTART);
        run_for(5 * NH_US);
        CHECK(get(DMA_NDTR(DMA2, 4)) == 6 && !(get(ADC_SR(1)) & OVR));
        CHECK(!!(get(DMA_ISR(DMA2, 4)) & 0x20) == (turn == 0));
        set(DMA2 + 0xc, 0x3d);
    }
    no_fault();
}

TEST(two_at_once) {
    start();
    three_by_two(REGULAR_OF_2, MODE_2 | COMMON_DDS);
    common_stream(2, 2, 0);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(5 * NH_US);
    CHECK(get(RAM) == (code_of(1) << 16 | code_of(0.5)) && get(RAM + 4) == (code_of(1.5) << 16 | code_of(2)));
    CHECK(!(get(ADC_SR(3)) & STRT)); /* it has not been asked */
    /* Nobody fetches the next ones: an overrun, and no request until its flag is cleared. */
    set(DMA2 + 0xc, 0x3d);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(5 * NH_US);
    CHECK(get(ADC_SR(1)) & OVR);
    common_stream(2, 2, 0);
    run_for(NH_US);
    CHECK(get(DMA_NDTR(DMA2, 4)) == 2);
    set(ADC_SR(1), 0);
    set(ADC_SR(2), 0);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(5 * NH_US);
    CHECK(get(DMA_NDTR(DMA2, 4)) == 0 && get(RAM + 4) == (code_of(1.5) << 16 | code_of(2)));
    /* Without DMA the program reads the register, which it may do only then. */
    set(ADC_CCR, 1 << 16 | REGULAR_OF_2);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(5 * NH_US);
    CHECK(get(ADC_CCR + 4) == (code_of(1.5) << 16 | code_of(2)));
    no_fault();
    set(ADC_CCR, 1 << 16);
    get(ADC_CCR + 4);
    expect_fault("ADC_CDR is read, but the converters do not work together");
}

/* 13.9.1: the injected groups by the trigger of ADC1, while the regular ones go on for themselves */
TEST(injected_at_once) {
    start();
    three_by_two(INJECTED_OF_3, 0);
    for (uint32_t n = 1; n < 4; n++)
        set(ADC_JSQR(n), (n - 1) << 15);
    set_bits(ADC_CR2(1), JSWSTART);
    CHECK_NEAR(lasts(1, JEOC), (3 + 15) * CLOCK, 6e3 + 100);
    CHECK(get(ADC_CSR) == (JEOC | JSTRT) * 0x10101u);
    for (int n = 1; n < 4; n++)
        CHECK(get(ADC_JDR(n, 1)) == code_of(0.5 * n));
    set_bits(ADC_CR2(1), SWSTART);
    run_for(5 * NH_US);
    CHECK((get(ADC_SR(1)) & STRT) && !(get(ADC_SR(2)) & STRT));
    set(ADC_CCR, 1 << 16 | ALL_OF_3);
    set_bits(ADC_CR2(1), SWSTART);
    CHECK((get(ADC_SR(2)) & STRT) && (get(ADC_SR(3)) & STRT));
    no_fault();
}

TEST(together_and_wrong) {
    start();
    three_by_two(REGULAR_OF_3, MODE_2);
    set_bits(ADC_CR2(1), SWSTART);
    run_for(5 * NH_US);
    expect_fault("DMA mode 2 in ADC_CCR is not for 3 converters");
    set(ADC_CCR, 1 << 16 | REGULAR_OF_3);
    set_bits(ADC_CR2(2), JSWSTART);
    expect_fault("ADC2 converts an injected group in the regular simultaneous mode");
    set_bits(ADC_CR2(3), 1 << 28);
    set_bits(ADC_CR2(1), SWSTART);
    expect_fault("ADC3 has a trigger of its own, but follows ADC1");
    set(ADC_CCR, 1 << 16 | 0x17);
    expect_fault("converters that take turns");
    set(ADC_CCR, 1 << 16 | 3);
    expect_fault("reserved value 0x03");
}

int main(void) {
    RUN(voltages);
    RUN(inner_channels);
    RUN(times);
    RUN(scan_with_dma);
    RUN(overrun);
    RUN(discontinuous);
    RUN(injected);
    RUN(triggered_by_the_timer);
    RUN(other_triggers);
    RUN(watchdog);
    RUN(digital_pin);
    RUN(wrong_order);
    RUN(one_alone);
    RUN(three_at_once);
    RUN(two_at_once);
    RUN(injected_at_once);
    RUN(together_and_wrong);
    RUN(resets);
    return verdict();
}
