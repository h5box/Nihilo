/* clock.c - oscillator, PLL, dividers, wait states. RM chapters 3 and 16.3. */
#include "rig.h"

#include <stdio.h>

enum { HSION = 1 << 0, HSIRDY = 1 << 1, PLLON = 1 << 24, PLLRDY = 1 << 25, TRIM = 16 << 3 };
enum { SW_PLL = 2, SWS_PLL = 2 << 2 };

/* HCLK as SysTick counts it, in Hz. */
static double counted(void) {
    set(STK_CTLR, 5);
    set(STK_CNTL, 0);
    run_for(10 * NH_MS);
    return get(STK_CNTL) * 100.0;
}

/* To 48 MHz the way the manual asks for it. */
static void pll_on(void) {
    set(FLASH_ACTLR, 1);
    set(RCC_CTLR, HSION | TRIM | PLLON);
    CHECK(!(get(RCC_CTLR) & PLLRDY));
    run_for(NH_MS);
    CHECK(get(RCC_CTLR) & PLLRDY);
    set(RCC_CFGR0, SW_PLL);
    CHECK((get(RCC_CFGR0) & 15) == SW_PLL); /* not yet */
    run_for(10 * NH_US);
    CHECK((get(RCC_CFGR0) & 15) == (SW_PLL | SWS_PLL));
}

TEST(after_a_reset) {
    rig_start(NULL);
    CHECK_NEAR(counted(), 8e6, 100); /* HSI / 3, RM 3.4.2 */
    CHECK_NEAR(rig_hertz(), 8e6, 1);
    CHECK(rig_wait() == 0);
}

/* RM 3.4.2, HPRE */
TEST(prescalers) {
    static const int by[] = {1, 2, 3, 4, 5, 6, 7, 8, 2, 4, 8, 16, 32, 64, 128, 256};
    rig_start(NULL);
    for (uint32_t code = 0; code < 16; code++) {
        set(RCC_CFGR0, code << 4);
        CHECK_NEAR(counted(), 24e6 / by[code], 200);
        CHECK_NEAR(rig_hertz(), 24e6 / by[code], 1);
    }
}

TEST(pll) {
    rig_start(NULL);
    pll_on();
    CHECK_NEAR(counted(), 48e6, 200);
    CHECK(rig_wait() == 1);
    set(RCC_CFGR0, SW_PLL | 1 << 4);
    CHECK_NEAR(counted(), 24e6, 200);
    /* Back to HSI, and only then off. */
    set(RCC_CTLR, HSION | TRIM);
    fault("while the PLL drives the system clock");
    CHECK(get(RCC_CTLR) & PLLON);
    set(RCC_CFGR0, 0);
    run_for(10 * NH_US);
    set(RCC_CTLR, HSION | TRIM);
    CHECK(!(get(RCC_CTLR) & (PLLON | PLLRDY)));
    CHECK_NEAR(counted(), 24e6, 200);
}

/* RM 3.3.5.1: the switch waits for the PLL. */
TEST(switch_before_the_pll_is_ready) {
    rig_start(NULL);
    set(FLASH_ACTLR, 1);
    set(RCC_CTLR, HSION | TRIM | PLLON);
    set(RCC_CFGR0, SW_PLL);
    run_for(20 * NH_US);
    CHECK((get(RCC_CFGR0) & 15) == SW_PLL && rig_hertz() < 25e6);
    run_for(NH_MS);
    CHECK((get(RCC_CFGR0) & 15) == (SW_PLL | SWS_PLL));
}

/* RM 16.3.1: 0 wait states up to 24 MHz, 1 up to 48 MHz. */
TEST(wait_states) {
    rig_start(NULL);
    set(RCC_CFGR0, 0);
    set(RCC_CTLR, HSION | TRIM | PLLON);
    run_for(NH_MS);
    set(RCC_CFGR0, SW_PLL);
    run_for(10 * NH_US);
    fault("the flash is still set to no wait state");
    set(FLASH_ACTLR, 1);
    CHECK(rig_wait() == 1 && get(FLASH_ACTLR) == 1);
    set(FLASH_ACTLR, 0);
    fault("the flash is still set to no wait state");
    set(FLASH_ACTLR, 3);
    fault("there are only 0 and 1 wait states");
}

TEST(trimming_and_tolerance) {
    rig_start(NULL);
    set(RCC_CFGR0, 0);
    /* RM 3.4.1: 60 kHz a step, 16 in the middle */
    set(RCC_CTLR, HSION | 20 << 3);
    CHECK_NEAR(counted(), 24.24e6, 200);
    set(RCC_CTLR, HSION | 0 << 3);
    CHECK_NEAR(counted(), 23.04e6, 200);
    set(RCC_CTLR, HSION | TRIM);
    bench_stimulus(b, STIM_CLOCK_ERROR, 0.022);
    CHECK_NEAR(counted(), 24e6 * 1.022, 200);
    bench_stimulus(b, STIM_CLOCK_ERROR, -0.022);
    CHECK_NEAR(counted(), 24e6 * 0.978, 200);
    pll_on();
    CHECK_NEAR(counted(), 48e6 * 0.978, 200);
}

/* A timer that runs keeps its place when the clock changes under it. */
TEST(changes_while_counting) {
    rig_start(NULL);
    set(STK_CTLR, 5);
    run_for(100 * NH_US);
    set(RCC_CFGR0, 0);
    run_for(100 * NH_US);
    bench_stimulus(b, STIM_CLOCK_ERROR, 0.01);
    run_for(100 * NH_US);
    set(RCC_CFGR0, 7 << 4);
    run_for(100 * NH_US);
    CHECK_NEAR(get(STK_CNTL), 800 + 2400 + 2424 + 303, 2);
}

/* RM 3.4.3 */
TEST(interrupts_of_the_clock) {
    enum { LSIRDYF = 1 << 0, PLLRDYF = 1 << 4 };
    rig_play(0);
    enable(V_RCC);
    set(RCC_INTR, (PLLRDYF | LSIRDYF) << 8);
    set(RCC_CTLR, HSION | TRIM | PLLON);
    run_for(NH_MS);
    CHECK(entered() == V_RCC && get(RCC_INTR) == ((PLLRDYF | LSIRDYF) << 8 | PLLRDYF));
    set(RCC_INTR, LSIRDYF << 8 | PLLRDYF << 16);
    CHECK(get(RCC_INTR) == LSIRDYF << 8);
    mret();
    CHECK(entered() < 0);
    set(RCC_RSTSCKR, 1);
    CHECK((get(RCC_RSTSCKR) & 3) == 1);
    run_for(NH_MS);
    CHECK((get(RCC_RSTSCKR) & 3) == 3 && entered() == V_RCC);
    set(RCC_INTR, LSIRDYF << 16);
    mret();
    set(RCC_RSTSCKR, 0);
    CHECK((get(RCC_RSTSCKR) & 3) == 0);
}

/* The only oscillator there is cannot be switched off, and reserved values are not taken in
 * silence. */
/* WCH's library enables and clears these interrupts by writing single bytes (ch32v00x_rcc.c). The
 * others keep their value. */
TEST(single_bytes) {
    enum { PLLRDYF = 1 << 4 };
    rig_play(0);
    set8(RCC_INTR + 1, PLLRDYF);
    CHECK(get(RCC_INTR) == PLLRDYF << 8 && get8(RCC_INTR + 1) == PLLRDYF);
    set(RCC_CTLR, HSION | TRIM | PLLON);
    run_for(NH_MS);
    CHECK(get8(RCC_INTR) == PLLRDYF && get16(RCC_INTR) == (PLLRDYF << 8 | PLLRDYF));
    CHECK(get8(RCC_CTLR + 3) == 3); /* PLLRDY, PLLON */
    set8(RCC_INTR + 2, PLLRDYF);
    CHECK(get(RCC_INTR) == PLLRDYF << 8);
}

TEST(what_cannot_be) {
    rig_start(NULL);
    set(RCC_CTLR, TRIM);
    fault("HSI is the only oscillator");
    set(RCC_CFGR0, 3);
    fault("SW in RCC_CFGR0 is set to 3");
}

int main(void) {
    RUN(after_a_reset);
    RUN(prescalers);
    RUN(pll);
    RUN(switch_before_the_pll_is_ready);
    RUN(wait_states);
    RUN(trimming_and_tolerance);
    RUN(changes_while_counting);
    RUN(interrupts_of_the_clock);
    RUN(single_bytes);
    RUN(what_cannot_be);
    puts("ok");
}
