/* dac.c - the converters to analog. RM chapter 14, DS table 74. */
#include "rig.h"

#define DAC_CR 0x40007400u
#define SWTRIGR 0x40007404u
#define DHR(i) (0x40007408u + 4 * (i)) /* 12R1 12L1 8R1 12R2 12L2 8R2 12RD 12LD 8RD */
#define DOR(k) (0x4000742cu + 4 * (k))
#define DAC_SR 0x40007434u
enum { EN = 1, BOFF = 2, TEN = 4, DMAEN = 1 << 12, DMAUDRIE = 1 << 13, UNDERRUN = 1 << 13 };
#define TSEL(n) ((uint32_t)(n) << 3)
enum { BY_TIM6, BY_TIM8, BY_TIM7, BY_TIM5, BY_TIM2, BY_TIM4, BY_EXTI9, BY_SOFTWARE };
enum { TIM6_DAC_IRQ = 54 };
#define AWAKE (10 * NH_US)

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, 7 | BIT(21));
    set_bits(RCC_APB1ENR, 0x3f | BIT(29));
    set_bits(RCC_APB2ENR, 2);
    pin_mode(A, 4, 3);
    pin_mode(A, 5, 3);
}

/* The source behind PA4, or PA5 */
static void shows(int k, bool on, double volts, double ohms) {
    /* Before anybody has touched it the switch is open, as the package has it. */
    double closed = bench_tuned(b, k ? ELEM_DAC2_ON_CLOSED : ELEM_DAC1_ON_CLOSED);
    CHECK_NEAR(closed == closed ? closed : 0, on, 0);
    if (!on)
        return;
    CHECK_NEAR(bench_tuned(b, k ? ELEM_DAC2_VOLTS : ELEM_DAC1_VOLTS), volts, 1e-9);
    CHECK_NEAR(bench_tuned(b, k ? ELEM_DAC2_OHMS : ELEM_DAC1_OHMS), ohms, 0);
}

/* 14.3.3 to 14.3.5: nine ways to write, two channels, volts = VREF+ * DOR / 4096 */
TEST(values) {
    start();
    set(DAC_CR, EN | EN << 16);
    /* tWAKEUP: 6.5 us, 10 at the most */
    run_for(6 * NH_US);
    shows(0, false, 0, 0);
    run_for(NH_US);
    shows(0, true, 0.2, 50);
    static const uint32_t written[9] = {0xf123, 0x4567, 0x89, 0xfabc, 0xdef7, 0x35, 0xf456f789, 0xabc7def3, 0x4279};
    static const uint32_t gives[9][2] = {{0x123, 0},     {0x456, 0},     {0x890, 0},     {0x890, 0xabc}, {0x890, 0xdef},
                                         {0x890, 0x350}, {0x789, 0x456}, {0xdef, 0xabc}, {0x790, 0x420}};
    for (int i = 0; i < 9; i++) {
        set(DHR(i), written[i]);
        for (int k = 0; k < 2; k++) {
            CHECK(get(DOR(k)) == gives[i][k]);
            CHECK(get(DHR(3 * k)) == gives[i][k]);
            double volts = 3.3 * gives[i][k] / 4096;
            shows(k, true, volts < 0.2 ? 0.2 : volts, 50);
        }
    }
    CHECK(get(DHR(6)) == 0x04200790 && get(DHR(7)) == 0x42007900 && get(DHR(8)) == 0x4279);
    /* The buffer ends 0.2 V below its supply. */
    set(DHR(0), 0xfff);
    shows(0, true, 3.1, 50);
    set(DAC_CR, EN << 16);
    shows(0, false, 0, 0);
    shows(1, true, 3.3 * 0x420 / 4096, 50);
    set(DAC_CR, EN | BOFF);
    run_for(AWAKE);
    shows(0, true, 3.3 * 4095 / 4096, 15e3);
    shows(1, false, 0, 0);
}

/* 14.3.1: the digital part works without ENx, so what is written before is there when the channel wakes up. */
TEST(before) {
    start();
    set(DHR(0), 0x800);
    CHECK(get(DOR(0)) == 0x800);
    shows(0, false, 0, 0);
    set(DAC_CR, EN);
    run_for(AWAKE);
    shows(0, true, 1.65, 50);
    /* Switched off while it wakes up */
    set(DAC_CR, 0);
    set(DAC_CR, EN);
    run_for(NH_US);
    set(DAC_CR, 0);
    run_for(AWAKE);
    shows(0, false, 0, 0);
}

/* Table 76. Every timer is asked by its own number, and nobody else is heard. */
TEST(triggers) {
    static const uint32_t timers[] = {TIM6, TIM8, TIM7, TIM5, TIM2, TIM4};
    start();
    set(DAC_CR, EN | TEN | TSEL(BY_SOFTWARE));
    run_for(AWAKE);
    set(DHR(0), 0x800);
    CHECK(get(DOR(0)) == 0);
    set(SWTRIGR, 2);
    CHECK(get(DOR(0)) == 0);
    set(SWTRIGR, 1);
    CHECK(get(DOR(0)) == 0x800 && get(SWTRIGR) == 0);
    shows(0, true, 1.65, 50);
    for (int i = 0; i < 6; i++) {
        set(ARR(timers[i]), 167); /* 1 us with TIM8, 2 with the others */
        set(CR2(timers[i]), 2 << 4);
    }
    for (uint32_t i = 0; i < 6; i++) {
        set(DAC_CR, 0);
        set(DAC_CR, EN | TEN | TSEL(i));
        set(DHR(0), 0x100 + i);
        for (uint32_t k = 0; k < 6; k++)
            set(CR1(timers[k]), k != i);
        run_for(5 * NH_US);
        CHECK(get(DOR(0)) != 0x100 + i);
        set(CR1(timers[i]), 1);
        run_for(3 * NH_US);
        CHECK(get(DOR(0)) == 0x100 + i);
    }
    /* Line 9 of EXTI, by software */
    set(DAC_CR, 0);
    set(DAC_CR, EN | TEN | TSEL(BY_EXTI9));
    set(DHR(0), 0x900);
    CHECK(get(DOR(0)) != 0x900);
    bench_wire(b, PIN_PA9, NH_LOW);
    set(0x40013c08, BIT(9));
    bench_wire(b, PIN_PA9, NH_HIGH);
    CHECK(get(DOR(0)) == 0x900);
}

/* 14.3.7: a table in memory becomes a wave, and requests that nobody serves are told. */
TEST(waves) {
    start();
    static const uint16_t wave[4] = {0x400, 0x800, 0xc00, 0x801};
    for (uint32_t i = 0; i < 4; i++) {
        set16(0x20000100 + 2 * i, wave[i]);
        set(0x20000200 + 4 * i, wave[i]);
    }
    set(ARR(TIM6), 83);
    set(CR2(TIM6), 2 << 4);
    /* Table 43: channel 7, stream 5 for the first, with words, and stream 6 for the second, with half words */
    for (int k = 0; k < 2; k++) {
        uint32_t size = k ? 1 << 13 | 1 << 11 : 2 << 13 | 2 << 11;
        set(DMA_PAR(DMA1, 5 + k), DHR(3 * k));
        set(DMA_MAR(DMA1, 5 + k, 0), k ? 0x20000100 : 0x20000200);
        set(DMA_NDTR(DMA1, 5 + k), 4);
        set(DMA_CR(DMA1, 5 + k), 7u << 25 | size | 1 << 10 | 1 << 8 | 1 << 6 | 1);
    }
    uint32_t cr = EN | TEN | TSEL(BY_TIM6) | DMAEN | DMAUDRIE;
    set(DAC_CR, cr | cr << 16);
    run_for(AWAKE);
    set(DHR(0), 0x123);
    set(DHR(3), 0x321);
    set(CR1(TIM6), 1);
    run_for(500 * NH_NS);
    for (int i = 0; i < 9; i++) {
        run_for(NH_US);
        CHECK(get(DOR(0)) == (i ? wave[(i - 1) % 4] : 0x123));
        CHECK(get(DOR(1)) == (i ? wave[(i - 1) % 4] : 0x321));
    }
    CHECK(get(DAC_SR) == 0);
    set(DMA_CR(DMA1, 6), 0);
    run_for(200 * NH_NS);
    set(DAC_CR, cr | (uint32_t)(EN | TEN | TSEL(BY_TIM6)) << 16);
    set(DMA_CR(DMA1, 5), 0);
    enable(TIM6_DAC_IRQ);
    run_for(3 * NH_US);
    CHECK(get(DAC_SR) == UNDERRUN && entered() == TIM6_DAC_IRQ);
    set(DAC_CR, EN | TEN | TSEL(BY_TIM6));
    set(DAC_SR, UNDERRUN);
    CHECK(get(DAC_SR) == 0);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* RM 2.1: the bridge repeats what is narrower than a word. */
TEST(narrow) {
    start();
    set16(DHR(6), 0x0765);
    CHECK(get(DOR(0)) == 0x765 && get(DOR(1)) == 0x765);
    set8(DHR(8), 0x35);
    CHECK(get(DOR(0)) == 0x350 && get(DOR(1)) == 0x350);
    set8(DHR(2) + 1, 0x89);
    CHECK(get(DOR(0)) == 0x890 && get8(DOR(0)) == 0x90 && get16(DOR(0)) == 0x890);
}

TEST(mistakes) {
    start();
    set(DAC_CR, TEN | 1 << 6);
    no_fault(); /* 14.5.1: the channel is off */
    set(DAC_CR, 1 | TEN | 1 << 6);
    expect_fault("triangles of the DAC (WAVE in DAC_CR) is not modelled");
    set(DAC_CR, EN | TEN);
    set(DAC_CR, EN | TEN | TSEL(BY_TIM7));
    expect_fault("TSEL1 of the DAC is changed");
    set(DAC_CR, 0);
    pin_mode(A, 5, 0);
    set(DAC_CR, EN << 16);
    expect_fault("the DAC puts a voltage out at PA5, which is not set up as an analog pin");
    set(0x40007438, 1);
    expect_fault("no such register");
}

/* A reset takes the voltage away, and so does the end of the supply. */
TEST(resets) {
    start();
    set(DAC_CR, EN);
    run_for(AWAKE);
    shows(0, true, 0.2, 50);
    set(0xe000ed0c, 0x05fa0004);
    run_for(100 * NH_US);
    shows(0, false, 0, 0);
    start();
    set(DAC_CR, EN);
    run_for(AWAKE);
    shows(0, true, 0.2, 50);
    rig_off();
    shows(0, false, 0, 0);
}

int main(void) {
    RUN(values);
    RUN(before);
    RUN(triggers);
    RUN(waves);
    RUN(narrow);
    RUN(mistakes);
    RUN(resets);
    return verdict();
}
