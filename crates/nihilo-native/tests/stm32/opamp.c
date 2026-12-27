/* opamp.c - the operational amplifiers in front of the converters. RM chapter 25, DS table 74. */
#include "rig.h"

#define DAC3 0x50001000u
enum { ADCAL = 1u << 31, ADVREGEN = 1 << 28, ADEN = 1, ADSTART = 4, ADRDY = 1, EOC = 4 };
enum { OPAEN = 1, FOLLOWS = 3 << 5, PGA = 2 << 5, OPAINTOEN = 1 << 8 };
#define VP(n) ((uint32_t)(n) << 2)
#define GAIN(code) ((uint32_t)(code) << 14)

/* The converters at 42.5 MHz with 12.5 clocks of sampling, 294 ns */
static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB2ENR, BIT(13) | BIT(18));
    set_bits(RCC_APB2ENR, 1);
    set(ADC12_CCR, 3 << 16);
    for (int i = 0; i < 2; i++) {
        uint32_t adc = i ? ADC2 : ADC1;
        set(ADC_CR(adc), 0);
        set(ADC_CR(adc), ADVREGEN);
        run_for(21 * NH_US);
        set_bits(ADC_CR(adc), ADCAL);
        CHECK(wait_bits(ADC_CR(adc), ADCAL, 0, 10 * NH_US));
        run_for(NH_US);
        set_bits(ADC_CR(adc), ADEN);
        CHECK(wait_bits(ADC_ISR(adc), ADRDY, ADRDY, 10 * NH_US));
        set(ADC_SMPR(adc, 10), 02222222222);
    }
}

static double converted(uint32_t adc, uint32_t channel) {
    set(ADC_SQR(adc, 1), channel << 6);
    set_bits(ADC_CR(adc), ADSTART);
    CHECK(wait_bits(ADC_ISR(adc), EOC, EOC, 20 * NH_US));
    return get(ADC_DR(adc)) * 3.3 / 4096;
}

/* Table 204: from which pin each hears, and which converter hears it */
TEST(gains) {
    start();
    static const struct {
        int amplifier, pin;
        uint32_t select, adc, channel;
    } ways[] = {{1, PIN_PA1, 0, ADC1, 13}, {1, PIN_PA3, 1, ADC1, 13},  {1, PIN_PA7, 2, ADC1, 13},
                {2, PIN_PA7, 0, ADC2, 16}, {2, PIN_PB14, 1, ADC2, 16}, {2, PIN_PB0, 2, ADC2, 16},
                {3, PIN_PB0, 0, ADC2, 18}, {3, PIN_PB13, 1, ADC2, 18}, {3, PIN_PA1, 2, ADC2, 18}};
    for (int i = 0; i < 9; i++) {
        uint32_t at = OPAMP(ways[i].amplifier), on = OPAEN | OPAINTOEN | VP(ways[i].select);
        for (uint32_t code = 0; code < 7; code++) { /* the last one: a follower */
            double gain = code < 6 ? 2 << code : 1, volts = 2.5 / gain;
            set(at, 0);
            set(at, on | (code < 6 ? PGA | GAIN(code) : FOLLOWS));
            bench_volts(b, ways[i].pin, volts);
            run_for(7 * NH_US);
            CHECK_NEAR(converted(ways[i].adc, ways[i].channel), 2.5, 0.001);
        }
        bench_volts(b, ways[i].pin, 0);
    }
    /* The output does not reach its supplies. */
    set(OPAMP(1), OPAEN | OPAINTOEN | PGA | GAIN(3));
    run_for(7 * NH_US);
    CHECK_NEAR(converted(ADC1, 13), 0.1, 0.001);
    bench_volts(b, PIN_PA1, 1);
    CHECK_NEAR(converted(ADC1, 13), 3.2, 0.001);
    /* And DAC3 in front of the first */
    set(DAC3 + 0x3c, 2 << 14 | 3 | 3 << 16);
    set(DAC3, 1);
    run_for(2 * NH_US);
    set(DAC3 + 0x08, 1024);
    set(OPAMP(1), OPAEN | OPAINTOEN | PGA | VP(3));
    CHECK_NEAR(converted(ADC1, 13), 1.65, 0.001);
}

/* A piece at the edge of the datasheet: 3 mV and 1 % */
TEST(errors) {
    start();
    bench_volts(b, PIN_PA1, 0.1);
    bench_volts(b, PIN_PA7, 0.1);
    set(OPAMP(1), OPAEN | OPAINTOEN | PGA | GAIN(3));
    set(OPAMP(2), OPAEN | OPAINTOEN | PGA | GAIN(3));
    run_for(7 * NH_US);
    bench_stimulus(b, STIM_ADC_OFFSET, 4);
    bench_stimulus(b, STIM_ADC_GAIN, 6.6);
    CHECK_NEAR(converted(ADC1, 13), 0.103 * 16 * 1.01, 0.01);
    CHECK_NEAR(converted(ADC2, 16), 0.097 * 16 * 0.99, 0.01);
}

TEST(mistakes) {
    start();
    set(OPAMP(1), OPAEN | OPAINTOEN | PGA);
    converted(ADC1, 13);
    expect_fault("OPAMP1 is converted before it has woken up");
    set(OPAMP(1), 0);
    converted(ADC1, 13);
    expect_fault("OPAEN and OPAINTOEN are not both set");
    set(OPAMP(1), OPAEN | OPAINTOEN | PGA);
    run_for(7 * NH_US);
    set(ADC_SMPR(ADC1, 10), 01111111111); /* 6.5 clocks */
    converted(ADC1, 13);
    expect_fault("needs 200 ns of sampling");
    set(ADC_SMPR(ADC1, 10), 02222222222);
    pin_mode(A, 1, 0);
    converted(ADC1, 13);
    expect_fault("OPAMP1 has PA1 as its input, which is not in analog mode");
    pin_mode(A, 1, 3);
    set(OPAMP(1), OPAEN | OPAINTOEN | PGA | GAIN(6));
    expect_fault("a gain that is not used");
    set(OPAMP(1), OPAEN | PGA); /* what comes out at a pin is a test of its own, stm32_amplifiers.rs */
    expect_fault("write `amplifiers: 1` where the chip is placed");
    set(OPAMP(1), OPAEN | OPAINTOEN);
    expect_fault("a pin at its inverting input and its output inside");
    set(OPAMP(1), OPAEN | OPAINTOEN | PGA | GAIN(8));
    expect_fault("a pin at its inverting input and its output inside");
    set(OPAMP(1), BIT(31));
    set(OPAMP(1), 1);
    expect_fault("OPAMP1 is locked");
}

int main(void) {
    RUN(gains);
    RUN(errors);
    RUN(mistakes);
    return verdict();
}
