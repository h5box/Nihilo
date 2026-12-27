/* adc.c - the converters: voltages, times, groups, triggers, the queue, watchdogs. RM chapter 21. */
#include "rig.h"

#include <math.h>

enum { ADRDY = 1, EOSMP = 2, EOC = 4, EOS = 8, OVR = 16, JEOC = 32, JEOS = 64, AWD1 = 128, AWD2 = 256, JQOVF = 1024 };
enum { ADEN = 1, ADDIS = 2, ADSTART = 4, JADSTART = 8, ADSTP = 16, JADSTP = 32 };
enum { DMAEN = 1, DMACFG = 2, OVRMOD = 1 << 12, CONT = 1 << 13, ALIGN = 1 << 15, DISCEN = 1 << 16, JQM = 1 << 21 };
enum { CEN = 1, PWM1 = 0x68, PWM2 = 0x78, MOE = 1 << 15 };
#define ADVREGEN BIT(28)
#define DEEPPWD BIT(29)
#define ADCAL BIT(31)
#define JQDIS BIT(31)
#define FS_CYCLE (1e15 / 170e6)
#define CLOCK (4 * FS_CYCLE / 1e3) /* of the converters in picoseconds: HCLK / 4 = 42.5 MHz */

static void adc_on(uint32_t adc) {
    set(ADC_CR(adc), 0);
    set(ADC_CR(adc), ADVREGEN);
    run_for(21 * NH_US);
    set_bits(ADC_CR(adc), ADCAL);
    CHECK(wait_bits(ADC_CR(adc), ADCAL, 0, 10 * NH_US));
    run_for(NH_US);
    set_bits(ADC_CR(adc), ADEN);
    CHECK(wait_bits(ADC_ISR(adc), ADRDY, ADRDY, 10 * NH_US));
}

static void adcs_on(void) {
    rig_fast();
    set_bits(RCC_AHB2ENR, BIT(13));
    set_bits(RCC_AHB1ENR, 7);
    set_bits(RCC_APB2ENR, BIT(11));
    set(ADC12_CCR, 3 << 16);
    adc_on(ADC1);
    adc_on(ADC2);
}

static void start(void) {
    rig_start();
    adcs_on();
}

/* 21.7.15 with VREF+ at 3.3 V */
static uint32_t code_of(double volts) {
    return (uint32_t)fmin(4095, floor(volts / 3.3 * 4096 + 0.5));
}

static uint32_t convert(uint32_t adc, uint32_t channel) {
    set(ADC_SQR(adc, 1), channel << 6);
    set_bits(ADC_CR(adc), ADSTART);
    CHECK(wait_bits(ADC_ISR(adc), EOC, EOC, 20 * NH_US));
    CHECK(!(get(ADC_CR(adc)) & ADSTART)); /* 21.4.15 */
    set(ADC_ISR(adc), EOS | EOSMP);
    return get(ADC_DR(adc));
}

TEST(voltages) {
    start();
    static const double volts[] = {0, 0.4, 1.65, 2.9, 3.3};
    for (int i = 0; i < 5; i++) {
        bench_volts(b, PIN_PA1, volts[i]);
        bench_volts(b, PIN_PA6, 3.3 - volts[i]);
        CHECK(convert(ADC1, 2) == code_of(volts[i]));
        CHECK(convert(ADC2, 3) == code_of(3.3 - volts[i]));
    }
    CHECK(!(get(ADC_ISR(ADC1)) & EOC)); /* reading the data clears it. */
    /* Resolution, alignment, offset, gain: 21.4.22 and figures 115 to 118 */
    bench_volts(b, PIN_PA1, 2.0);
    uint32_t code = code_of(2.0);
    for (uint32_t res = 0; res < 4; res++) {
        set(ADC_CFGR(ADC1), JQDIS | res << 3);
        CHECK(convert(ADC1, 2) == code >> 2 * res);
        set(ADC_CFGR(ADC1), JQDIS | res << 3 | ALIGN);
        CHECK(convert(ADC1, 2) == (code >> 2 * res << (res == 3 ? 2 : 4 + 2 * res)));
    }
    set(ADC_CFGR(ADC1), JQDIS);
    set(ADC_OFR(ADC1, 1), BIT(31) | 2 << 26 | 3000);
    CHECK(convert(ADC1, 2) == (uint16_t)(code - 3000));
    set(ADC_OFR(ADC1, 1), BIT(31) | BIT(25) | 2 << 26 | 3000);
    CHECK(convert(ADC1, 2) == 0);
    set(ADC_OFR(ADC1, 1), 0);
    set(ADC_GCOMP(ADC1), 2048);
    set(ADC_CFGR2(ADC1), BIT(16));
    CHECK_NEAR(convert(ADC1, 2), code / 2.0, 0.5);
}

/* DS 3.18.1 and RM 21.4.31 to 21.4.33: what the factory has written, and the formulas of the manual */
TEST(inner_channels) {
    start();
    bench_ambient(b, 47);
    bench_volts(b, PIN_VBAT, 2.7);
    set_bits(ADC12_CCR, 7 << 22);
    set(ADC_SMPR(ADC1, 16), 7u << 18 | 7 << 21 | 7 << 24);
    double vref = get16(0x1fff75aa) * 3.0 / convert(ADC1, 18);
    CHECK_NEAR(vref, 3.3, 0.003);
    double cold = get16(0x1fff75a8), hot = get16(0x1fff75ca);
    double celsius = 100 / (hot - cold) * (convert(ADC1, 16) * vref / 3.0 - cold) + 30;
    CHECK_NEAR(celsius, 47, 0.7);
    CHECK_NEAR(convert(ADC1, 17) * vref / 4096 * 3, 2.7, 0.004);
    set(ADC12_CCR, 3 << 16);
}

TEST(differential) {
    start();
    set(ADC_CR(ADC1), get(ADC_CR(ADC1)) | ADDIS);
    CHECK(!(get(ADC_CR(ADC1)) & ADEN));
    set(ADC_DIFSEL(ADC1), 1 << 1);
    set(ADC_ISR(ADC1), ADRDY);
    set_bits(ADC_CR(ADC1), BIT(30));
    set_bits(ADC_CR(ADC1), ADCAL);
    CHECK(wait_bits(ADC_CR(ADC1), ADCAL, 0, 10 * NH_US));
    run_for(NH_US);
    set_bits(ADC_CR(ADC1), ADEN);
    CHECK(wait_bits(ADC_ISR(ADC1), ADRDY, ADRDY, 10 * NH_US));
    static const double plus[] = {0, 1.65, 3.3, 2.15};
    for (int i = 0; i < 4; i++) {
        bench_volts(b, PIN_PA0, plus[i]);
        bench_volts(b, PIN_PA1, 3.3 - plus[i]);
        CHECK_NEAR(convert(ADC1, 1), fmin(4095, 2048 + 2048 * (2 * plus[i] - 3.3) / 3.3), 0.6);
    }
}

/* 21.4.16, table 170, and DS table 60 for the latency */
TEST(times) {
    static const double sampling[] = {2.5, 6.5, 12.5, 24.5, 47.5, 92.5, 247.5, 640.5};
    static const double successive[] = {12.5, 10.5, 8.5, 6.5};
    start();
    set(ADC_IER(ADC1), EOC);
    enable(18);
    for (uint32_t smp = 0; smp < 8; smp++)
        for (uint32_t res = 0; res < 4; res++) {
            set(ADC_SMPR(ADC1, 2), smp << 6);
            set(ADC_CFGR(ADC1), JQDIS | res << 3);
            set(ADC_SQR(ADC1, 1), 2 << 6);
            nh_time from = bench_now(b);
            set_bits(ADC_CR(ADC1), ADSTART);
            while (entered() != 18)
                run_for(100);
            CHECK_NEAR((double)(bench_now(b) - from), (2 + sampling[smp] + successive[res]) * CLOCK, 6e3 + 100);
            get(ADC_DR(ADC1));
            leave();
        }
}

/* 21.4.12: what a source of current does to the capacitor is not modelled, but the shortest time is
 * refused to a slow channel (DS table 61). */
TEST(too_short) {
    start();
    pin_mode(B, 0, 3);
    convert(ADC1, 15);
    expect_fault("slow one and needs 6.5 clocks");
    set(ADC_SMPR(ADC1, 15), 1 << 15 | 1 << 18);
    convert(ADC1, 15);
    no_fault();
    pin_mode(A, 1, 0);
    convert(ADC1, 2);
    expect_fault("PA1 is converted, but it is not in analog mode");
    pin_mode(A, 1, 3);
    convert(ADC1, 16);
    expect_fault("channel 16, which leads nowhere");
}

/* A scan of five channels into memory */
TEST(scan_with_dma) {
    start();
    static const int pins[] = {PIN_PA0, PIN_PA1, PIN_PA2, PIN_PA3, PIN_PB14};
    for (int i = 0; i < 5; i++)
        bench_volts(b, pins[i], 0.3 + 0.5 * i);
    set(ADC_SQR(ADC1, 1), 4 | 1 << 6 | 2 << 12 | 3 << 18 | 4 << 24);
    set(ADC_SQR(ADC1, 2), 5);
    set(ADC_CFGR(ADC1), JQDIS | DMAEN | DMACFG | CONT);
    set(DMAMUX(0), 5);
    set(CPAR(DMA1, 1), ADC_DR(ADC1));
    set(CMAR(DMA1, 1), 0x20000100);
    set(CNDTR(DMA1, 1), 5);
    set(CCR_(DMA1, 1), 1 << 8 | 1 << 10 | 1 << 7 | 1 << 5 | 1);
    set_bits(ADC_CR(ADC1), ADSTART);
    run_for(100 * NH_US);
    for (int i = 0; i < 5; i++)
        CHECK(get16(0x20000100 + 2 * (uint32_t)i) == code_of(0.3 + 0.5 * i));
    CHECK(!(get(ADC_ISR(ADC1)) & OVR));
    CHECK(get(ADC_CR(ADC1)) & ADSTART);
    set_bits(ADC_CR(ADC1), ADSTP);
    CHECK(!(get(ADC_CR(ADC1)) & (ADSTART | ADSTP)));
    /* One shot: after the last transfer nothing is converted any more (21.4.26). */
    set(ADC_CFGR(ADC1), JQDIS | DMAEN | CONT);
    set(CCR_(DMA1, 1), 0);
    set(CNDTR(DMA1, 1), 5);
    set(CCR_(DMA1, 1), 1 << 8 | 1 << 10 | 1 << 7 | 1);
    set_bits(ADC_CR(ADC1), ADSTART);
    run_for(20 * NH_US);
    set(ADC_ISR(ADC1), EOC | EOS | EOSMP | OVR);
    run_for(20 * NH_US);
    CHECK(!(get(ADC_ISR(ADC1)) & (EOC | EOS | OVR)));
}

/* 21.4.26 */
TEST(overrun) {
    start();
    for (uint32_t mode = 0; mode < 2; mode++) {
        set(ADC_CFGR(ADC1), JQDIS | (mode ? OVRMOD : 0));
        set(ADC_SQR(ADC1, 1), 2 << 6);
        for (int i = 0; i < 2; i++) {
            bench_volts(b, PIN_PA1, 1 + i);
            set_bits(ADC_CR(ADC1), ADSTART);
            run_for(NH_US);
        }
        CHECK(get(ADC_ISR(ADC1)) & OVR);
        CHECK(get(ADC_DR(ADC1)) == code_of(1 + (int)mode));
        set(ADC_ISR(ADC1), OVR);
    }
}

/* 21.4.20: nine channels in parts of three */
TEST(discontinuous) {
    start();
    set(ADC_CFGR(ADC1), JQDIS | OVRMOD | DISCEN | 2 << 17);
    set(ADC_SQR(ADC1, 1), 6 | 1 << 6 | 1 << 12 | 1 << 18 | 2 << 24);
    set(ADC_SQR(ADC1, 2), 2 | 2 << 6 | 3 << 12);
    for (int i = 0; i < 3; i++)
        bench_volts(b, PIN_PA0 + i, 0.5 + i);
    for (int part = 0; part < 6; part++) {
        set(ADC_ISR(ADC1), EOS);
        set_bits(ADC_CR(ADC1), ADSTART);
        run_for(5 * NH_US);
        CHECK(get(ADC_DR(ADC1)) == code_of(0.5 + part % 3));
        CHECK(!(get(ADC_ISR(ADC1)) & EOS) == (part % 3 != 2));
        set(ADC_ISR(ADC1), OVR);
    }
}

/* ------------------------------------------------- in step with a timer */

static double saw_at_overflow; /* what PA1 has only for a moment */
static void timer_of_20_khz(void) {
    set(ARR(TIM1), 4250);
    set(RCR(TIM1), 1);
    set(CR1(TIM1), 1 << 7 | 1 << 5);
    set(CCR(TIM1, 4), 4249);
    set(CCMR(TIM1, 3), PWM2 << 8);
    set(CR2(TIM1), 7 << 4); /* OC4REFC is TRGO: it rises a clock before the overflow. */
    set(EGR(TIM1), 1);
}
static void set_volts(void *volts) {
    bench_volts(b, PIN_PA1, *(double *)volts);
}

/* Both converters take their samples in the middle of a period, half of it after the underflow. */
TEST(triggered_by_the_timer) {
    start();
    static double quiet = 0.5, now = 2.5;
    timer_of_20_khz();
    bench_volts(b, PIN_PA6, 1.25);
    set(ADC_JSQR(ADC1), 1 << 7 | 2 << 9);
    set(ADC_JSQR(ADC2), 1 << 7 | 3 << 9);
    set(ADC_IER(ADC1), JEOS);
    enable(18);
    set_bits(ADC_CR(ADC1), JADSTART);
    set_bits(ADC_CR(ADC2), JADSTART);
    set_volts(&quiet);
    nh_time begin = bench_now(b);
    set_bits(CR1(TIM1), CEN);
    nh_time last = 0;
    saw_at_overflow = 0;
    for (int i = 0; i < 20; i++) {
        nh_time overflow = begin + (nh_time)i * 50 * NH_US + 25 * NH_US;
        at(overflow, set_volts, &now);
        at(overflow + 100 * NH_NS, set_volts, &quiet); /* 2 + 2.5 clocks later the sample has been taken. */
        while (entered() != 18)
            run_for(20 * NH_NS);
        nh_time due = bench_now(b);
        CHECK_NEAR((double)(due - overflow), 17 * CLOCK, 40e3);
        CHECK(i == 0 || (due - last > 49900 * NH_NS && due - last < 50100 * NH_NS));
        last = due;
        CHECK(get(ADC_JDR(ADC1, 1)) == code_of(2.5));
        CHECK(get(ADC_JDR(ADC2, 1)) == code_of(1.25));
        CHECK(get(ADC_CR(ADC1)) & JADSTART);
        set(ADC_ISR(ADC1), JEOS | JEOC);
        leave();
    }
}

/* 21.4.19: injected conversions interrupt a regular one, which is done again. */
TEST(injected_go_first) {
    start();
    bench_volts(b, PIN_PA1, 1);
    bench_volts(b, PIN_PA2, 2);
    set(ADC_SMPR(ADC1, 2), 5 << 6);
    set(ADC_SQR(ADC1, 1), 2 << 6);
    set(ADC_JSQR(ADC1), 1 | 3 << 9 | 3 << 15);
    set_bits(ADC_CR(ADC1), ADSTART);
    run_for(2 * NH_US); /* of 2.5 */
    nh_time from = bench_now(b);
    set_bits(ADC_CR(ADC1), JADSTART);
    while (!(get(ADC_ISR(ADC1)) & JEOS))
        run_for(NH_NS);
    CHECK_NEAR((double)(bench_now(b) - from), (3 + 30) * CLOCK, 7e3);
    CHECK(!(get(ADC_ISR(ADC1)) & EOC));
    CHECK(get(ADC_JDR(ADC1, 1)) == code_of(2) && get(ADC_JDR(ADC1, 2)) == code_of(2));
    while (!(get(ADC_ISR(ADC1)) & EOC))
        run_for(NH_NS);
    CHECK_NEAR((double)(bench_now(b) - from), (3 + 30 + 92.5 + 12.5) * CLOCK, 7e3);
    CHECK(get(ADC_DR(ADC1)) == code_of(1));
}

/* Figures 99, 101, 103 and 104 */
TEST(queue) {
    enum { HARD = 1 << 7 };
    for (uint32_t mode = 0; mode < 2; mode++) {
        start();
        set(ADC_CFGR(ADC1), mode ? JQM : 0);
        timer_of_20_khz();
        set(ADC_JSQR(ADC1), HARD | 1 << 9);
        set(ADC_JSQR(ADC1), HARD | 2 << 9);
        CHECK(get(ADC_JSQR(ADC1)) == (HARD | 1 << 9));
        CHECK(!(get(ADC_ISR(ADC1)) & JQOVF));
        set(ADC_JSQR(ADC1), HARD | 3 << 9);
        CHECK(get(ADC_ISR(ADC1)) & JQOVF);
        set_bits(ADC_CR(ADC1), JADSTART);
        set_bits(CR1(TIM1), CEN);
        run_for(40 * NH_US);
        CHECK(get(ADC_JSQR(ADC1)) == (HARD | 2 << 9));
        run_for(50 * NH_US);
        set(ADC_ISR(ADC1), JEOS);
        CHECK(get(ADC_JSQR(ADC1)) == (mode ? 0 : HARD | 2 << 9));
        run_for(50 * NH_US);
        CHECK(!(get(ADC_ISR(ADC1)) & JEOS) == (mode == 1));
        set(ADC_JSQR(ADC1), HARD | 4 << 9);
        CHECK(get(ADC_JSQR(ADC1)) == (HARD | 4 << 9));
        rig_end();
    }
}

/* 21.4.28 */
TEST(watchdogs) {
    start();
    set(ADC_TR(ADC1, 1), 3000u << 16 | 1000);
    set(ADC_TR(ADC1, 2), 0x80u << 16 | 0x40);
    set(ADC_AWD2CR(ADC1), 1 << 3);
    set(ADC_CFGR(ADC1), JQDIS | 2 << 26 | 1 << 22 | 1 << 23);
    static const struct {
        uint32_t code;
        bool first, second;
    } of[] = {{999, true, true},   {1000, false, true}, {1040, false, false}, {2063, false, false},
              {2064, false, true}, {3000, false, true}, {3001, true, true}};
    for (size_t i = 0; i < sizeof of / sizeof *of; i++)
        for (uint32_t channel = 2; channel < 4; channel++) {
            bench_volts(b, channel == 2 ? PIN_PA1 : PIN_PA2, of[i].code * 3.3 / 4096);
            CHECK(convert(ADC1, channel) == of[i].code);
            uint32_t flags = get(ADC_ISR(ADC1)) & (AWD1 | AWD2);
            CHECK(flags == (channel == 2 ? of[i].first * AWD1 : of[i].second * (uint32_t)AWD2));
            set(ADC_ISR(ADC1), AWD1 | AWD2);
        }
}

/* 21.4.6 to 21.4.10 */
TEST(wrong_order) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB2ENR, BIT(13));
    set(ADC12_CCR, 3 << 16);
    set(ADC_CR(ADC1), ADVREGEN);
    set_bits(ADC_CR(ADC1), ADCAL);
    expect_fault("before its regulator has been on for 20 us");
    rig_start();
    rig_fast();
    set_bits(RCC_AHB2ENR, BIT(13));
    set(ADC12_CCR, 1 << 16);
    set(ADC_CR(ADC1), ADVREGEN);
    run_for(20 * NH_US);
    set_bits(ADC_CR(ADC1), ADCAL);
    expect_fault("runs at 170.00 MHz");
    CHECK(wait_bits(ADC_CR(ADC1), ADCAL, 0, 10 * NH_US));
    set_bits(ADC_CR(ADC1), ADEN);
    expect_fault("less than four clocks after its calibration");
    CHECK(!(get(ADC_CR(ADC1)) & ADEN));
    set_bits(ADC_CR(ADC1), ADSTART);
    expect_fault("before ADRDY");
    set(ADC12_CCR, 3 << 16 | 7);
    expect_fault("two converters that take turns");
}

/* DS table 62: after calibration there remain offset, gain error and noise. */
/* RM 21.4.29. The largest results are those of table 175, for a code of 0xfff. */
TEST(oversampling) {
    static const uint32_t most[8][9] = {
        {0x1ffe, 0x0fff, 0x0800, 0x0400, 0x0200, 0x0100, 0x0080, 0x0040, 0x0020},
        {0x3ffc, 0x1ffe, 0x0fff, 0x0800, 0x0400, 0x0200, 0x0100, 0x0080, 0x0040},
        {0x7ff8, 0x3ffc, 0x1ffe, 0x0fff, 0x0800, 0x0400, 0x0200, 0x0100, 0x0080},
        {0xfff0, 0x7ff8, 0x3ffc, 0x1ffe, 0x0fff, 0x0800, 0x0400, 0x0200, 0x0100},
        {0xffe0, 0xfff0, 0x7ff8, 0x3ffc, 0x1ffe, 0x0fff, 0x0800, 0x0400, 0x0200},
        {0xffc0, 0xffe0, 0xfff0, 0x7ff8, 0x3ffc, 0x1ffe, 0x0fff, 0x0800, 0x0400},
        {0xff80, 0xffc0, 0xffe0, 0xfff0, 0x7ff8, 0x3ffc, 0x1ffe, 0x0fff, 0x0800},
        {0xff00, 0xff80, 0xffc0, 0xffe0, 0xfff0, 0x7ff8, 0x3ffc, 0x1ffe, 0x0fff},
    };
    enum { ROVSE = 1, JOVSE = 2, TROVS = 1 << 9, ROVSM = 1 << 10 };
    start();
    bench_volts(b, PIN_PA1, 3.3);
    set(ADC_SQR(ADC1, 1), 2 << 6);
    set(ADC_IER(ADC1), EOC);
    enable(18);
    for (uint32_t n = 0; n < 8; n++)
        for (uint32_t m = 0; m < 9; m++) {
            set(ADC_CFGR2(ADC1), ROVSE | n << 2 | m << 5);
            nh_time from = bench_now(b);
            set_bits(ADC_CR(ADC1), ADSTART);
            while (entered() != 18)
                run_for(NH_NS);
            CHECK_NEAR((double)(bench_now(b) - from), (2 + 15 * (2u << n)) * CLOCK, 7e3);
            CHECK(get(ADC_DR(ADC1)) == most[n][m]);
            set(ADC_ISR(ADC1), EOS | EOSMP);
            leave();
        }
    set(ADC_IER(ADC1), 0);
    /* Four conversions, a trigger for each: 1, 2, 3 and 2 volts */
    set(ADC_CFGR2(ADC1), ROVSE | ROVSM | TROVS | 1 << 2);
    uint32_t sum = 0;
    for (int i = 0; i < 4; i++) {
        double volts = i == 3 ? 2 : 1 + i;
        CHECK(!(get(ADC_ISR(ADC1)) & EOC));
        bench_volts(b, PIN_PA1, volts);
        sum += code_of(volts);
        set_bits(ADC_CR(ADC1), ADSTART);
        CHECK(wait_bits(ADC_CR(ADC1), ADSTART, 0, 2 * NH_US));
    }
    CHECK((get(ADC_ISR(ADC1)) & EOC) && get(ADC_DR(ADC1)) == sum);
    /* Figure 133: an injected group comes after five of eight, which go on afterwards or begin anew. */
    uint32_t low = code_of(1), high = code_of(2);
    set(ADC_JSQR(ADC1), 3 << 9);
    bench_volts(b, PIN_PA2, 3);
    for (uint32_t anew = 0; anew < 2; anew++) {
        set(ADC_CFGR2(ADC1), ROVSE | 2 << 2 | (anew ? ROVSM : 0));
        bench_volts(b, PIN_PA1, 1);
        set_bits(ADC_CR(ADC1), ADSTART);
        run_for((nh_time)((2 + 5 * 15 + 1) * CLOCK));
        set_bits(ADC_CR(ADC1), JADSTART);
        bench_volts(b, PIN_PA1, 2);
        CHECK(wait_bits(ADC_ISR(ADC1), JEOC, JEOC, 2 * NH_US) && !(get(ADC_ISR(ADC1)) & EOC));
        CHECK(get(ADC_JDR(ADC1, 1)) == code_of(3));
        CHECK(wait_bits(ADC_ISR(ADC1), EOC, EOC, 10 * NH_US));
        CHECK(get(ADC_DR(ADC1)) == (anew ? 8 * high : 5 * low + 3 * high));
        set(ADC_ISR(ADC1), JEOC | JEOS | EOS | EOSMP);
    }
    /* Injected ones only: 16 of them, four bits off */
    set(ADC_CFGR2(ADC1), JOVSE | 3 << 2 | 4 << 5);
    set_bits(ADC_CR(ADC1), JADSTART);
    CHECK(wait_bits(ADC_ISR(ADC1), JEOC, JEOC, 10 * NH_US) && get(ADC_JDR(ADC1, 1)) == code_of(3));
    no_fault();
    set(ADC_CFGR2(ADC1), ROVSE | TROVS);
    expect_fault("table 176");
    set(ADC_CFGR2(ADC1), ROVSE | 9 << 5);
    expect_fault("more than 8 bits");
}

static void pair(uint32_t ccr) {
    set(ADC_CR(ADC1), get(ADC_CR(ADC1)) | ADDIS);
    set(ADC_CR(ADC2), get(ADC_CR(ADC2)) | ADDIS);
    set(ADC12_CCR, 3 << 16 | ccr);
    for (uint32_t adc = ADC1; adc <= ADC2; adc += ADC2 - ADC1) {
        set(ADC_ISR(adc), 0x7ff);
        set_bits(ADC_CR(adc), ADEN);
        CHECK(wait_bits(ADC_ISR(adc), ADRDY, ADRDY, 10 * NH_US));
    }
}

/* RM 21.4.30, regular simultaneous mode: what the common register and one channel of the DMA say */
TEST(simultaneous) {
    start();
    static const int pins[2][2] = {{PIN_PA0, PIN_PA1}, {PIN_PA6, PIN_PA7}};
    static const double volts[2][2] = {{0.4, 1.1}, {1.9, 2.8}};
    for (int i = 0; i < 4; i++)
        bench_volts(b, pins[i / 2][i % 2], volts[i / 2][i % 2]);
    pair(6);
    set(ADC_SQR(ADC1, 1), 1 | 1 << 6 | 2 << 12);
    set(ADC_SQR(ADC2, 1), 1 | 3 << 6 | 4 << 12);
    set_bits(ADC_CR(ADC1), ADSTART);
    CHECK(get(ADC_CR(ADC1)) & get(ADC_CR(ADC2)) & ADSTART);
    run_for((nh_time)(17.5 * CLOCK));
    CHECK((get(ADC12_CSR) & (EOC << 16 | EOC)) == (EOC << 16 | EOC));
    CHECK(get(ADC12_CDR) == (code_of(1.9) << 16 | code_of(0.4)));
    CHECK(!(get(ADC12_CSR) & (EOC << 16 | EOC)));
    run_for((nh_time)(15 * CLOCK));
    CHECK(get(ADC12_CDR) == (code_of(2.8) << 16 | code_of(1.1)));
    CHECK(!((get(ADC_CR(ADC1)) | get(ADC_CR(ADC2))) & ADSTART));
    /* The slave goes on and on because its master does. */
    for (uint32_t bytes = 0; bytes < 2; bytes++) {
        set(ADC12_CCR, 3 << 16 | 6 | BIT(13) | (2 + bytes) << 14);
        set(ADC_CFGR(ADC1), JQDIS | CONT | (bytes ? 2 << 3 : 0));
        set(ADC_CFGR(ADC2), JQDIS | (bytes ? 2 << 3 : 0));
        CHECK(get(ADC_CFGR(ADC2)) & CONT);
        set(DMAMUX(0), 5);
        set(CCR_(DMA1, 1), 0);
        set(CPAR(DMA1, 1), ADC12_CDR);
        set(CMAR(DMA1, 1), 0x20000100);
        set(CNDTR(DMA1, 1), 2);
        set(CCR_(DMA1, 1), (bytes ? 1 << 8 | 1 << 10 : 2 << 8 | 2 << 10) | 1 << 7 | 1 << 5 | 1);
        set_bits(ADC_CR(ADC1), ADSTART);
        run_for(100 * NH_US);
        for (uint32_t i = 0; i < 2; i++) {
            uint32_t master = code_of(volts[0][i]), slave = code_of(volts[1][i]);
            CHECK(bytes ? get16(0x20000100 + 2 * i) == (slave >> 4 << 8 | master >> 4)
                        : get(0x20000100 + 4 * i) == (slave << 16 | master));
        }
        CHECK(!(get(ADC12_CSR) & (OVR << 16 | OVR)));
        set_bits(ADC_CR(ADC2), ADSTP);
        CHECK(get(ADC_CR(ADC1)) & get(ADC_CR(ADC2)) & ADSTART);
        set_bits(ADC_CR(ADC1), ADSTP);
        CHECK(!((get(ADC_CR(ADC1)) | get(ADC_CR(ADC2))) & ADSTART));
    }
    no_fault();
    /* An injected conversion of the slave alone lets both begin again, and together. */
    set(ADC12_CCR, 3 << 16 | 6);
    for (uint32_t adc = ADC1; adc <= ADC2; adc += ADC2 - ADC1) {
        set(ADC_CFGR(adc), JQDIS);
        set(ADC_SQR(adc, 1), (adc == ADC1 ? 2 : 3) << 6);
        set(ADC_SMPR(adc, 1), 5 << 6 | 5 << 9);
        set(ADC_ISR(adc), 0x7ff);
    }
    set(ADC_SMPR(ADC2, 13), 1 << 9);
    set(ADC_JSQR(ADC2), 13 << 9);
    bench_volts(b, PIN_PA5, 0.7);
    set_bits(ADC_CR(ADC1), ADSTART);
    run_for(2 * NH_US); /* of 2.5 */
    set_bits(ADC_CR(ADC2), JADSTART);
    run_for((nh_time)((3 + 19 + 92.5 + 12) * CLOCK));
    CHECK(!(get(ADC12_CSR) & (EOC << 16 | EOC)) && get(ADC_JDR(ADC2, 1)) == code_of(0.7));
    run_for(CLOCK);
    CHECK((get(ADC12_CSR) & (EOC << 16 | EOC)) == (EOC << 16 | EOC));
    CHECK(get(ADC12_CDR) == (code_of(1.9) << 16 | code_of(1.1)));
    no_fault();
    set(ADC_SQR(ADC2, 1), 2 << 6);
    set(ADC_SQR(ADC1, 1), 1 << 6);
    set_bits(ADC_CR(ADC2), ADSTART);
    expect_fault("its master ADC1 starts both");
}

/* RM 21.4.30, injected simultaneous mode: a trigger of the master samples two currents at one moment. */
TEST(injected_together) {
    start();
    pair(5);
    bench_volts(b, PIN_PA1, 1);
    bench_volts(b, PIN_PA6, 2);
    set(ADC_JSQR(ADC1), 0 << 2 | 1 << 7 | 2 << 9);
    set(ADC_JSQR(ADC2), 3 << 9);
    set_bits(ADC_CR(ADC1), JADSTART);
    CHECK(get(ADC_CR(ADC2)) & JADSTART);
    set(CR2(TIM1), 2 << 4); /* the update as TRGO */
    set(ARR(TIM1), 1699);
    set(CR1(TIM1), 1);
    for (int i = 0; i < 3; i++) {
        CHECK(wait_bits(ADC12_CSR, JEOS, JEOS, 20 * NH_US));
        CHECK(get(ADC12_CSR) & JEOS << 16);
        CHECK(get(ADC_JDR(ADC1, 1)) == code_of(1) && get(ADC_JDR(ADC2, 1)) == code_of(2));
        set(ADC_ISR(ADC1), JEOC | JEOS);
        set(ADC_ISR(ADC2), JEOC | JEOS);
    }
    /* Regular ones are not touched by the mode. */
    CHECK(convert(ADC2, 3) == code_of(2) && !(get(ADC_ISR(ADC1)) & EOC));
    set_bits(ADC_CR(ADC1), JADSTP);
    CHECK(!((get(ADC_CR(ADC1)) | get(ADC_CR(ADC2))) & JADSTART));
    no_fault();
    get(ADC12_CDR);
    set(ADC_JSQR(ADC2), 2 << 9);
    set(ADC12_CCR, 3 << 16);
    expect_fault("changes while a converter is on");
}

TEST(errors_of_a_piece) {
    start();
    bench_stimulus(b, STIM_ADC_OFFSET, 4);
    bench_stimulus(b, STIM_ADC_GAIN, 6);
    static const double volts[] = {0.3, 1.65, 3.0};
    for (int i = 0; i < 3; i++) {
        bench_volts(b, PIN_PA1, volts[i]);
        bench_volts(b, PIN_PA6, volts[i]);
        double ratio = volts[i] / 3.3, off = 4 + 6 * ratio;
        CHECK(convert(ADC1, 2) == (uint32_t)floor(ratio * 4096 + off + 0.5));
        CHECK(convert(ADC2, 3) == (uint32_t)floor(ratio * 4096 - off + 0.5));
    }
    bench_stimulus(b, STIM_ADC_OFFSET, 0);
    bench_stimulus(b, STIM_ADC_GAIN, 0);
    bench_stimulus(b, STIM_ADC_NOISE, 0.59);
    double sum[2] = {0}, squares[2] = {0}, both = 0;
    enum { TIMES = 4000 };
    for (int i = 0; i < TIMES; i++) {
        double x[2] = {convert(ADC1, 2) - 3 / 3.3 * 4096, convert(ADC2, 3) - 3 / 3.3 * 4096};
        for (int k = 0; k < 2; k++)
            sum[k] += x[k] / TIMES, squares[k] += x[k] * x[k] / TIMES;
        both += x[0] * x[1] / TIMES;
    }
    /* A full sine against this scatter has the SNR of the table. */
    for (int k = 0; k < 2; k++) {
        double deviation = sqrt(squares[k] - sum[k] * sum[k]);
        CHECK_NEAR(sum[k], 0, 0.05);
        CHECK_NEAR(20 * log10(4096 / sqrt(8) / deviation), 66.9, 0.3);
    }
    CHECK_NEAR(both, 0, 0.03);
}

/* What a chip with this number reads from a constant voltage, if it begins so much later. */
static void noise_of(uint64_t which, nh_time later, uint32_t *codes, int count) {
    rig_new();
    bench_param(b, PARAM_HSE, 0);
    bench_which(b, which);
    rig_on();
    run_for(later);
    adcs_on();
    bench_volts(b, PIN_PA1, 1.65);
    bench_volts(b, PIN_PA6, 1.65);
    bench_stimulus(b, STIM_ADC_OFFSET, 0);
    bench_stimulus(b, STIM_ADC_GAIN, 0);
    bench_stimulus(b, STIM_ADC_NOISE, 0.59);
    for (int i = 0; i < count; i++)
        codes[i] = i & 1 ? convert(ADC2, 3) : convert(ADC1, 2);
}

/* Two chips on one bus do not err together, and a chip errs in the same way whenever it is switched on. */
TEST(noise_of_a_piece) {
    enum { TIMES = 400 };
    uint32_t one[TIMES], late[TIMES], other[TIMES];
    noise_of(1, 0, one, TIMES);
    noise_of(1, 27 * NH_US, late, TIMES);
    noise_of(2, 0, other, TIMES);
    int same = 0, pair = 0;
    for (int i = 0; i < TIMES; i++) {
        CHECK(one[i] == late[i]);
        same += one[i] == other[i];
        pair += i % 2 && one[i] == one[i - 1];
    }
    /* With 0.59 steps two that have nothing in common agree in some 45 of 100. */
    CHECK(same < TIMES * 6 / 10);
    CHECK(pair < TIMES / 2 * 6 / 10);
}

int main(void) {
    RUN(noise_of_a_piece);
    RUN(voltages);
    RUN(inner_channels);
    RUN(differential);
    RUN(times);
    RUN(too_short);
    RUN(scan_with_dma);
    RUN(overrun);
    RUN(discontinuous);
    RUN(triggered_by_the_timer);
    RUN(injected_go_first);
    RUN(queue);
    RUN(watchdogs);
    RUN(wrong_order);
    RUN(oversampling);
    RUN(simultaneous);
    RUN(injected_together);
    RUN(errors_of_a_piece);
    return verdict();
}
