/* g031.c - what the STM32G031 has for itself: clocks, pins, interrupts that several share, its
 * converter, its smaller serial port. RM0444, which the citations here mean. */
#include "rig.h"

#include <math.h>
#include <string.h>

#define EXTI_ 0x40021800u
enum { RTSR = 0x00, FTSR = 0x04, SWIER = 0x08, RPR = 0x0c, FPR = 0x10, EXTICR = 0x60, IMR = 0x80 };
enum {
    I_EXTI0_1 = 5,
    I_EXTI2_3 = 6,
    I_EXTI4_15 = 7,
    I_DMA1_CH1 = 9,
    I_DMA1_CH2_3 = 10,
    I_ADC1 = 12,
    I_TIM1_UP = 13,
    I_TIM14 = 19,
    I_I2C1 = 23,
    I_USART1 = 27
};

/* ------------------------------------------------------------------ clocks */

/* 5.2 and tables 13 and 36 */
TEST(clocks) {
    rig_start();
    CHECK_NEAR(rig_hertz(), 16e6, 1);
    set(RCC_CR, (get(RCC_CR) & ~(7u << 11)) | 3 << 11); /* HSIDIV */
    CHECK_NEAR(rig_hertz(), 2e6, 1);
    set(RCC_CR, get(RCC_CR) & ~(7u << 11));
    set(RCC_CFGR, 9 << 8); /* HPRE: by 4 */
    CHECK_NEAR(rig_hertz(), 4e6, 1);
    set(RCC_CFGR, 0);
    set_bits(RCC_CSR, 1); /* LSI */
    CHECK(wait_bits(RCC_CSR, 2, 2, NH_MS));
    set(RCC_CFGR, 3);
    CHECK(wait_bits(RCC_CFGR, 7 << 3, 3 << 3, NH_MS));
    CHECK_NEAR(rig_hertz(), 32e3, 1);
    set(RCC_CFGR, 0);
    CHECK(wait_bits(RCC_CFGR, 7 << 3, 0, NH_MS));
    rig_fast();
    CHECK(rig_wait() == 2);
}

/* 5.4.3, MCOSEL and MCOPRE, which goes to 128 here; DS12992 table 13: PA8 */
TEST(clock_at_a_pin) {
    rig_start();
    rig_fast();
    pin_function(A, 8, 0);
    set(RCC_CFGR, get(RCC_CFGR) | 5 << 24 | 7u << 28);
    CHECK_NEAR(bench_pulses(b, PIN_PA8).hertz, 64e6 / 128, 1);
    set(RCC_CFGR, (get(RCC_CFGR) & 0xffffff) | 3 << 24);
    CHECK_NEAR(bench_pulses(b, PIN_PA8).hertz, 16e6, 16);
}

TEST(clock_faults) {
    rig_start();
    /* All of the oscillator into the PLL, as in ST's examples, also if it is as fast as it may be */
    bench_stimulus(b, STIM_CLOCK_ERROR, 0.021);
    set(RCC_PLLCFGR, 2 | 8 << 8 | BIT(28) | 1 << 29);
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    no_fault();
    set(RCC_CFGR, 2); /* 64 MHz without a wait state */
    run_for(NH_US);
    expect_fault("wait state");
}

/* 2.5.4: a chip whose flash was empty when the supply came does not start the program that is written
 * then, not even after a reset. */
TEST(empty_flash) {
    rig_new();
    uint64_t first, none = ~0ull;
    memcpy(&first, rig_flash(), 8);
    memcpy(rig_flash(), &none, 8);
    bench_power(b, true);
    run_for(NH_MS);
    CHECK(!rig_runs());
    expect_fault("boot loader");
    memcpy(rig_flash(), &first, 8);
    bench_wire(b, PIN_PF2, NH_LOW);
    run_for(100 * NH_US);
    bench_wire(b, PIN_PF2, NH_Z);
    run_for(NH_MS);
    CHECK(!rig_runs());
    expect_fault("boot loader");
    rig_off();
    rig_on();
    CHECK(rig_runs());
}

/* -------------------------------------------------------------------- pins */

/* Chapters 7 and 13: rising and falling edges are told apart, and lines share their interrupts. */
TEST(edges_of_pins) {
    rig_start();
    rig_fast();
    set(MODER(A), 0xebff0000); /* the first eight are inputs */
    pin_mode(B, 0, 1);
    pin_mode(B, 1, 0);
    set(BSRR(B), 1);
    CHECK(bench_level(b, PIN_PB0));
    set(BRR(B), 1);
    CHECK(!bench_level(b, PIN_PB0));

    set(EXTI_ + EXTICR, 0);
    set(EXTI_ + RTSR, 0x23);
    set(EXTI_ + FTSR, 0x21);
    bench_wire(b, PIN_PA1, NH_HIGH);
    CHECK(!get(EXTI_ + RPR)); /* 13.3.1: masked, so nothing is pending. */
    bench_wire(b, PIN_PA1, NH_LOW);
    set_bits(EXTI_ + IMR, 0x23);
    enable(I_EXTI0_1);
    enable(I_EXTI4_15);
    bench_wire(b, PIN_PA1, NH_HIGH);
    CHECK(get(EXTI_ + RPR) == 2 && !get(EXTI_ + FPR) && entered() == I_EXTI0_1);
    set(EXTI_ + RPR, 2);
    leave();
    bench_wire(b, PIN_PA1, NH_LOW);
    CHECK(entered() == NO_HANDLER);
    bench_wire(b, PIN_PA5, NH_HIGH);
    bench_wire(b, PIN_PA5, NH_LOW);
    CHECK(get(EXTI_ + RPR) == 0x20 && get(EXTI_ + FPR) == 0x20 && entered() == I_EXTI4_15);
    set(EXTI_ + RPR, 0x20);
    leave();
    CHECK(entered() == I_EXTI4_15);
    set(EXTI_ + FPR, 0x20);
    leave();
    CHECK(entered() == NO_HANDLER);
    /* Port B at line 1: 13.5.11 */
    set(EXTI_ + EXTICR, 1 << 8);
    bench_wire(b, PIN_PB1, NH_HIGH);
    CHECK(get(EXTI_ + RPR) == 2);
    set(EXTI_ + RPR, 2);
    leave();
    set(EXTI_ + SWIER, 1);
    CHECK(get(EXTI_ + RPR) == 1 && entered() == I_EXTI0_1);
}

/* ------------------------------------------------------------------ timers */

enum { CEN = 1, UIE = 1, CC1E = 1, PWM1 = 0x68 };
#define MOE BIT(15)

static double period_of(int pin) {
    const bench_edge *edges;
    int n = bench_edges(b, &edges), found = 0;
    nh_time last[2] = {0, 0};
    for (int i = n - 1; i >= 0 && found < 2; i--)
        if (edges[i].pin == pin && edges[i].high)
            last[found++] = edges[i].at;
    CHECK(found == 2);
    return (double)(last[0] - last[1]);
}

/* Table 86 and chapters 21 to 25: outputs of a timer of each kind, and TIM3 driven by TIM14 (table 92) */
TEST(timers) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB1ENR, 3);
    set_bits(RCC_APB2ENR, 1 << 11 | 1 << 15 | 1 << 17 | 1 << 18);
    static const struct {
        uint32_t tim;
        int port, pin, af, wire;
    } of[] = {{TIM1, A, 8, 2, PIN_PA8},  {TIM2, A, 0, 2, PIN_PA0},  {TIM3, B, 4, 1, PIN_PB4},
              {TIM14, A, 4, 4, PIN_PA4}, {TIM16, B, 8, 2, PIN_PB8}, {TIM17, A, 7, 5, PIN_PA7}};
    for (uint32_t i = 0; i < 6; i++) {
        uint32_t tim = of[i].tim;
        pin_function(of[i].port, of[i].pin, (uint32_t)of[i].af);
        set(ARR(tim), 639 + 64 * i);
        set(CCR(tim, 1), 100);
        set(CCMR(tim, 1), PWM1);
        set(CCER(tim), CC1E);
        if (tim == TIM1 || tim == TIM16 || tim == TIM17)
            set(BDTR(tim), MOE);
        set(CR1(tim), CEN);
    }
    run_for(100 * NH_US);
    for (uint32_t i = 0; i < 6; i++)
        CHECK_NEAR(period_of(of[i].wire), (10 + i) * NH_US, 20 * NH_NS);
    /* The update of TIM1 comes along with its break, that of TIM14 is alone. */
    enable(I_TIM1_UP);
    set(SR(TIM1), 0);
    set(DIER(TIM1), UIE);
    run_for(11 * NH_US);
    CHECK(entered() == I_TIM1_UP);
    set(DIER(TIM1), 0);
    leave();
    enable(I_TIM14);
    set(SR(TIM14), 0);
    set(DIER(TIM14), UIE);
    run_for(14 * NH_US);
    CHECK(entered() == I_TIM14);
    set(DIER(TIM14), 0);
    leave();
    /* TIM3 counts the periods of TIM14: ITR3, external clock mode 1 */
    set(CR1(TIM3), 0);
    set(SMCR(TIM3), 3 << 4 | 7);
    set(CNT(TIM3), 0);
    set(CR1(TIM3), CEN);
    run_for(130 * NH_US);
    CHECK_NEAR(get(CNT(TIM3)), 10, 0);
}

TEST(no_such_register) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB2ENR, 1 << 15);
    set(SMCR(TIM14), 1); /* 25.6; many programs write 0 there, which does no harm */
    expect_fault("TIM14");
}

/* RM0444 40.10: at the bus and not in the core, behind a clock, by words; only a loss of the supply resets them. */
TEST(debugging) {
    enum { DBG = 0x40015800, CR = DBG + 4, FZ1 = DBG + 8, FZ2 = DBG + 12 };
    rig_start();
    get(DBG);
    expect_fault("DBG is used while its clock is off");
    set_bits(RCC_APB1ENR, BIT(27));
    CHECK(get(DBG) == 0x10036466); /* table 265, revision Y */
    CHECK(!get(CR) && !get(FZ1) && !get(FZ2));
    set(CR, ~0u);
    set(FZ1, ~0u);
    set(FZ2, ~0u);
    CHECK(get(CR) == 6 && get(FZ1) == 0xc0601c33 && get(FZ2) == 0x00068800);
    no_fault();
    get8(CR);
    expect_fault("by words");
    get(DBG + 0x10);
    expect_fault("no such register");
    int resets = rig_resets();
    set(0xe000ed0c, 0x05fa0004); /* a reset by the program */
    run_for(NH_MS);
    CHECK(rig_resets() == resets + 1);
    set_bits(RCC_APB1ENR, BIT(27));
    CHECK(get(CR) == 6 && get(FZ1) == 0xc0601c33);
    rig_off();
    run_for(NH_MS);
    rig_on();
    set_bits(RCC_APB1ENR, BIT(27));
    CHECK(!get(CR) && !get(FZ1) && !get(FZ2));
}

/* --------------------------------------------------------------- converter */

#define ADC_ 0x40012400u
enum {
    AISR = 0x00,
    AIER = 0x04,
    ACR = 0x08,
    CFGR1 = 0x0c,
    CFGR2 = 0x10,
    SMPR = 0x14,
    AWD1TR = 0x20,
    CHSELR = 0x28,
    ADR = 0x40,
    CALFACT = 0xb4,
    ACCR = 0x308
};
enum { ADRDY = 1, EOC = 4, EOS = 8, OVR = 16, AWD1 = 128, EOCAL = 1 << 11, CCRDY = 1 << 13 };
enum { ADEN = 1, ADDIS = 2, ADSTART = 4, ADSTP = 16 };
enum { DMAEN = 1, DMACFG = 2, SCANDIR = 4, ALIGN = 32, CONT = 1 << 13, DISCEN = 1 << 16, SEQUENCE = 1 << 21 };
#define ADVREGEN BIT(28)
#define ADCAL BIT(31)
#define CLOCK (4e12 / 64e6) /* PCLK / 4, in picoseconds */

/* 15.3.2 to 15.3.4 */
static void adc_on(void) {
    set_bits(RCC_APB2ENR, BIT(20));
    set(ADC_ + CFGR2, 2u << 30);
    set(ADC_ + ACR, ADVREGEN);
    run_for(21 * NH_US);
    set(ADC_ + ACR, ADVREGEN | ADCAL);
    CHECK(wait_bits(ADC_ + AISR, EOCAL, EOCAL, 20 * NH_US));
    CHECK(!(get(ADC_ + ACR) & ADCAL));
    uint32_t factor = get(ADC_ + CALFACT);
    set(ADC_ + ACR, ADVREGEN | ADEN);
    CHECK(wait_bits(ADC_ + AISR, ADRDY, ADRDY, 10 * NH_US));
    set(ADC_ + CALFACT, factor + 1); /* 15.3.3, step 4 */
}

static void adc_start(void) {
    rig_start();
    rig_fast();
    adc_on();
}

static uint32_t code_of(double volts) {
    return (uint32_t)fmin(4095, floor(volts / 3.3 * 4096 + 0.5));
}

static void selects(uint32_t channels) {
    set(ADC_ + AISR, CCRDY);
    set(ADC_ + CHSELR, channels);
    CHECK(wait_bits(ADC_ + AISR, CCRDY, CCRDY, 10 * NH_US));
}

static uint32_t next(void) {
    CHECK(wait_bits(ADC_ + AISR, EOC, EOC, 30 * NH_US));
    return get(ADC_ + ADR);
}

static uint32_t convert(uint32_t channel) {
    selects(1u << channel);
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    return next();
}

TEST(voltages) {
    adc_start();
    static const double volts[] = {0, 0.4, 1.65, 2.9, 3.3};
    for (int i = 0; i < 5; i++) {
        bench_volts(b, PIN_PA1, volts[i]);
        bench_volts(b, PIN_PB1, 3.3 - volts[i]);
        CHECK(convert(1) == code_of(volts[i]));
        CHECK(convert(9) == code_of(3.3 - volts[i]));
        CHECK(!(get(ADC_ + ACR) & ADSTART));
    }
    /* Figure 44 */
    bench_volts(b, PIN_PA1, 2.0);
    uint32_t code = code_of(2.0);
    for (uint32_t res = 0; res < 4; res++) {
        set(ADC_ + ACR, ADVREGEN | ADEN | ADDIS);
        CHECK(wait_bits(ADC_ + ACR, ADEN, 0, NH_US));
        set(ADC_ + CFGR1, res << 3);
        set(ADC_ + AISR, ADRDY);
        set(ADC_ + ACR, ADVREGEN | ADEN);
        CHECK(wait_bits(ADC_ + AISR, ADRDY, ADRDY, 10 * NH_US));
        CHECK(convert(1) == code >> 2 * res);
        set_bits(ADC_ + CFGR1, ALIGN);
        CHECK(convert(1) == (code >> 2 * res << (res == 3 ? 2 : 4 + 2 * res)));
    }
}

/* 15.9 and DS12992 tables 27 and 63: with what the factory has written */
TEST(inner_channels) {
    adc_start();
    bench_ambient(b, 47);
    set(ADC_ + ACCR, 7 << 22);
    set(ADC_ + SMPR, 7);
    double vref = get16(0x1fff75aa) * 3.0 / convert(13);
    CHECK_NEAR(vref, 3.3, 0.003);
    double cold = get16(0x1fff75a8), hot = get16(0x1fff75ca);
    CHECK_NEAR(100 / (hot - cold) * (convert(12) * vref / 3.0 - cold) + 30, 47, 0.7);
    CHECK_NEAR(convert(14) * vref / 4096 * 3, 3.3, 0.004);
}

/* 15.3.8, 15.3.12 and 15.4: the orders of channels, one at a time, and without an end */
TEST(sequences) {
    adc_start();
    static const int pins[] = {PIN_PA0, PIN_PA1, PIN_PA2, PIN_PA3};
    for (int i = 0; i < 4; i++)
        bench_volts(b, pins[i], 0.5 + 0.6 * i);
    selects(1 | 4 | 8);
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    static const int up[] = {0, 2, 3};
    for (int i = 0; i < 3; i++) {
        CHECK(next() == code_of(0.5 + 0.6 * up[i]));
        CHECK(!(get(ADC_ + AISR) & EOS) == (i < 2));
    }
    CHECK(!(get(ADC_ + ACR) & ADSTART));
    set(ADC_ + AISR, EOS | CCRDY);
    set(ADC_ + CFGR1, SCANDIR);
    CHECK(wait_bits(ADC_ + AISR, CCRDY, CCRDY, 10 * NH_US));
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    for (int i = 2; i >= 0; i--)
        CHECK(next() == code_of(0.5 + 0.6 * up[i]));
    /* Eight places, 15 ends them; each start converts one. */
    set(ADC_ + AISR, CCRDY);
    set(ADC_ + CFGR1, SEQUENCE | DISCEN);
    CHECK(wait_bits(ADC_ + AISR, CCRDY, CCRDY, 10 * NH_US));
    selects(0xfffff213);
    static const int mixed[] = {3, 1, 2, 3};
    for (int i = 0; i < 4; i++) {
        set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
        CHECK(next() == code_of(0.5 + 0.6 * mixed[i]));
        run_for(20 * NH_US);
        CHECK(!(get(ADC_ + AISR) & EOC) && !(get(ADC_ + ACR) & ADSTART));
    }
    /* 15.5.2: nobody reads. */
    set(ADC_ + CFGR1, SEQUENCE | CONT);
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    run_for(50 * NH_US);
    CHECK((get(ADC_ + AISR) & OVR) && (get(ADC_ + ACR) & ADSTART));
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTP);
    CHECK(!(get(ADC_ + ACR) & ADSTART));
}

/* Table 76 and DS12992 table 59 for the latency */
TEST(times) {
    static const double sampling[] = {1.5, 3.5, 7.5, 12.5, 19.5, 39.5, 79.5, 160.5};
    adc_start();
    set(ADC_ + AIER, EOC);
    enable(I_ADC1);
    selects(1);
    for (uint32_t smp = 0; smp < 8; smp++) {
        set(ADC_ + SMPR, smp);
        nh_time from = bench_now(b);
        set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
        while (entered() != I_ADC1)
            run_for(NH_NS);
        CHECK_NEAR(bench_now(b) - from, (sampling[smp] + 12.5 + 12.5 / 4) * CLOCK, 20 * NH_NS);
        get(ADC_ + ADR);
        leave();
    }
}

/* 15.4.1, tables 55 and 73: TIM3 starts, the DMA fetches; and the watchdog of 15.7. */
TEST(triggered) {
    adc_start();
    set_bits(RCC_AHB1ENR, 1);
    set_bits(RCC_APB1ENR, 2);
    uint8_t *ram = rig_ram();
    memset(ram, 0, 64);
    bench_volts(b, PIN_PA0, 1.0);
    bench_volts(b, PIN_PA7, 3.0);
    selects(1 | 1 << 7);
    set(ADC_ + AWD1TR, 3000 << 16);
    set(DMAMUX(0), 5);
    set(CPAR(DMA1, 1), ADC_ + ADR);
    set(CMAR(DMA1, 1), 0x20000000);
    set(CNDTR(DMA1, 1), 4);
    set(CCR_(DMA1, 1), 1 << 10 | 1 << 8 | 1 << 7 | 1 << 5 | 2 | 1); /* 16 bits, circular */
    enable(I_DMA1_CH1);
    set(ADC_ + CFGR1, DMAEN | DMACFG | 3 << 6 | 1 << 10 | BIT(23));
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    set(CR2(TIM3), 2 << 4); /* TRGO: update */
    set(ARR(TIM3), 5759);   /* 90 us, so that it need not wake the converter */
    set(CR1(TIM3), CEN);
    run_for(150 * NH_US);
    CHECK(entered() == NO_HANDLER && get(CNDTR(DMA1, 1)) == 2);
    run_for(100 * NH_US);
    CHECK(entered() == I_DMA1_CH1 && get(CNDTR(DMA1, 1)) == 4);
    uint16_t seen[4];
    memcpy(seen, ram, sizeof seen);
    for (int i = 0; i < 4; i++)
        CHECK(seen[i] == code_of(i % 2 ? 3.0 : 1.0));
    CHECK((get(ADC_ + AISR) & (AWD1 | OVR)) == AWD1);
}

/* 15.4.6, DS12992 table 59, tIDLE: the converter forgets after 100 us, unless each start wakes it first. */
TEST(rested) {
    adc_start();
    bench_volts(b, PIN_PA1, 1.0);
    CHECK(convert(1) == code_of(1.0));
    run_for(95 * NH_US);
    CHECK(convert(1) == code_of(1.0));
    run_for(110 * NH_US);
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    expect_fault("LFTRIG");
    run_for(20 * NH_US);
    /* The time from ADRDY to the first conversion counts as well. */
    set(ADC_ + ACR, ADVREGEN | ADEN | ADDIS);
    set(ADC_ + AISR, ADRDY);
    set(ADC_ + ACR, ADVREGEN | ADEN);
    run_for(150 * NH_US);
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    expect_fault("LFTRIG");
    run_for(20 * NH_US);

    set(ADC_ + ACR, ADVREGEN | ADEN | ADDIS);
    set(ADC_ + CFGR2, 2u << 30 | BIT(29));
    set(ADC_ + AISR, ADRDY);
    set(ADC_ + ACR, ADVREGEN | ADEN);
    run_for(NH_MS);
    CHECK(convert(1) == code_of(1.0));
    run_for(NH_MS);
    /* One clock more than in `times` */
    nh_time from = bench_now(b);
    set(ADC_ + AISR, EOC);
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    while (!(get(ADC_ + AISR) & EOC))
        run_for(NH_NS);
    CHECK_NEAR(bench_now(b) - from, (1.5 + 12.5 + 12.5 / 4 + 1) * CLOCK, 40 * NH_NS);
}

TEST(converter_faults) {
    adc_start();
    set(ADC_ + CHSELR, 2);
    set(ADC_ + ACR, ADVREGEN | ADEN | ADSTART);
    expect_fault("CCRDY");
    CHECK(!(get(ADC_ + ACR) & ADSTART));
    run_for(NH_US);
    set(ADC_ + CFGR1, 1 << 3);
    expect_fault("ADEN");
    rig_start();
    rig_fast();
    set_bits(RCC_APB2ENR, BIT(20));
    set(ADC_ + CFGR2, 2u << 30);
    set(ADC_ + ACR, ADVREGEN);
    set(ADC_ + ACR, ADVREGEN | ADCAL);
    expect_fault("20 us");
}

/* --------------------------------------------------------- serial ports */

#define USART1_ 0x40013800u
#define USART2_ 0x40004400u
#define LPUART1_ 0x40008000u
enum { UCR1 = 0, BRR_ = 0xc, UISR = 0x1c, RDR = 0x24, TDR = 0x28, PRESC = 0x2c };

/* Tables 183 and 184: USART1 and LPUART1 with their dividers */
TEST(ports) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB2ENR, BIT(14));
    set_bits(RCC_APB1ENR, BIT(20));
    pin_function(B, 6, 0);
    pin_function(B, 7, 0);
    pin_function(A, 2, 6);
    pin_function(A, 3, 6);
    set(USART1_ + BRR_, 640); /* 100 kBd */
    set(LPUART1_ + BRR_, 640 * 256);
    set(USART1_ + UCR1, 0xd);
    set(LPUART1_ + UCR1, 0xd);
    bench_wire(b, PIN_PB7, NH_HIGH);
    bench_wire(b, PIN_PA3, NH_HIGH);
    run_for(120 * NH_US); /* 33.5.5: the idle frame in front */
    set(USART1_ + TDR, 0x5a);
    run_for(5 * NH_US);
    int high = 0;
    for (int i = 0; i < 10; i++, run_for(10 * NH_US))
        high |= bench_level(b, PIN_PB6) << i;
    CHECK(high == (0x5a << 1 | 1 << 9));
    set(LPUART1_ + TDR, 0xc3);
    run_for(5 * NH_US);
    high = 0;
    for (int i = 0; i < 10; i++, run_for(10 * NH_US))
        high |= bench_level(b, PIN_PA2) << i;
    CHECK(high == (0xc3 << 1 | 1 << 9));
}

TEST(basic_port) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB1ENR, BIT(17));
    set(USART2_ + BRR_, 640);
    set(USART2_ + UCR1, BIT(29) | 0xd);
    expect_fault("USART2");
    CHECK(get(USART2_ + UCR1) == 0xd);
    set(USART2_ + PRESC, 1);
    expect_fault("prescaler");
}

int main(void) {
    RUN(clocks);
    RUN(clock_at_a_pin);
    RUN(clock_faults);
    RUN(empty_flash);
    RUN(edges_of_pins);
    RUN(timers);
    RUN(no_such_register);
    RUN(debugging);
    RUN(voltages);
    RUN(inner_channels);
    RUN(sequences);
    RUN(times);
    RUN(triggered);
    RUN(rested);
    RUN(converter_faults);
    RUN(ports);
    RUN(basic_port);
    return verdict();
}
