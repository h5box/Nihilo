/* adc.c - the converter: values, times, groups, triggers. RM chapter 9, DS section 3.3.16. */
#include "rig.h"

#include <math.h>
#include <stdio.h>

enum { AWD = 1, EOC = 2, JEOC = 4, JSTRT = 8, STRT = 16 };
enum { EOCIE = 1 << 5, AWDIE = 1 << 6, JEOCIE = 1 << 7, SCAN = 1 << 8, AWDSGL = 1 << 9, JAUTO = 1 << 10 };
enum { DISCEN = 1 << 11, JDISCEN = 1 << 12, JAWDEN = 1 << 22, AWDEN = 1 << 23, CALVOL = 1 << 25 };
enum { ADON = 1, CONT = 2, CAL = 4, RSTCAL = 8, ALIGN = 1 << 11, JEXTTRIG = 1 << 15, EXTTRIG = 1 << 20 };
enum { JSWSTART = 1 << 21, SWSTART = 1 << 22 };
#define ON (ADON | EXTTRIG | 7 << 17 | JEXTTRIG | 7 << 12) /* starts by software */
#define CYCLE (125 * NH_NS)                                /* of HCLK after a reset */
#define ADCPRE(code) (2 << 4 | (code) << 11)               /* for RCC_CFGR0; HCLK stays at 8 MHz */

/* RM table 7-1 */
static const int pins[] = {PIN_PA2, PIN_PA1, PIN_PC4, PIN_PD2, PIN_PD3, PIN_PD5, PIN_PD6, PIN_PD4};

/* The converter at 4 MHz, calibrated, all its pins analog */
static void start(void) {
    rig_play(0);
    set(RCC_APB2PCENR, ON_APB2);
    set(RCC_APB1PCENR, ON_TIM2);
    set(PORT_A + CFGLR, 0x44444004);
    set(PORT_C + CFGLR, 0x44404444);
    set(PORT_D + CFGLR, 0x40000044);
    set(ADC_CTLR1, CALVOL);
    set(ADC_CTLR2, ADON);
    run_for(10 * NH_US);
    set(ADC_CTLR2, ADON | RSTCAL);
    for (int i = 0; get(ADC_CTLR2) & RSTCAL; i++, run_for(NH_US))
        CHECK(i < 100);
    set(ADC_CTLR2, ADON | CAL);
    for (int i = 0; get(ADC_CTLR2) & CAL; i++, run_for(NH_US))
        CHECK(i < 100);
    set(ADC_CTLR2, ON);
}

/* Cycles until one of the flags appears */
static uint32_t until(uint32_t flag) {
    nh_time begin = bench_now(b);
    while (!(get(ADC_STATR) & flag)) {
        CHECK(bench_now(b) - begin < 10 * NH_MS);
        run_for(CYCLE);
    }
    return (uint32_t)((bench_now(b) - begin) / CYCLE);
}

/* One conversion of one channel */
static int convert(uint32_t channel) {
    set(ADC_RSQR3, channel);
    set(ADC_CTLR2, ON | SWSTART);
    until(EOC);
    return (int)get(ADC_RDATAR);
}

/* RM 9.2.2: sampling time and 11 clocks. All sampling times, all dividers of RM 3.4.2 that
 * leave the converter at 1 MHz or more */
TEST(conversion_time) {
    static const uint32_t sampling[] = {3, 9, 15, 30, 43, 57, 73, 241};
    static const struct {
        uint32_t adcpre, by;
    } clocks[] = {{0x00, 2}, {0x08, 4}, {0x10, 6}, {0x18, 8}, {0x04, 4}, {0x05, 8}, {0x0c, 8}};
    start();
    for (int c = 0; c < 7; c++) {
        set(RCC_CFGR0, ADCPRE(clocks[c].adcpre));
        for (uint32_t s = 0; s < 8; s++) {
            set(ADC_SAMPTR2, s << 9);
            set(ADC_RSQR3, 3);
            set(ADC_CTLR2, ON | SWSTART);
            CHECK(get(ADC_STATR) == STRT && !(get(ADC_CTLR2) & SWSTART));
            CHECK(until(EOC) == (sampling[s] + 11) * clocks[c].by);
            set(ADC_STATR, 0);
        }
    }
}

/* A step is 1/1024 of the supply; every channel of its own */
TEST(values) {
    static const double supplies[] = {3.3, 2.8, 5};
    start();
    set(RCC_CFGR0, ADCPRE(0x08)); /* 2 MHz do for every supply */
    for (int s = 0; s < 3; s++) {
        bench_volts(b, PIN_VDD, supplies[s]);
        for (uint32_t channel = 0; channel < 8; channel++)
            for (int i = 0; i <= 32; i++) {
                for (int other = 0; other < 8; other++)
                    bench_volts(b, pins[other], 0.1 * other);
                double volts = supplies[s] * i / 32.0 * 0.9973;
                bench_volts(b, pins[channel], volts);
                CHECK_NEAR(convert(channel), fmin(volts / supplies[s] * 1024, 1023), 0.5001);
            }
        /* RM 9.2.2 and 9.3.2: the reference and parts of the supply */
        CHECK_NEAR(convert(8), 1.2 / supplies[s] * 1024, 0.5001);
        CHECK(convert(9) == 512);
        set(ADC_CTLR1, 2 << 25);
        CHECK(convert(9) == 768);
        set(ADC_CTLR1, CALVOL);
    }
    bench_stimulus(b, STIM_REFERENCE, 1.17);
    CHECK_NEAR(convert(8), 1.17 / 5 * 1024, 0.5001);
    set(ADC_CTLR2, ON | ALIGN);
    set(ADC_RSQR3, 9);
    set(ADC_CTLR2, ON | ALIGN | SWSTART);
    until(EOC);
    CHECK(get(ADC_RDATAR) == 512 << 6); /* RM table 9-1 */
}

/* The input counts at the end of the sampling time. */
TEST(sample_and_hold) {
    start();
    set(ADC_SAMPTR2, 1); /* channel 0: 9 clocks of 2 cycles */
    bench_volts(b, PIN_PA2, 1);
    set(ADC_RSQR3, 0);
    set(ADC_CTLR2, ON | SWSTART);
    run_for(17 * CYCLE);
    bench_volts(b, PIN_PA2, 2);
    run_for(2 * CYCLE);
    bench_volts(b, PIN_PA2, 3);
    until(EOC);
    CHECK_NEAR(get(ADC_RDATAR), 2 / 3.3 * 1024, 0.5001);
}

/* RM 9.2.2; an uncalibrated converter is off by more than DS table 3-24 allows a calibrated one. */
TEST(calibration) {
    rig_play(0);
    set(RCC_APB2PCENR, ON_APB2);
    set(PORT_A + CFGLR, 0x44444004);
    bench_volts(b, PIN_PA2, 1.65);
    set(ADC_CTLR2, ADON);
    run_for(10 * NH_US);
    set(ADC_CTLR2, ON);
    CHECK(convert(0) - 512 > 6);
    set(ADC_CTLR2, ON | CAL);
    CHECK(get(ADC_CTLR2) & CAL);
    run_for(NH_MS);
    CHECK(!(get(ADC_CTLR2) & CAL));
    CHECK(get(ADC_RDATAR) != 512); /* the code of the calibration */
    CHECK(convert(0) == 512);
    set(ADC_CTLR2, ON | RSTCAL);
    run_for(NH_MS);
    CHECK(!(get(ADC_CTLR2) & RSTCAL) && convert(0) != 512);
    set(ADC_CTLR2, ON | CAL);
    set(ADC_CTLR2, ON | SWSTART);
    fault("while the ADC is calibrated");
}

/* RM 9.3.2: the voltage it is done at has two valid codes. Who writes the rest of ADC_CTLR1 easily
 * loses the one that is there after a reset. */
TEST(calibration_voltage) {
    for (uint32_t code = 0; code < 4; code++) {
        start();
        bench_volts(b, PIN_PA2, 1.65);
        set(ADC_CTLR2, ON | RSTCAL);
        run_for(NH_MS);
        set(ADC_CTLR1, code << 25);
        set(ADC_CTLR2, ON | CAL);
        if (code == 0 || code == 3)
            fault("invalid CALVOL");
        run_for(NH_MS);
        CHECK(!(get(ADC_CTLR2) & CAL));
        CHECK((convert(0) == 512) == (code == 1 || code == 2));
        rig_end();
    }
}

/* RM 9.2.2: ADON has to be set for two clocks of the ADC, not for the 7 us that a conversion needs.
 * WCH's examples calibrate this way. */
TEST(calibration_right_after_switching_on) {
    for (int wait = 0; wait <= 16; wait += 8) { /* cycles; the clock of the ADC is 8 of them */
        rig_play(0);
        set(RCC_APB2PCENR, ON_APB2);
        set(RCC_CFGR0, ADCPRE(0x18));
        set(PORT_A + CFGLR, 0x44444004);
        bench_volts(b, PIN_PA2, 1.65);
        set(ADC_CTLR2, ADON);
        run_for((nh_time)wait * CYCLE);
        set(ADC_CTLR2, ON | CAL);
        if (wait < 16) {
            fault("less than two of its clocks after ADON");
            continue;
        }
        run_for(NH_MS);
        CHECK(convert(0) == 512);
    }
}

/* RM 9.2.2 and 9.3.3: the first write of ADON switches on, the next one starts, but only if
 * nothing else changes. */
TEST(adon) {
    start();
    set(ADC_CTLR2, 0);
    set(ADC_RSQR3, 9);
    set(ADC_CTLR2, ADON);
    run_for(100 * NH_US);
    CHECK(get(ADC_STATR) == 0);
    set(ADC_CTLR2, ADON | ALIGN);
    run_for(100 * NH_US);
    CHECK(get(ADC_STATR) == 0);
    set(ADC_CTLR2, ADON | ALIGN);
    CHECK(until(EOC) == 28 && get(ADC_RDATAR) == 512 << 6);
    /* Without EXTTRIG or with another source SWSTART does nothing. */
    set(ADC_STATR, 0);
    set(ADC_CTLR2, ADON | SWSTART);
    run_for(100 * NH_US);
    CHECK(get(ADC_STATR) == 0);
    /* Switched off in the middle, the conversion is gone. */
    set(ADC_CTLR2, ON);
    set(ADC_CTLR2, ON | SWSTART);
    run_for(10 * CYCLE);
    set(ADC_CTLR2, 0);
    set(ADC_STATR, 0);
    run_for(NH_MS);
    CHECK(get(ADC_STATR) == 0);
}

/* ---------------------------------------------------------------- groups */

/* Channel n has 0.2 + 0.3 n volts. */
static void fill(void) {
    for (int i = 0; i < 8; i++)
        bench_volts(b, pins[i], 0.2 + 0.3 * i);
}
static int code_of(int channel) {
    return (int)lround((0.2 + 0.3 * channel) / 3.3 * 1024);
}
static uint32_t injected(int n) {
    return get(ADC_IDATAR1 + 4 * (uint32_t)n);
}

/* Channels 3, 1, 7, 5 as a scanned regular group; every one is read as it comes. */
TEST(scan) {
    start();
    fill();
    static const int order[] = {3, 1, 7, 5};
    set(ADC_CTLR1, SCAN);
    set(ADC_RSQR1, 3 << 20);
    set(ADC_RSQR3, 3 | 1 << 5 | 7 << 10 | 5 << 15);
    set(ADC_SAMPTR2, 1 << 21); /* channel 7: 9 clocks */
    set(ADC_CTLR2, ON | SWSTART);
    for (int i = 0; i < 4; i++) {
        run_for((order[i] == 7 ? 39 : 27) * CYCLE);
        if (i)
            CHECK((int)get(ADC_RDATAR) == code_of(order[i - 1]));
        CHECK(!(get(ADC_STATR) & EOC));
        run_for(CYCLE);
    }
    CHECK(get(ADC_STATR) == (STRT | EOC) && (int)get(ADC_RDATAR) == code_of(5));
    run_for(NH_MS);
    CHECK(get(ADC_STATR) == STRT); /* once only, and the read has cleared EOC */
    /* The places 7 to 16 are in the other registers. */
    set(ADC_RSQR1, 15 << 20 | 6 << 15);
    set(ADC_CTLR2, ON | SWSTART);
    CHECK(until(EOC) >= 16 * 28 && (int)get(ADC_RDATAR) == code_of(6));
}

/* RM 9.3.12 and table 9-1: which channels, and what is subtracted */
TEST(injected_group) {
    start();
    fill();
    set(ADC_CTLR1, SCAN);
    set(ADC_IOFR1, 100);
    set(ADC_IOFR1 + 4, 1000);
    /* The example of the manual: 10 00111 00011 00111 00010 gives 7, 3, 7 */
    set(ADC_ISQR, 2 << 20 | 7 << 15 | 3 << 10 | 7 << 5 | 2);
    set(ADC_CTLR2, ON | JSWSTART);
    CHECK(get(ADC_STATR) == JSTRT);
    CHECK(until(JEOC) == 3 * 28 && get(ADC_STATR) == (JSTRT | JEOC | EOC));
    CHECK((int)injected(0) == code_of(7) - 100 && (int)injected(2) == code_of(7));
    CHECK(injected(1) == ((uint32_t)(code_of(3) - 1000) & 0xffff));
    set(ADC_STATR, 0);
    set(ADC_CTLR2, ON | ALIGN | JSWSTART);
    until(JEOC);
    CHECK((int)injected(0) == (code_of(7) - 100) << 5);
    CHECK(injected(1) == ((uint32_t)(code_of(3) - 1000) << 5 & 0xffff));
}

/* RM 9.2.4: an injected group interrupts a regular conversion, which starts again after it. With
 * 2 cycles per clock there are 2 clocks between the two kinds. */
TEST(injection) {
    start();
    fill();
    set(ADC_ISQR, 4 << 15);
    set(ADC_RSQR3, 6);
    set(ADC_CTLR2, ON | SWSTART);
    run_for(20 * CYCLE);
    set(ADC_CTLR2, ON | JSWSTART);
    CHECK(until(JEOC) == 28 + 4 && (int)injected(0) == code_of(4));
    set(ADC_STATR, 0);
    CHECK(until(EOC) == 28 + 4 && (int)get(ADC_RDATAR) == code_of(6));
    /* The other way round the injected group is not disturbed. */
    set(ADC_STATR, 0);
    set(ADC_CTLR2, ON | JSWSTART);
    run_for(20 * CYCLE);
    set(ADC_CTLR2, ON | SWSTART);
    CHECK(until(JEOC) == 8);
    set(ADC_STATR, 0);
    CHECK(until(EOC) == 28 + 4);
    /* RM 9.3.2, JAUTO: the injected group follows by itself. */
    set(ADC_STATR, 0);
    set(ADC_CTLR1, JAUTO);
    set(ADC_CTLR2, ADON | EXTTRIG | 7 << 17);
    set(ADC_CTLR2, ADON | EXTTRIG | 7 << 17 | SWSTART);
    CHECK(until(EOC) == 28 && !(get(ADC_STATR) & JEOC));
    CHECK(until(JEOC) == 28 + 4);
}

/* RM 9.2.4, the first example of the manual: 1, 3, 2 - 5, 8, 4 - 10, 6; there is no channel 10
 * here, so 7 takes its place. */
TEST(intermittent) {
    start();
    fill();
    static const int last[] = {2, 4, 6, 2};
    set(ADC_CTLR1, DISCEN | 2 << 13);
    set(ADC_RSQR1, 7 << 20);
    set(ADC_RSQR3, 1 | 3 << 5 | 2 << 10 | 5 << 15 | 8 << 20 | 4 << 25);
    set(ADC_RSQR1 + 4, 7 | 6 << 5);
    for (int i = 0; i < 4; i++) {
        set(ADC_CTLR2, ON | SWSTART);
        run_for((i == 2 ? 2 : 3) * 28 * CYCLE);
        CHECK(((get(ADC_STATR) & EOC) != 0) == (i == 2));
        CHECK((int)get(ADC_RDATAR) == code_of(last[i]));
        run_for(NH_MS);
        CHECK(!(get(ADC_STATR) & EOC));
    }
    start();
    fill();
    set(ADC_CTLR1, JDISCEN);
    set(ADC_ISQR, 2 << 20 | 2 << 15 | 3 << 10 | 1 << 5);
    for (int i = 0; i < 3; i++) {
        CHECK(injected(i) == 0);
        set(ADC_CTLR2, ON | JSWSTART);
        run_for(28 * CYCLE);
        CHECK(((get(ADC_STATR) & JEOC) != 0) == (i == 2));
    }
    CHECK((int)injected(0) == code_of(1) && (int)injected(1) == code_of(3) && (int)injected(2) == code_of(2));
    set(ADC_CTLR1, SCAN | JDISCEN);
    set(ADC_CTLR2, ON | JSWSTART);
    fault("SCAN and an intermittent mode are set together, which RM table 9-5 calls no such mode");
}

TEST(continuous) {
    start();
    set(ADC_RSQR3, 9);
    set(ADC_CTLR2, ON | CONT);
    set(ADC_CTLR2, ON | CONT | SWSTART);
    for (int i = 0; i < 5; i++) {
        CHECK(until(EOC) == 28);
        get(ADC_RDATAR);
    }
    set(ADC_CTLR2, ON);
    until(EOC);
    get(ADC_RDATAR);
    run_for(NH_MS);
    CHECK(!(get(ADC_STATR) & EOC));
}

/* RM 9.2.2, the note about ADC_RSQRx */
TEST(sequence_changes) {
    start();
    fill();
    set(ADC_RSQR3, 1);
    set(ADC_CTLR2, ON | SWSTART);
    run_for(20 * CYCLE);
    set(ADC_RSQR3, 2);
    CHECK(until(EOC) == 28 && (int)get(ADC_RDATAR) == code_of(2));
}

/* ------------------------------------------------------ watchdog, triggers */

/* RM table 9-6 */
TEST(analog_watchdog) {
    static const uint32_t groups[] = {0, JAWDEN, AWDEN, AWDEN | JAWDEN};
    start();
    enable(V_ADC);
    fill();
    set(ADC_WDHTR, (uint32_t)code_of(5));
    set(ADC_WDLTR, (uint32_t)code_of(2));
    for (int single = 0; single < 2; single++)
        for (int g = 0; g < 4; g++)
            for (uint32_t channel = 0; channel < 8; channel++) {
                set(ADC_CTLR1, groups[g] | (single ? AWDSGL | 6 : 0));
                set(ADC_RSQR3, channel);
                set(ADC_ISQR, channel << 15);
                for (int group = 0; group < 2; group++) {
                    set(ADC_STATR, 0);
                    set(ADC_CTLR2, ON | (group ? JSWSTART : SWSTART));
                    until(group ? JEOC : EOC);
                    bool outside = channel < 2 || channel > 5, on = groups[g] & (group ? JAWDEN : AWDEN);
                    CHECK(((get(ADC_STATR) & AWD) != 0) == (outside && on && (!single || channel == 6)));
                }
            }
    /* RM 9.3.2, AWDIE: the interrupt ends a scan. */
    set(ADC_STATR, 0);
    set(ADC_CTLR1, SCAN | AWDEN | AWDIE);
    set(ADC_RSQR1, 3 << 20);
    set(ADC_RSQR3, 3 | 6 << 5 | 4 << 10 | 5 << 15);
    set(ADC_CTLR2, ON | SWSTART);
    run_for(28 * CYCLE);
    CHECK(entered() < 0);
    run_for(28 * CYCLE);
    CHECK(entered() == V_ADC);
    run_for(NH_MS);
    CHECK(!(get(ADC_STATR) & EOC) && (int)get(ADC_RDATAR) == code_of(6));
    set(ADC_STATR, 0);
    mret();
    CHECK(entered() < 0);
}

TEST(interrupts) {
    start();
    enable(V_ADC);
    set(ADC_RSQR3, 9);
    set(ADC_ISQR, 9 << 15);
    set(ADC_CTLR1, EOCIE | CALVOL);
    set(ADC_CTLR2, ON | SWSTART);
    CHECK(entered() < 0);
    run_for(28 * CYCLE);
    CHECK(entered() == V_ADC);
    get(ADC_RDATAR);
    mret();
    CHECK(entered() < 0);
    set(ADC_CTLR1, JEOCIE | CALVOL);
    set(ADC_CTLR2, ON | JSWSTART);
    run_for(28 * CYCLE);
    CHECK(entered() == V_ADC);
    set(ADC_STATR, 0);
    mret();
    CHECK(entered() < 0);
}

/* Whether a rising and a falling edge at a pin start the group */
static void edge_starts(int pin, bool starts) {
    set(ADC_STATR, 0);
    bench_wire(b, pin, NH_HIGH);
    run_for(100 * NH_US);
    CHECK((get(ADC_STATR) != 0) == starts);
    set(ADC_STATR, 0);
    bench_wire(b, pin, NH_LOW);
    run_for(100 * NH_US);
    CHECK(get(ADC_STATR) == 0);
}

/* RM tables 9-3 and 9-4; bits 17 and 18 of AFIO_PCFR1 choose between the pins (RM 7.3.2.1). */
TEST(triggers) {
    static const struct {
        uint32_t timer;
        int channel; /* 0: TRGO, here by an update */
    } regular[] = {{TIM1, 0}, {TIM1, 1}, {TIM1, 2}, {TIM2, 0}, {TIM2, 1}, {TIM2, 2}},
      other[] = {{TIM1, 3}, {TIM1, 4}, {TIM2, 3}, {TIM2, 4}};
    for (uint32_t i = 0; i < 10; i++) {
        start();
        bool first = i < 6;
        uint32_t base = first ? regular[i].timer : other[i - 6].timer;
        int channel = first ? regular[i].channel : other[i - 6].channel;
        set(ADC_CTLR2, ADON | (first ? EXTTRIG | i << 17 : JEXTTRIG | (i - 6) << 12));
        set(ADC_RSQR3, 9);
        set(ADC_ISQR, 9 << 15);
        set16(base + ATRLR, 999);
        if (channel)
            set16(base + CH1CVR + 4 * (uint32_t)(channel - 1), 300);
        set16(base + CTLR2, 2 << 4); /* TRGO is the update */
        set16(base + SWEVGR, 1);
        run_for(100 * CYCLE);
        set(ADC_STATR, 0);
        set16(base + CTLR1, 1);
        int before = rig_wakes();
        CHECK(until(EOC) == (uint32_t)(channel ? 300 : 1000) + 28);
        CHECK(rig_wakes() - before <= 4);
        set(ADC_STATR, 0);
        CHECK(until(EOC) == 1000);
        rig_end();
    }
    for (uint32_t map = 0; map < 2; map++) {
        start();
        set(PORT_A + CFGLR, 0x44444444); /* an analog pin has no level */
        set(PORT_D + CFGLR, 0x44444444);
        set(ADC_RSQR3, 9);
        set(ADC_ISQR, 9 << 15);
        set(AFIO_PCFR1, map << 17 | map << 18);
        set(ADC_CTLR2, ADON | EXTTRIG | 6 << 17);
        edge_starts(PIN_PD3, !map);
        edge_starts(PIN_PC2, map);
        edge_starts(PIN_PA2, false);
        set(ADC_CTLR2, ADON | JEXTTRIG | 6 << 12);
        edge_starts(PIN_PA2, map);
        edge_starts(PIN_PD1, !map);
        edge_starts(PIN_PC2, false);
        rig_end();
    }
}

/* ------------------------------------------------------------------ rules */

static void complains(const char *text) {
    set(ADC_CTLR2, ON | SWSTART);
    run_for(100 * NH_US);
    fault(text);
}

/* RM 9.3.15: a delay in clocks of the ADC between an external trigger and one of the groups */
TEST(delay_after_a_trigger) {
    enum { DLYSRC = 1 << 9 };
    static const uint32_t clocks[] = {0, 1, 16, 511};
    for (uint32_t injected = 0; injected < 2; injected++)
        for (uint32_t delayed = 0; delayed < 2; delayed++)
            for (uint32_t i = 0; i < 4; i++) {
                start();
                set(ADC_CTLR2, ADON | (injected ? JEXTTRIG | 2 << 12 : EXTTRIG | 4 << 17)); /* TIM2 */
                set(ADC_RSQR3, 9);
                set(ADC_ISQR, 9 << 15);
                set(ADC_DLYR, clocks[i] | (delayed ? DLYSRC : 0));
                CHECK(get(ADC_DLYR) == (clocks[i] | (delayed ? DLYSRC : 0)));
                set16(TIM2 + ATRLR, 0xffff);
                set16(TIM2 + CH1CVR, 300);
                set16(TIM2 + CH3CVR, 300);
                set16(TIM2 + CTLR1, 1);
                CHECK(until(EOC) == 300 + 28 + (injected == delayed ? 2 * clocks[i] : 0));
                rig_end();
            }
    start();
    set(ADC_DLYR, 511);
    set(ADC_CTLR2, ON | SWSTART);
    CHECK(until(EOC) == 28);
    set(ADC_CTLR2, ADON | EXTTRIG | 4 << 17);
    set16(TIM2 + ATRLR, 99);
    set16(TIM2 + CH1CVR, 50);
    set16(TIM2 + CTLR1, 1);
    run_for(200 * CYCLE);
    fault("triggered again within the delay");
}

TEST(rules) {
    start();
    set(ADC_CTLR2, 0);
    set(ADC_CTLR2, ON);
    run_for(5 * NH_US);
    set(ADC_RSQR3, 9);
    set(ADC_CTLR2, ON | SWSTART);
    fault("starts 5.0 us after ADON");
    run_for(100 * NH_US);
    set(PORT_A + CFGLR, 0x44444044);
    set(ADC_RSQR3, 1);
    complains("PA1 is converted, but it is not an analog input");
    set(ADC_RSQR3, 10);
    complains("converts channel 10, which leads nowhere");
    set(ADC_RSQR3, 9);
    set(ADC_CTLR1, 0);
    complains("converts channel 9, which leads nowhere");
    set(ADC_CTLR1, CALVOL);
    set(RCC_CFGR0, ADCPRE(0x1f)); /* HCLK / 128 */
    complains("the ADC runs at 0.06 MHz");
    run_for(NH_MS);
    set(RCC_CFGR0, ADCPRE(0));
    set(ADC_CTLR2, ON | CONT);
    set(ADC_CTLR1, CALVOL | DISCEN);
    set(ADC_CTLR2, ON | CONT | SWSTART);
    fault("intermittent mode");
    set(ADC_CTLR2, 0);
    set(ADC_CTLR2, ON);
    run_for(100 * NH_US);
    set(ADC_CTLR1, CALVOL | JAUTO);
    complains("JAUTO needs JEXTTRIG off");
    set(ADC_CTLR1, CALVOL);
    set(ADC_CTLR2, ON | SWSTART);
    set(ADC_SAMPTR2, 1);
    fault("ADC_SAMPTR changes while the ADC takes a sample");
    set(RCC_APB2PCENR, 0);
    fault("the clock of the ADC is switched off in the middle");
}

/* DS table 3-23: the converter needs a slower clock at a lower supply. */
TEST(clock_limits) {
    static const struct {
        double volts, most;
    } list[] = {{3.0, 6}, {3.3, 12}, {5, 24}};
    for (int i = 0; i < 3; i++)
        for (uint32_t pre = 0; pre < 4; pre++) {
            start();
            bench_volts(b, PIN_VDD, list[i].volts);
            set(FLASH_ACTLR, 1);
            set(RCC_CTLR, 1 | 16 << 3 | 1 << 24);
            run_for(NH_MS);
            set(RCC_CFGR0, 2 | pre << 14);
            run_for(NH_MS);
            double mhz = 48.0 / (2 * (pre + 1));
            set(ADC_RSQR3, 9);
            set(ADC_CTLR2, ON | SWSTART);
            if (mhz > list[i].most)
                fault("MHz are allowed at");
            rig_end();
        }
}

TEST(wake_ups) {
    start();
    set(ADC_RSQR3, 9);
    int before = rig_wakes();
    run_for(NH_S);
    CHECK(rig_wakes() == before);
    set(ADC_CTLR2, ON | SWSTART);
    run_for(NH_S);
    CHECK(rig_wakes() - before == 2); /* sample and result */
}

int main(void) {
    RUN(conversion_time);
    RUN(values);
    RUN(sample_and_hold);
    RUN(calibration);
    RUN(calibration_voltage);
    RUN(calibration_right_after_switching_on);
    RUN(adon);
    RUN(scan);
    RUN(injected_group);
    RUN(injection);
    RUN(intermittent);
    RUN(continuous);
    RUN(sequence_changes);
    RUN(analog_watchdog);
    RUN(interrupts);
    RUN(triggers);
    RUN(delay_after_a_trigger);
    RUN(rules);
    RUN(clock_limits);
    RUN(wake_ups);
    puts("ok");
}
