/* g474.c - what the STM32G474 has beyond the G431: more converters, timers, channels of the DMA. RM is
 * RM0440. */
#include "rig.h"

#include <math.h>

#define ADC3 0x50000400u
#define ADC4 0x50000500u
#define ADC5 0x50000600u
#define ADC345_CCR 0x50000708u
#define TIM5 0x40000c00u
#define UART5 0x40005000u
#define TIM20 0x40015000u
#define FLASH_KEYR 0x40022008u
#define FLASH_CR 0x40022014u
enum { ADRDY = 1, EOC = 4, JEOC = 32, ADEN = 1, ADSTART = 4, JADSTART = 8 };
enum { CEN = 1, UIF = 1, MOE = 1 << 15, PWM1 = 0x68 };
#define ADVREGEN BIT(28)
#define ADCAL BIT(31)
#define JQDIS BIT(31)

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, 7);
    set_bits(RCC_AHB2ENR, BIT(13) | BIT(14));
    set_bits(RCC_APB1ENR, 0x3f);
    set_bits(RCC_APB2ENR, BIT(11) | BIT(13) | BIT(20));
}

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

static uint32_t code_of(double volts) {
    return (uint32_t)fmin(4095, floor(volts / 3.3 * 4096 + 0.5));
}

static uint32_t convert(uint32_t adc, uint32_t channel) {
    set(ADC_SMPR(adc, channel), 7u << 3 * (channel % 10));
    set(ADC_SQR(adc, 1), channel << 6);
    set_bits(ADC_CR(adc), ADSTART);
    CHECK(wait_bits(ADC_ISR(adc), EOC, EOC, 40 * NH_US));
    return get(ADC_DR(adc));
}

/* DS12288 table 12, column of the additional functions */
TEST(converters) {
    start();
    set(ADC345_CCR, 3 << 16 | 7 << 22);
    adc_on(ADC3);
    adc_on(ADC4);
    adc_on(ADC5);
    static const struct {
        uint32_t adc, channel;
        int pin;
    } inputs[] = {
        {ADC3, 1, PIN_PB1},  {ADC3, 5, PIN_PB13}, {ADC3, 12, PIN_PB0}, {ADC4, 3, PIN_PB12},
        {ADC4, 4, PIN_PB14}, {ADC4, 5, PIN_PB15}, {ADC5, 1, PIN_PA8},  {ADC5, 2, PIN_PA9},
    };
    for (int i = 0; i < 8; i++)
        bench_volts(b, inputs[i].pin, 0.2 + 0.35 * i);
    set(MODER(A), get(MODER(A)) | 0xf0000);
    set(MODER(B), 0xffffffff);
    for (int i = 0; i < 8; i++)
        CHECK(convert(inputs[i].adc, inputs[i].channel) == code_of(0.2 + 0.35 * i));
    /* Figures 86 to 88: the sensor at 25 degrees, a third of VBAT and the reference */
    CHECK_NEAR(convert(ADC5, 4), code_of(0.76 - 0.0125), 1);
    CHECK(convert(ADC3, 17) == code_of(1.1) && convert(ADC5, 17) == code_of(1.1));
    uint32_t reference = convert(ADC3, 18);
    CHECK_NEAR(reference, code_of(1.212), 1);
    CHECK(convert(ADC4, 18) == reference && convert(ADC5, 18) == reference);
    /* RM table 204: the amplifiers that the STM32G431 does not have, and where the third meets ADC3 */
    static const struct {
        int amplifier, pin;
        uint32_t select, adc, channel;
    } ways[] = {{3, PIN_PB0, 0, ADC3, 13}, {4, PIN_PB13, 0, ADC5, 5}, {4, PIN_PB11, 2, ADC5, 5},
                {5, PIN_PB14, 0, ADC5, 3}, {5, PIN_PC3, 2, ADC5, 3},  {6, PIN_PB12, 0, ADC4, 17},
                {6, PIN_PB13, 2, ADC4, 17}};
    set_bits(RCC_AHB2ENR, 7);
    set_bits(RCC_APB2ENR, 1);
    for (int i = 0; i < 7; i++) {
        uint32_t at = OPAMP(ways[i].amplifier);
        set(at, 0);
        set(at, 1 | ways[i].select << 2 | 2 << 5 | 1 << 8 | 1 << 14); /* four times as much */
        bench_volts(b, ways[i].pin, 0.4 + 0.05 * i);
        run_for(7 * NH_US);
        CHECK(convert(ways[i].adc, ways[i].channel) == code_of(1.6 + 0.2 * i));
    }
}

/* RM 7.4.26 and table 100: their own clock, their own interrupts */
TEST(converters_apart) {
    start();
    set(MODER(B), 0xffffffff);
    set(ADC345_CCR, 0);
    set(ADC_CR(ADC3), ADVREGEN);
    run_for(21 * NH_US);
    set_bits(ADC_CR(ADC3), ADCAL);
    expect_fault("neither CKMODE in ADC345_CCR nor ADC345SEL");
    start();
    set(MODER(B), 0xffffffff);
    set(ADC345_CCR, 1 << 18); /* halved */
    set_bits(RCC_CCIPR, 2u << 30);
    set_bits(ADC345_CCR, 2 << 18); /* by 6 */
    static const uint32_t adcs[] = {ADC3, ADC4, ADC5};
    static const uint32_t channels[] = {1, 3, 1};
    static const int irqs[] = {47, 61, 62};
    set(MODER(A), get(MODER(A)) | 0xf0000);
    for (int i = 0; i < 3; i++) {
        adc_on(adcs[i]);
        enable(irqs[i]);
        set(ADC_IER(adcs[i]), EOC);
        set(ADC_SMPR(adcs[i], 0), 3u << 3 * channels[i]);
        set(ADC_SQR(adcs[i], 1), channels[i] << 6);
        nh_time from = bench_now(b);
        set_bits(ADC_CR(adcs[i]), ADSTART);
        while (entered() == NO_HANDLER)
            run_for(100);
        CHECK(entered() == irqs[i]);
        /* 2 clocks until it starts, 24.5 of sampling and 12.5, each 6 of the system: RM 21.4.16 */
        CHECK_NEAR((double)(bench_now(b) - from) / NH_NS, (2 + 24.5 + 12.5) * 6 * 1e3 / 170, 60);
        get(ADC_DR(adcs[i]));
        leave();
    }
}

/* Tables 168 and 169 */
TEST(triggers) {
    start();
    set(MODER(B), 0xffffffff);
    set(ADC345_CCR, 3 << 16);
    adc_on(ADC4);
    set(CR2(TIM20), 2 << 4); /* TRGO at each update */
    set(ARR(TIM20), 1699);
    set(CCMR(TIM20, 1), PWM1 << 8);
    set(CCR(TIM20, 2), 850);
    set(CCER(TIM20), 1 << 4);
    set(BDTR(TIM20), MOE);
    set(ADC_SQR(ADC4, 1), 3 << 6);
    set(ADC_CFGR(ADC4), JQDIS | 1 << 10 | 16 << 5);
    set(ADC_JSQR(ADC4), 4 << 9 | 1 << 7 | 18 << 2);
    set_bits(ADC_CR(ADC4), ADSTART | JADSTART);
    set(CR1(TIM20), CEN);
    int regular = 0, injected = 0;
    for (int i = 0; i < 1000; i++) {
        run_for(100 * NH_NS);
        uint32_t isr = get(ADC_ISR(ADC4));
        if (isr & EOC)
            regular++, get(ADC_DR(ADC4));
        if (isr & JEOC)
            injected++, set(ADC_ISR(ADC4), JEOC);
    }
    CHECK(regular == 9 || regular == 10);
    CHECK(injected == 9 || injected == 10);
    /* Line 2 of EXTI is trigger 5 here. */
    set_bits(ADC_CR(ADC4), 16 | 32);
    run_for(NH_US);
    set(ADC_CFGR(ADC4), JQDIS | 1 << 10 | 5 << 5);
    set(EXTI_RTSR1, 4);
    set(EXTI_EMR1, 4);
    set(MODER(A), get(MODER(A)) & ~0x30u);
    set_bits(ADC_CR(ADC4), ADSTART);
    run_for(5 * NH_US);
    CHECK(!(get(ADC_ISR(ADC4)) & EOC));
    bench_wire(b, PIN_PA2, NH_HIGH);
    run_for(5 * NH_US);
    CHECK(get(ADC_ISR(ADC4)) & EOC);
}

/* TIM5 has 32 bits, TIM20 what TIM1 has; tables 267 and 291 for the chain, table 100 for the interrupts */
TEST(timers) {
    start();
    set(ARR(TIM5), 0xfffffff0);
    set(CNT(TIM5), 0xffffff00);
    set(CR1(TIM5), CEN);
    set(DIER(TIM5), UIF);
    enable(50);
    run_for(NH_US);
    CHECK(get(CNT(TIM5)) > 0xffffff00 && entered() == NO_HANDLER);
    run_for(NH_US);
    CHECK(entered() == 50);
    set(SR(TIM5), 0);
    leave();

    pin_function(B, 2, 3);
    set(ARR(TIM20), 169);
    set(CCMR(TIM20, 1), PWM1);
    set(CCR(TIM20, 1), 51);
    set(CCER(TIM20), 1);
    set(BDTR(TIM20), MOE);
    set(EGR(TIM20), 1);
    set(SR(TIM20), 0);
    set(DIER(TIM20), UIF);
    enable(78);
    set(CR2(TIM5), 1 << 4);        /* it tells when it is on, */
    set(SMCR(TIM20), 1 << 20 | 6); /* and TIM20 starts with it: input 4 */
    set(CR2(TIM20), 2 << 4);
    set(SMCR(TIM3), 1 << 20 | 5 << 4 | 7); /* TIM3 counts its updates: input 9 */
    set(CR1(TIM3), CEN);
    set(CR1(TIM5), 0);
    CHECK(!(get(CR1(TIM20)) & CEN));
    set(CR1(TIM5), CEN);
    CHECK(get(CR1(TIM20)) & CEN);
    int high = 0, turns = 0;
    for (int i = 0; i < 10000; i++) {
        run_for(NH_NS);
        high += bench_level(b, PIN_PB2);
        if (entered() == 78)
            turns++, set(SR(TIM20), 0), leave();
    }
    CHECK_NEAR(high, 3000, 30);
    CHECK(turns == 9 || turns == 10);
    CHECK(get(CNT(TIM3)) == (uint32_t)turns);
}

/* RM 13.3.2 and table 100: eight channels each */
TEST(channels) {
    start();
    static const int irqs[2][8] = {{11, 12, 13, 14, 15, 16, 17, 96}, {56, 57, 58, 59, 60, 97, 98, 99}};
    set(ARR(TIM6), 169);
    set(DIER(TIM6), 1 << 8);
    set(CR1(TIM6), CEN);
    for (int unit = 0; unit < 2; unit++)
        for (int k = 0; k < 8; k++) {
            uint32_t dma = unit ? DMA2 : DMA1;
            set(0x20010000, 0x1000u * (uint32_t)unit + (uint32_t)k + 1);
            set(DMAMUX(8 * unit + k), 8);
            set(CPAR(dma, k + 1), 0x20010100);
            set(CMAR(dma, k + 1), 0x20010000);
            set(CNDTR(dma, k + 1), 1);
            enable(irqs[unit][k]);
            set(CCR_(dma, k + 1), 2 << 10 | 2 << 8 | 1 << 4 | 2 | 1);
            run_for(2 * NH_US);
            CHECK(entered() == irqs[unit][k]);
            CHECK(get(0x20010100) == 0x1000u * (uint32_t)unit + (uint32_t)k + 1);
            CHECK((get(DMA_ISR(dma)) & ~(4u << 4 * k)) == 3u << 4 * k);
            set(DMA_IFCR(dma), 15u << 4 * k);
            set(CCR_(dma, k + 1), 0);
            leave();
        }
}

/* RM table 370, and figure 17 for its clock */
TEST(uart5) {
    start();
    set_bits(RCC_APB1ENR, BIT(20));
    set_bits(RCC_CCIPR, 1 << 8); /* SYSCLK */
    set(AFR(C, 12), 5 << 16);
    set(MODER(C), get(MODER(C)) & ~(1u << 24)); /* the function */
    set(AFR(D, 2), 5 << 8);
    set(MODER(D), get(MODER(D)) & ~(1u << 4));
    bench_wire(b, PIN_PD2, NH_HIGH);
    set(UART5 + 0x0c, 170); /* 1 Mbit/s */
    set(UART5, 1 << 5 | 1 << 3 | 1 << 2 | 1);
    enable(53);
    run_for(12 * NH_US); /* TE sends an idle character first: RM 40.5.5 */
    nh_time from = bench_now(b);
    set(UART5 + 0x28, 0x5a);
    static const uint8_t word = 0xa7;
    for (int i = 0; i < 10; i++) { /* start, eight bits, stop: both ways at once */
        run_to(from + (nh_time)i * NH_US);
        bench_wire(b, PIN_PD2, (0x200 | word << 1) >> i & 1 ? NH_HIGH : NH_LOW);
    }
    CHECK(entered() == NO_HANDLER);
    run_to(from + 10 * NH_US);
    CHECK(entered() == 53);
    CHECK(get(UART5 + 0x24) == word);
    run_for(NH_US);
    CHECK(get(UART5 + 0x1c) & 1 << 6); /* TC */
    const bench_edge *edges;
    int n = bench_edges(b, &edges), sent = 0;
    for (int i = 0; i < 10; i++) {
        bool level = true;
        for (int k = 0; k < n && edges[k].at <= from + (nh_time)i * NH_US + NH_US / 2; k++)
            if (edges[k].pin == PIN_PC12)
                level = edges[k].high;
        sent |= level << i;
    }
    CHECK(sent == (0x200 | 0x5a << 1));
}

/* What is left out says so. */
TEST(not_modelled) {
    start();
    set(FLASH_KEYR, 0x45670123);
    set(FLASH_KEYR, 0xcdef89ab);
    set(FLASH_CR, 1u << 30 | 1 << 11 | 2);
    expect_fault("second bank of the flash");
    CHECK(get16(0x1fff75e0) == 128); /* KiB, RM 48.2 */
    set_bits(RCC_APB2ENR, BIT(15));
    get(0x40013c00);
    expect_fault("SPI4 is not modelled");
    set_bits(RCC_APB2ENR, BIT(26));
    get(0x40016800);
    expect_fault("HRTIM1 is not modelled");
}

int main(void) {
    RUN(converters);
    RUN(converters_apart);
    RUN(triggers);
    RUN(timers);
    RUN(channels);
    RUN(uart5);
    RUN(not_modelled);
    return verdict();
}
