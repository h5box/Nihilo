/* clock.c - what a program finds after a reset, oscillators, the PLL, wait states, the voltage of the core and
 * Deepsleep: chapters 3 and 4 of the reference manual, and the errata sheet. */
#include "rig.h"

#include <string.h>

#define AIRCR 0xe000ed0cu
#define SCR_CORE 0xe000ed10u
enum { HICK, HEXT, PLL };
#define PLLEN BIT(24)
#define PLLSTBL BIT(25)

/* Table 4-1 and 5-6, sections 3.7, 6.3 and 24.4 */
TEST(after_a_reset) {
    rig_start();
    CHECK_NEAR(rig_hertz(), 8e6, 1);
    CHECK((get(CRM_CTRL) & 0xffff00ff) == 0x83);
    CHECK(get(CRM_PLLCFG) == 0x00033002);
    CHECK(get(CRM_CFG) == 0x40000000 && get(CRM_CLKINT) == 0);
    CHECK(get(CRM_AHBEN1) == 0 && get(CRM_APB1EN) == 0 && get(CRM_APB2EN) == 0);
    CHECK(get(CRM_CTRLSTS) == 0x0c000000);
    CHECK(get(CRM_MISC1) == 0x000f1000 && get(CRM_MISC2) == 0x0380500d);
    CHECK(get(FLASH_PSR) == 0x1f0 && get(FLASH_CTRL) == 0x80 && get(FLASH_STS) == 0);
    set_bits(CRM_APB1EN, BIT(28));
    CHECK(get(PWC_CTRL) == 0 && get(PWC_LDOOV) == 0x12);
    set(CRM_AHBEN1, 0x27);
    CHECK(get(CFGR(A)) == 0xebffffff && get(CFGR(B)) == 0xffffffbf);
    CHECK(get(CFGR(C)) == 0xffffffff && get(CFGR(F)) == 0xffffffff);
    CHECK(get(PULL(A)) == 0x24000000 && get(PULL(B)) == 0);
    CHECK(get(DEBUG_IDCODE) == 0x700221c0 && get(DEBUG_SER_ID) == 0x1900);
    CHECK((get(0x1ffff7e0) & 0xffff) == 128);
    no_fault();
}

/* Table 4-1 has a one for each block that there is. */
TEST(blocks_that_sleep) {
    rig_start();
    CHECK((get(CRM_AHBLPEN1) | 0x18000) == 0x00419027); /* the memories have no enable here */
    CHECK(get(CRM_APB1LPEN) == 0x32624836);
    CHECK(get(CRM_APB2LPEN) == 0x00075311);
}

/* Section 4.3.3, AHBDIV; 4.3.17 and 4.3.18, HICK on its way to SCLK */
TEST(dividers) {
    static const int by[] = {1, 1, 1, 1, 1, 1, 1, 1, 2, 4, 8, 16, 64, 128, 256, 512};
    rig_start();
    for (uint32_t code = 0; code < 16; code++) {
        set(CRM_CFG, code << 4);
        CHECK_NEAR(rig_hertz(), 8e6 / by[code], 1);
    }
    set(CRM_CFG, 0);
    set(FLASH_PSR, 0x151);
    set(CRM_MISC1, 0x000f1000 | BIT(14));
    CHECK_NEAR(rig_hertz(), 48e6, 5);
    set(CRM_MISC2, 0x0380500d | 4 << 16);
    CHECK_NEAR(rig_hertz(), 3e6, 5);
    no_fault();
}

TEST(at_full_speed) {
    rig_start();
    rig_fast();
    no_fault();
    CHECK(rig_wait() == 2); /* the estimate of soc/clock.c */
    clear_bits(CRM_CTRL, PLLEN);
    expect_fault("cannot be switched off");
    CHECK(get(CRM_CTRL) & PLLEN);
    /* Table 14 of the datasheet: 90 MHz for APB3 */
    set(CRM_MISC2, 0x0380000d);
    expect_fault("PCLK3 is 180 MHz");
    set(CRM_MISC2, 0x0380400d);
    no_fault();
    /* 5.9.1: 32 MHz for each wait state and one more */
    set(FLASH_PSR, 0x154);
    expect_fault("only 160 MHz are allowed");
}

/* Table 14 of the datasheet: 150 MHz at 1.2 V, which is what a program finds */
TEST(too_fast_for_the_voltage) {
    rig_start();
    set(FLASH_PSR, 0x155);
    set(CRM_PLLCFG, 1 | 90 << 6 | 2 << 16);
    set_bits(CRM_CTRL, PLLEN);
    CHECK(wait_bits(CRM_CTRL, PLLSTBL, PLLSTBL, NH_MS));
    set(CRM_CFG, PLL);
    run_for(NH_US);
    expect_fault("with 1.2 V from the regulator only 150 MHz");
}

/* 3.5: the voltage changes only while SCLK does without the PLL. */
TEST(voltage_under_the_pll) {
    rig_start();
    set(FLASH_PSR, 0x155);
    set(CRM_PLLCFG, 1 | 100 << 6 | 3 << 16); /* 100 MHz */
    set_bits(CRM_CTRL, PLLEN);
    CHECK(wait_bits(CRM_CTRL, PLLSTBL, PLLSTBL, NH_MS));
    set(CRM_CFG, PLL);
    run_for(NH_US);
    CHECK_NEAR(rig_hertz(), 100e6, 500);
    set_bits(CRM_APB1EN, BIT(28));
    no_fault();
    set(PWC_LDOOV, 0x13);
    expect_fault("while SCLK comes from the PLL");
}

/* 4.1.1 */
TEST(limits_of_the_pll) {
    rig_start();
    set(CRM_PLLCFG, 1 | 130 << 6 | 2 << 16);
    set_bits(CRM_CTRL, PLLEN);
    expect_fault("1040 MHz");
    set(CRM_PLLCFG, 1 | 90 << 6 | 2 << 16);
    expect_fault("only while the PLL is off");
    clear_bits(CRM_CTRL, PLLEN);
    set(CRM_PLLCFG, 5 | 90 << 6 | 2 << 16);
    set_bits(CRM_CTRL, PLLEN);
    expect_fault("gets 1.60 MHz");
    clear_bits(CRM_CTRL, PLLEN);
    set(CRM_PLLCFG, 1 | 30 << 6 | 2 << 16);
    set_bits(CRM_CTRL, PLLEN);
    expect_fault("PLL_NS = 30");
}

/* The example of 4.1.1: 25 MHz * 144 / (5 * 4) = 180 MHz */
TEST(crystals) {
    rig_start_with(25e6);
    set_bits(CRM_APB1EN, BIT(28));
    set(PWC_LDOOV, 0x13);
    run_for(100 * NH_US);
    set(FLASH_PSR, 0x155);
    set(CRM_PLLCFG, 5 | 144 << 6 | 2 << 16 | BIT(22));
    set_bits(CRM_CTRL, BIT(16) | PLLEN);
    set(CRM_CFG, PLL);
    CHECK((get(CRM_CFG) & 12) == HICK << 2);
    CHECK(wait_bits(CRM_CFG, 12, PLL << 2, 10 * NH_MS));
    CHECK_NEAR(rig_hertz(), 180e6, 500);
    no_fault();
    rig_start_with(8e6);
    set_bits(CRM_CTRL, BIT(16));
    set(CRM_CFG, HEXT);
    CHECK(wait_bits(CRM_CFG, 12, HEXT << 2, 10 * NH_MS));
    set(CRM_MISC2, 0x0380500d | 3 << 19);
    CHECK_NEAR(rig_hertz(), 1e6, 1);
    rig_start(); /* and without a crystal it never comes */
    set_bits(CRM_CTRL, BIT(16));
    CHECK(!wait_bits(CRM_CTRL, BIT(17), BIT(17), 100 * NH_MS));
    CHECK(strstr(bench_log(b), "no crystal"));
}

/* Tables 20 and 21 of the datasheet, with HICK and all peripherals off */
TEST(current) {
    rig_start();
    CHECK_NEAR(bench_load(b, PIN_VDD), 1.59e-3, 1e-6);
    rig_fast();
    CHECK_NEAR(bench_load(b, PIN_VDD), 25.1e-3, 1e-6);
    wfi();
    CHECK_NEAR(bench_load(b, PIN_VDD), 12.5e-3, 1e-6);
}

/* Table 24 of the datasheet: 275 uA; table 33: 480 us until it goes on, with HICK */
TEST(deepsleep) {
    rig_start();
    bench_wire(b, PIN_PA0, NH_LOW);
    rig_fast();
    clear_bits(CFGR(A), 3);
    set(EXINT_INTEN, 1);
    set(EXINT_POLCFG1, 1);
    enable(6);
    set_bits(SCR_CORE, 4);
    wfi();
    run_for(10 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VDD), 275e-6, 1e-7);
    bench_wire(b, PIN_PA0, NH_HIGH);
    run_for(NH_MS);
    CHECK_NEAR(rig_late(), 480 * NH_US + 13 * 125 * NH_NS, 10 * NH_NS); /* and the way into the handler at 8 MHz */
    CHECK(entered() == 6);
    CHECK_NEAR(rig_hertz(), 8e6, 1);
    no_fault();
}

/* Errata sheet, 1.1.2 */
TEST(deepsleep_with_a_divided_clock) {
    rig_start();
    set(CRM_CFG, 8 << 4);
    set_bits(SCR_CORE, 4);
    wfi();
    expect_fault("a real one never wakes");
}

/* Errata sheet, 1.2.2 */
static void back_to_hick(nh_time waits) {
    rig_start_with(8e6);
    set_bits(CRM_CTRL, BIT(16));
    CHECK(wait_bits(CRM_CTRL, BIT(17), BIT(17), 5 * NH_MS));
    set_bits(CRM_CFG, 1);
    CHECK(wait_bits(CRM_CFG, 0xc, 4, NH_MS));
    clear_bits(CRM_CTRL, 1);
    run_for(NH_MS);
    set_bits(CRM_CTRL, 1);
    CHECK(wait_bits(CRM_CTRL, 2, 2, 5 * NH_US));
    run_for(waits);
    clear_bits(CRM_CFG, 1);
    CHECK(wait_bits(CRM_CFG, 0xc, 0, NH_MS));
}
TEST(hick_says_too_early_that_it_is_ready) {
    back_to_hick(10 * NH_US);
    no_fault();
    rig_end();
    back_to_hick(0);
    expect_fault("ES 1.2.2");
}

int main(void) {
    RUN(after_a_reset);
    RUN(blocks_that_sleep);
    RUN(dividers);
    RUN(at_full_speed);
    RUN(too_fast_for_the_voltage);
    RUN(voltage_under_the_pll);
    RUN(limits_of_the_pll);
    RUN(crystals);
    RUN(current);
    RUN(deepsleep);
    RUN(deepsleep_with_a_divided_clock);
    RUN(hick_says_too_early_that_it_is_ready);
    return verdict();
}
