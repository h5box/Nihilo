/* dac.c - the converters to analog. RM chapter 22. */
#include "rig.h"

#define DAC1 0x50000800u
#define DAC3 0x50001000u
#define DAC_CR(dac) ((dac) + 0x00)
#define SWTRGR(dac) ((dac) + 0x04)
#define DAC_DHR(dac, i) ((dac) + 0x08 + 4 * (i)) /* 12R1 12L1 8R1 12R2 12L2 8R2 12RD 12LD 8RD */
#define DAC_DOR(dac, k) ((dac) + 0x2c + 4 * (k))
#define DAC_SR(dac) ((dac) + 0x34)
#define DAC_MCR(dac) ((dac) + 0x3c)
enum { EN = 1, TEN = 2, DMAEN = 1 << 12, DMAUDRIE = 1 << 13, READY = 1 << 11, UNDERRUN = 1 << 13, SIGNED = 1 << 9 };
#define TSEL(n) ((uint32_t)(n) << 2)
#define FAST (2u << 14) /* HFSEL for more than 160 MHz */
enum { DAC1_IRQ = 54, DAC1_CH1 = 6, BY_TIM6 = 7, BY_TIM7 = 2, BY_EXTI9 = 6 };

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, 7);
    set_bits(RCC_AHB2ENR, 5u << 16);
    set_bits(RCC_APB1ENR, 0x30);
    set(DAC_MCR(DAC1), FAST);
    set(DAC_MCR(DAC3), FAST | 3 | 3 << 16);
}

/* The source behind PA4, or PA5 */
static void shows(int k, bool on, double volts, double ohms) {
    CHECK_NEAR(bench_tuned(b, k ? ELEM_DAC2_ON_CLOSED : ELEM_DAC1_ON_CLOSED), on, 0);
    if (!on)
        return;
    CHECK_NEAR(bench_tuned(b, k ? ELEM_DAC2_VOLTS : ELEM_DAC1_VOLTS), volts, 1e-9);
    CHECK_NEAR(bench_tuned(b, k ? ELEM_DAC2_OHMS : ELEM_DAC1_OHMS), ohms, 0);
}

/* 22.4.4 to 22.4.6: nine ways to write, two channels, volts = VREF+ * DOR / 4096 */
TEST(values) {
    start();
    set(DAC_CR(DAC1), EN | EN << 16);
    CHECK(!(get(DAC_SR(DAC1)) & READY));
    CHECK(wait_bits(DAC_SR(DAC1), READY | (uint32_t)READY << 16, READY | (uint32_t)READY << 16, 8 * NH_US));
    static const uint32_t written[9] = {0xf123, 0x4567, 0x89, 0xfabc, 0xdef7, 0x35, 0xf456f789, 0xabc7def3, 0x4279};
    static const uint32_t gives[9][2] = {{0x123, 0},     {0x456, 0},     {0x890, 0},     {0x890, 0xabc}, {0x890, 0xdef},
                                         {0x890, 0x350}, {0x789, 0x456}, {0xdef, 0xabc}, {0x790, 0x420}};
    for (int i = 0; i < 9; i++) {
        set(DAC_DHR(DAC1, i), written[i]);
        for (int k = 0; k < 2; k++) {
            CHECK(get(DAC_DOR(DAC1, k)) == gives[i][k]);
            CHECK(get(DAC_DHR(DAC1, 3 * k)) == gives[i][k]);
            double volts = 3.3 * gives[i][k] / 4096;
            shows(k, true, volts < 0.2 ? 0.2 : volts, 50);
        }
    }
    /* The buffer ends 0.2 V below its supply (DS table 68). */
    set(DAC_DHR(DAC1, 0), 0xfff);
    shows(0, true, 3.1, 50);
    set(DAC_CR(DAC1), EN << 16);
    shows(0, false, 0, 0);
    /* Without the buffer, and only for what is inside */
    set(DAC_MCR(DAC1), FAST | 2);
    set(DAC_CR(DAC1), EN | EN << 16);
    shows(0, true, 3.3 * 4095 / 4096, 11.7e3);
    set(DAC_CR(DAC1), 0);
    set(DAC_MCR(DAC1), FAST | 3);
    set(DAC_CR(DAC1), EN);
    shows(0, false, 0, 0);
}

/* Table 190 */
TEST(signed_values) {
    start();
    set(DAC_MCR(DAC1), FAST | SIGNED);
    static const uint32_t pairs[][2] = {{0x7ff, 0xfff}, {0x000, 0x800}, {0xfff, 0x7ff}, {0x800, 0x000}};
    for (int i = 0; i < 4; i++) {
        set(DAC_DHR(DAC1, 0), pairs[i][0]);
        CHECK(get(DAC_DOR(DAC1, 0)) == pairs[i][1]);
    }
}

TEST(triggers) {
    start();
    set(DAC_CR(DAC1), EN | TEN);
    run_for(5 * NH_US);
    set(DAC_DHR(DAC1, 0), 0x800);
    CHECK(get(DAC_DOR(DAC1, 0)) == 0);
    set(SWTRGR(DAC1), 2);
    CHECK(get(DAC_DOR(DAC1, 0)) == 0);
    set(SWTRGR(DAC1), 1);
    CHECK(get(DAC_DOR(DAC1, 0)) == 0x800 && get(SWTRGR(DAC1)) == 0);
    /* The update of TIM6, every 10 us */
    set(DAC_CR(DAC1), 0);
    set(DAC_CR(DAC1), EN | TEN | TSEL(BY_TIM6));
    run_for(5 * NH_US);
    set(ARR(TIM6), 1699);
    set(CR2(TIM6), 2 << 4);
    set(CR1(TIM6), 1);
    set(DAC_DHR(DAC1, 0), 0x900);
    run_for(9 * NH_US);
    CHECK(get(DAC_DOR(DAC1, 0)) == 0x800);
    run_for(2 * NH_US);
    CHECK(get(DAC_DOR(DAC1, 0)) == 0x900);
    set(DAC_DHR(DAC1, 0), 0xa00);
    run_for(10 * NH_US);
    CHECK(get(DAC_DOR(DAC1, 0)) == 0xa00);
}

/* 22.4.8: a table in memory becomes a wave, and requests that nobody serves are told. */
TEST(waves) {
    start();
    static const uint16_t wave[4] = {0x400, 0x800, 0xc00, 0x801};
    for (uint32_t i = 0; i < 4; i++)
        set16(0x20000100 + 2 * i, wave[i]);
    set(ARR(TIM6), 169);
    set(CR2(TIM6), 2 << 4);
    set(DMAMUX(0), DAC1_CH1);
    set(CPAR(DMA1, 1), DAC_DHR(DAC1, 0));
    set(CMAR(DMA1, 1), 0x20000100);
    set(CNDTR(DMA1, 1), 4);
    set(CCR_(DMA1, 1), 1 << 10 | 2 << 8 | 128 | 32 | 16 | 1); /* 16 bits to 32, circular, out of memory */
    set(DAC_CR(DAC1), EN | TEN | TSEL(BY_TIM6) | DMAEN | DMAUDRIE);
    run_for(5 * NH_US);
    set(DAC_DHR(DAC1, 0), 0x123);
    set(CR1(TIM6), 1);
    run_for(500 * NH_NS);
    for (int i = 0; i < 9; i++) {
        run_for(NH_US);
        CHECK(get(DAC_DOR(DAC1, 0)) == (i ? wave[(i - 1) % 4] : 0x123));
    }
    CHECK(!(get(DAC_SR(DAC1)) & UNDERRUN));
    set(CCR_(DMA1, 1), 0);
    enable(DAC1_IRQ);
    run_for(3 * NH_US);
    CHECK(get(DAC_SR(DAC1)) & UNDERRUN && entered() == DAC1_IRQ);
    set(DAC_CR(DAC1), EN | TEN | TSEL(BY_TIM6));
    set(DAC_SR(DAC1), UNDERRUN);
    CHECK(!(get(DAC_SR(DAC1)) & UNDERRUN));
    leave();
    CHECK(entered() == NO_HANDLER);
}

TEST(mistakes) {
    start();
    set(DAC_CR(DAC1), EN);
    set(DAC_DHR(DAC1, 0), 5);
    expect_fault("before channel 1 is ready");
    run_for(5 * NH_US);
    set(DAC_MCR(DAC1), 1 << 14);
    set(DAC_DHR(DAC1, 0), 6);
    expect_fault("too fast for HFSEL");
    set(DAC_MCR(DAC1), FAST);
    set16(DAC_DHR(DAC1, 0), 7);
    expect_fault("only takes words");
    set(DAC_CR(DAC1), 0);
    set(DAC_CR(DAC1), EN | TEN | 1 << 6);
    expect_fault("sawteeth of the DAC (WAVE in DAC_CR) is not modelled");
    set(DAC_CR(DAC1), EN | TEN | TSEL(BY_TIM7));
    expect_fault("TSEL of DAC1 is changed");
    set(DAC_CR(DAC1), 0);
    pin_mode(A, 4, 0);
    set(DAC_CR(DAC1), EN);
    expect_fault("DAC1 puts a voltage out at PA4, which is not set up as an analog pin");
}

/* A reset takes the voltage away. */
TEST(resets) {
    start();
    set(DAC_CR(DAC1), EN);
    shows(0, true, 0.2, 50);
    set(0xe000ed0c, 0x05fa0004);
    run_for(100 * NH_US);
    shows(0, false, 0, 0);
}

/* ST's library writes registers of functions that nobody has asked for, with what stands there. */
TEST(left_out) {
    start();
    for (uint32_t at = 0x40; at <= 0x60; at += 4)
        if (at < 0x50 || at > 0x54)
            set(DAC1 + at, get(DAC1 + at));
    CHECK(get(DAC1 + 0x48) == 0x00010001);
    no_fault();
    /* HAL_DAC_ConfigChannel() copies the trigger into STMODR whatever WAVE says. RM0440 22.7.23 (p. 760): it is a
     * matter of the sawtooth alone. */
    set(DAC_CR(DAC1), 4 << 2 | BIT(1));
    set(DAC1 + 0x60, 0x0404);
    CHECK(get(DAC1 + 0x60) == 0x0404);
    no_fault();
    set(DAC_CR(DAC1), 3 << 6);
    expect_fault("sawteeth");
}

int main(void) {
    RUN(values);
    RUN(signed_values);
    RUN(triggers);
    RUN(waves);
    RUN(mistakes);
    RUN(resets);
    RUN(left_out);
    return verdict();
}
