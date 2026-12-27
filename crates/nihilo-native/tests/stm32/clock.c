/* clock.c - what a program finds after a reset, oscillators, the PLL, wait states, the voltage of the
 * core and resets. RM chapters 3, 6 and 7. */
#include "rig.h"

#include <string.h>

#define DEMCR 0xe000edfcu
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u
#define AIRCR 0xe000ed0cu
enum { HSI = 1, HSE, PLL };

/* HCLK as the counter of the core sees it */
static double counted(void) {
    set(DEMCR, BIT(24));
    set(DWT_CTRL, get(DWT_CTRL) | 1);
    uint32_t from = get(DWT_CYCCNT);
    run_for(10 * NH_MS);
    return (get(DWT_CYCCNT) - from) * 100.0;
}

/* RM 7.2: HSI16 without a divider, RM 7.4.1 and 7.4.3 */
TEST(after_a_reset) {
    rig_start();
    CHECK_NEAR(counted(), 16e6, 200);
    CHECK(rig_wait() == 0); /* the cache for instructions is on, RM 5.7.1 */
    CHECK(get(RCC_CR) == 0x500);
    CHECK(get(RCC_CFGR) == 5);
    CHECK(get(RCC_PLLCFGR) == 0x1000);
    CHECK(get(FLASH_ACR) == 0x40601);
    set_bits(RCC_APB1ENR, BIT(28));
    CHECK(get(PWR_CR1) == 0x200 && get(PWR_CR5) == 0x100);
}

/* RM 7.4.3, HPRE */
TEST(dividers) {
    static const int by[] = {1, 1, 1, 1, 1, 1, 1, 1, 2, 4, 8, 16, 64, 128, 256, 512};
    rig_start();
    for (uint32_t code = 0; code < 16; code++) {
        set(RCC_CFGR, code << 4 | HSI);
        CHECK_NEAR(rig_hertz(), 16e6 / by[code], 1);
        CHECK_NEAR(counted(), 16e6 / by[code], 200);
    }
}

TEST(at_full_speed) {
    rig_start();
    rig_fast();
    CHECK_NEAR(counted(), 170e6, 1e3);
    /* The clock that is in use stays. */
    clear_bits(RCC_CR, BIT(24));
    expect_fault("cannot be switched off");
    CHECK(get(RCC_CR) & BIT(24));
}

/* DS table 21 has 2.6 mA at 16 MHz and more than eight times as much at 170 MHz. */
TEST(current) {
    rig_start();
    double slow = bench_load(b, PIN_VDD);
    CHECK_NEAR(slow, 2.6e-3, 0.4e-3);
    rig_fast();
    CHECK(bench_load(b, PIN_VDD) > 8 * slow);
    double busy = bench_load(b, PIN_VDD);
    wfi();
    CHECK(bench_load(b, PIN_VDD) < busy / 2);
}

/* RM table 29: 34 MHz for each wait state in boost mode, 30 MHz in normal mode */
TEST(too_few_wait_states) {
    rig_start();
    rig_fast();
    set(FLASH_ACR, 0x700 | 3);
    expect_fault("needs 4");
    rig_start();
    set(RCC_PLLCFGR, 2 | 3 << 4 | 75 << 8 | BIT(24));
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    set(FLASH_ACR, 0x700 | 4);
    set(RCC_CFGR, PLL);
    run_for(NH_US);
    CHECK_NEAR(rig_hertz(), 150e6, 500);
    no_fault();
}

/* DS 3.1: the cache hides the wait states; without it the core waits. */
TEST(without_a_cache) {
    rig_start();
    set(FLASH_ACR, 2);
    CHECK(rig_wait() == 2);
    CHECK(rig_fill() == 0);
    set(FLASH_ACR, BIT(9) | 2);
    CHECK(rig_wait() == 0 && rig_fill() == 2);
    set(FLASH_ACR, 4);
    CHECK(rig_wait() == 4 && rig_fill() == 0);
    no_fault();
    set(FLASH_ACR, 5);
    expect_fault("without the caches of the flash");
}

/* What is missing comes with one read of 64 bits; ICRST and DCRST empty the caches, which have to be off (RM 5.3.4 and
 * 5.7.1). */
TEST(with_a_cache) {
    rig_start();
    CHECK(rig_fill() == 1 && rig_data_fill() == 1);
    rig_fast();
    CHECK(rig_fill() == 4 && rig_data_fill() == 4 && rig_data_wait() == 0);
    rig_fetches();
    clear_bits(FLASH_ACR, BIT(9));
    CHECK(rig_cached());
    set_bits(FLASH_ACR, BIT(11));
    CHECK(!rig_cached() && rig_data_cached());
    clear_bits(FLASH_ACR, BIT(11));
    set_bits(FLASH_ACR, BIT(9));
    clear_bits(FLASH_ACR, BIT(10));
    CHECK(rig_data_fill() == 0 && rig_data_wait() == 4 && rig_wait() == 0 && rig_fill() == 4);
    set_bits(FLASH_ACR, BIT(12));
    CHECK(!rig_data_cached());
    no_fault();
    set_bits(FLASH_ACR, BIT(10));
    expect_fault("reset while it is on");
}

/* RM 6.1.5: 170 MHz only in boost mode */
TEST(too_fast_for_the_voltage) {
    rig_start();
    set(FLASH_ACR, 0x700 | 4);
    set(RCC_PLLCFGR, 2 | 3 << 4 | 80 << 8 | BIT(24));
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    set(RCC_CFGR, 8 << 4 | PLL); /* it is SYSCLK that is limited */
    run_for(NH_US);
    expect_fault("allows 150 MHz");
}

/* DS table 45 */
TEST(limits_of_the_pll) {
    rig_start();
    set(RCC_PLLCFGR, 2 | 3 << 4 | 100 << 8 | BIT(24));
    set_bits(RCC_CR, BIT(24));
    expect_fault("400 MHz");
    set(RCC_PLLCFGR, 2 | 1 << 4 | 20 << 8 | BIT(24));
    expect_fault("only while the PLL is off");
}

/* RM 7.2.7: the switch waits until the clock is there. */
/* RM0440 7.4.23 (p. 325), RM0444 5.4.19: the clocks of RCC_xSMENR are a matter of a core that sleeps. Real programs
 * clear bits of blocks that they do not need then, long before they sleep. */
TEST(clocks_of_a_sleeping_core) {
    uint32_t smenr = RCC_APB1ENR + 0x10 + 0x10 * (RCC_APB1ENR == RCC_ + 0x58);
    rig_start();
    CHECK(get(smenr) & BIT(28));
    clear_bits(smenr, BIT(28) | BIT(4)); /* PWR and TIM6 */
    CHECK(!(get(smenr) & (BIT(28) | BIT(4))));
    set_bits(RCC_APB1ENR, BIT(28));
    wfi();
    no_fault(); /* nobody misses the clock of PWR */
    rig_start();
    clear_bits(smenr, BIT(4));
    set_bits(RCC_APB1ENR, BIT(4));
    no_fault();
    wfi();
    expect_fault("stops while the core sleeps");
}

/* RM0440 6.4.2 to 6.4.4 and 6.4.8: thresholds of a detector that is off, what wakes from Standby, and pulls before APC
 * in PWR_CR3 stay as they are written and do nothing yet. */
TEST(power_in_advance) {
    static const struct {
        uint32_t at, value;
    } words[] = {{0x04, 0x0e}, {0x08, 0x8001}, {0x0c, 0x01}, {0x20, 0x0002}, {0x24, 0x0001}};
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    for (int i = 0; i < 5; i++) {
        set(0x40007000u + words[i].at, words[i].value);
        CHECK(get(0x40007000u + words[i].at) == words[i].value);
    }
    no_fault();
    set_bits(0x40007008u, BIT(10));
    expect_fault("PWR_PUCRx");
    /* APC with no pull to apply */
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    set_bits(0x40007008u, BIT(10));
    CHECK(get(0x40007008u) & BIT(10));
    no_fault();
    set(0x40007028u, 4); /* PWR_PUCRB */
    expect_fault("PWR_PUCRx");
}

/* RM 6.2.2, 6.4.2 and 6.4.6; the thresholds from DS table 19 of either chip, typical */
#define PWR_CR2 0x40007004u
#define SYSCFG_CFGR2 0x4001001cu
#ifdef BIG
#define PIN_PVD_IN PIN_PA10
#else
#define PIN_PVD_IN PIN_PB7
#endif
enum { PVDE = BIT(0), PVDO = BIT(11), PVDL = BIT(2), PVD_LINE = BIT(16), PVD = 1 };
static bool too_low(void) {
    return get(PWR_SR2) & PVDO;
}
TEST(supply_detector) {
    static const double falls[] = {2.05, 2.20, 2.36, 2.52, 2.64, 2.81, 2.90};
    static const double rises[] = {2.15, 2.31, 2.46, 2.61, 2.74, 2.91, 2.98};
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    enable(PVD);
    set_bits(EXTI_IMR1, PVD_LINE);
    set(EXTI_RTSR1, PVD_LINE); /* PVDO rises when VDD falls */
    for (uint32_t level = 0; level < 7; level++) {
        bench_volts(b, PIN_VDD, 3.3);
        set(PWR_CR2, level << 1 | PVDE);
        CHECK(!too_low() && get(PWR_CR2) == (level << 1 | PVDE));
        bench_volts(b, PIN_VDD, falls[level] + 0.005);
        run_for(50 * NH_US);
        CHECK(!too_low() && entered() == NO_HANDLER);
        bench_volts(b, PIN_VDD, falls[level] - 0.005);
        run_for(50 * NH_US);
        CHECK(entered() == PVD && too_low());
        set(EXTI_PR1, PVD_LINE);
        leave();
        bench_volts(b, PIN_VDD, rises[level] - 0.005);
        CHECK(too_low());
        bench_volts(b, PIN_VDD, rises[level] + 0.005);
        CHECK(!too_low()); /* whoever asks is told at once */
        run_for(50 * NH_US);
        CHECK(entered() == NO_HANDLER);
    }
    /* The other edge, and off. */
    set(EXTI_RTSR1, 0);
    set(EXTI_FTSR1, PVD_LINE);
    bench_volts(b, PIN_VDD, 2.5);
    run_for(50 * NH_US);
    CHECK(too_low() && entered() == NO_HANDLER);
    bench_volts(b, PIN_VDD, 3.3);
    run_for(50 * NH_US);
    CHECK(entered() == PVD);
    set(EXTI_PR1, PVD_LINE);
    leave();
    set(PWR_CR2, 0);
    bench_volts(b, PIN_VDD, 2.0);
    run_for(50 * NH_US);
    CHECK(!too_low());
    no_fault();
    set(PWR_CR2, BIT(6)); /* PVME1 */
    expect_fault("PVM");
}
/* PLS = 7: a pin against the internal reference, 1.212 V */
TEST(detector_with_a_pin) {
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    bench_volts(b, PIN_PVD_IN, 1.25);
    set(PWR_CR2, 7 << 1 | PVDE);
    CHECK(!too_low());
    bench_volts(b, PIN_PVD_IN, 1.17);
    CHECK(too_low());
    bench_volts(b, PIN_PVD_IN, 1.25);
    CHECK(!too_low());
    no_fault();
}
/* RM 10.2.8 (PVDL), 29.3.18 and 29.6.5: no timer drives anything while the supply is too low, and the detector cannot
 * be changed any more. */
TEST(detector_stops_the_outputs) {
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    set_bits(RCC_APB2ENR, BIT(0) | BIT(11));
    set(TIM1 + 0x44, BIT(15) | BIT(12) | BIT(13)); /* MOE, BKE, BKP */
    set(TIM1 + 0x60, 0);                           /* no pin trips it */
    set(PWR_CR2, 6 << 1 | PVDE);
    bench_volts(b, PIN_VDD, 2.8);
    run_for(50 * NH_US);
    CHECK(too_low() && get(TIM1 + 0x44) & BIT(15)); /* not connected */
    bench_volts(b, PIN_VDD, 3.3);
    CHECK(!too_low());
    set(SYSCFG_CFGR2, PVDL);
    run_for(50 * NH_US);
    CHECK(get(TIM1 + 0x44) & BIT(15) && !(get(TIM1 + 0x10) & BIT(13)));
    bench_volts(b, PIN_VDD, 2.8);
    run_for(50 * NH_US);
    CHECK(!(get(TIM1 + 0x44) & BIT(15)) && get(TIM1 + 0x10) == (BIT(13) | (get(TIM1 + 0x10) & 1)));
    set_bits(TIM1 + 0x44, BIT(15)); /* while it lasts neither the flag goes nor MOE comes */
    set(TIM1 + 0x10, 0);
    CHECK(!(get(TIM1 + 0x44) & BIT(15)) && get(TIM1 + 0x10) & BIT(13));
    bench_volts(b, PIN_VDD, 3.3);
    run_for(50 * NH_US);
    set(TIM1 + 0x10, 0);
    set_bits(TIM1 + 0x44, BIT(15));
    CHECK(get(TIM1 + 0x44) & BIT(15) && !(get(TIM1 + 0x10) & BIT(13)));
    no_fault();
    set(PWR_CR2, 0);
    CHECK(get(PWR_CR2) == (6 << 1 | PVDE));
    expect_fault("PVDL");
}

/* RM0440 7.4.3 reserves SW = 0, and ChibiOS writes it on every G4 before it switches the PLL on. */
TEST(no_source_chosen) {
    rig_start();
    set(RCC_CFGR, 0);
    CHECK((get(RCC_CFGR) & 12) == HSI << 2);
    no_fault();
}

TEST(crystals) {
    rig_new();
    bench_param(b, PARAM_HSE, 24e6);
    bench_power(b, true);
    run_for(NH_MS);
    CHECK(rig_runs());
    set_bits(RCC_CR, BIT(16));
    set(RCC_CFGR, HSE);
    CHECK((get(RCC_CFGR) & 12) == HSI << 2);
    CHECK_NEAR(rig_hertz(), 16e6, 1);
    CHECK(wait_bits(RCC_CFGR, 12, HSE << 2, 10 * NH_MS));
    CHECK_NEAR(rig_hertz(), 24e6, 1);

    rig_start(); /* and without a crystal it never comes */
    set_bits(RCC_CR, BIT(16));
    CHECK(!wait_bits(RCC_CR, BIT(17), BIT(17), 100 * NH_MS));
    CHECK(strstr(bench_log(b), "no crystal"));
}

/* The oscillator of a specimen is off by some part, and everything with it. */
/* RM 7.2.9 and 29.3.18: a crystal that breaks while the PLL lives on it */
static void crystal_breaks(bool watched, bool pll) {
    rig_new();
    bench_param(b, PARAM_HSE, 8e6);
    bench_param(b, PARAM_HSE_LASTS, 10e-3);
    rig_on();
    if (pll) {
        set_bits(RCC_CR, BIT(16));
        CHECK(wait_bits(RCC_CR, BIT(17), BIT(17), 10 * NH_MS));
        set(RCC_PLLCFGR, 3 | 1 << 4 | 32 << 8 | BIT(24)); /* 8 MHz / 2 * 32 / 2 */
        set(FLASH_ACR, 0x700 | 4);
        set_bits(RCC_CR, BIT(24));
        CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
        set(RCC_CFGR, PLL);
        CHECK(wait_bits(RCC_CFGR, 12, 12, NH_MS));
    } else {
        set_bits(RCC_CR, BIT(16));
        CHECK(wait_bits(RCC_CR, BIT(17), BIT(17), 10 * NH_MS));
    }
    if (!pll) {
        set(RCC_CFGR, HSE);
        CHECK(wait_bits(RCC_CFGR, 12, HSE << 2, NH_MS));
    }
    if (watched)
        set_bits(RCC_CR, BIT(19));
    clear_bits(RCC_CR, BIT(19));
    CHECK(!(get(RCC_CR) & BIT(19)) == !watched); /* only a reset clears it */
    set_bits(RCC_APB2ENR, BIT(11));
    set(TIM1 + 0x20, 1);                           /* CC1E */
    set(TIM1 + 0x18, 0x50);                        /* high */
    set(TIM1 + 0x44, BIT(15) | BIT(12) | BIT(13)); /* MOE, BKE */
    set(TIM1 + 0x60, 0);                           /* no pin trips it */
    CHECK(get(TIM1 + 0x44) & BIT(15));
    run_to(9999 * NH_US);
    CHECK(get(RCC_CR) & BIT(17));
    run_to(10001 * NH_US);
}
TEST(watched_crystal) {
    for (int pll = 0; pll < 2; pll++) {
        crystal_breaks(true, pll);
        CHECK(entered() == -14); /* NMI */
        CHECK(!(get(RCC_CR) & (BIT(16) | BIT(17))));
        CHECK(!(get(RCC_CR) & (BIT(24) | BIT(25))));
        CHECK((get(RCC_CFGR) & 15) == 5);
        CHECK_NEAR(rig_hertz(), 16e6, 1);
        CHECK(get(TIM1 + 0x10) & BIT(13));
        CHECK(!(get(TIM1 + 0x44) & BIT(15)));
        CHECK(get(RCC_CIFR) & BIT(8));
        set(RCC_CICR, BIT(8));
        CHECK(!(get(RCC_CIFR) & BIT(8)));
        leave();
        CHECK(entered() == NO_HANDLER);
        set_bits(RCC_CR, BIT(16)); /* it does not come back */
        CHECK(!wait_bits(RCC_CR, BIT(17), BIT(17), 20 * NH_MS));
        rig_end();
    }
}
TEST(crystal_that_nobody_watches) {
    crystal_breaks(false, true);
    expect_fault("nothing watches it");
    CHECK(entered() == NO_HANDLER);
}

/* RM 7.4.3, MCOSEL and MCOPRE, and DS table 13: PA8 */
TEST(clock_at_a_pin) {
    rig_start_with(8e6);
    rig_fast();
    set_bits(RCC_CR, BIT(16));
    CHECK(wait_bits(RCC_CR, BIT(17), BIT(17), 5 * NH_MS));
    set_bits(RCC_ + 0x98, 1); /* HSI48 */
    set_bits(RCC_CSR, 1);
    run_for(NH_MS);
    CHECK(bench_pulses(b, PIN_PA8).hertz == 0);
    pin_function(A, 8, 0);
    CHECK(!bench_level(b, PIN_PA8));
    static const double from[] = {0, 170e6, 0, 16e6, 8e6, 170e6, 32e3, 0, 48e6};
    uint32_t cfgr = get(RCC_CFGR);
    for (uint32_t source = 0; source < 9; source++) {
        for (uint32_t by = 0; source != 2 && by < 5; by++) {
            set(RCC_CFGR, cfgr | source << 24 | by << 28);
            bench_train is = bench_pulses(b, PIN_PA8);
            double hertz = from[source] / (1 << by);
            if (hertz > 1e8) {
                expect_fault("above 100 MHz");
                hertz = 0;
            }
            CHECK_NEAR(is.hertz, hertz, 1e-6 * from[source]);
            CHECK(!is.hertz || is.duty == 0.5);
        }
    }
    /* It follows its source: SYSCLK goes back to HSI16, and the crystal goes off. */
    set(RCC_CFGR, cfgr | 1 << 24 | 4u << 28);
    CHECK_NEAR(bench_pulses(b, PIN_PA8).hertz, 170e6 / 16, 10);
    set(RCC_CFGR, (get(RCC_CFGR) & ~3u) | HSI);
    CHECK(wait_bits(RCC_CFGR, 3 << 2, HSI << 2, NH_US));
    CHECK_NEAR(bench_pulses(b, PIN_PA8).hertz, 1e6, 1);
    set(RCC_CFGR, HSI | 4 << 24);
    CHECK_NEAR(bench_pulses(b, PIN_PA8).hertz, 8e6, 8);
    clear_bits(RCC_CR, BIT(16));
    CHECK(bench_pulses(b, PIN_PA8).hertz == 0);
    no_fault();
    set(RCC_CFGR, HSI | 2 << 24);
    expect_fault("reserved");
}

TEST(clock_error) {
    rig_start();
    bench_stimulus(b, STIM_CLOCK_ERROR, 0.01);
    CHECK_NEAR(counted(), 16.16e6, 200);
    rig_new();
    bench_stimulus(b, STIM_CLOCK_ERROR, 0.01);
    bench_power(b, true);
    run_for(NH_MS);
    set(FLASH_ACR, 0x700 | 4);
    set(RCC_PLLCFGR, 2 | 3 << 4 | 75 << 8 | BIT(24));
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    set(RCC_CFGR, PLL);
    run_for(NH_US);
    CHECK_NEAR(rig_hertz(), 151.5e6, 500); /* the limit is meant for the nominal value */
}

/* RM 7.1.2 and 7.4.28: a reset pulls NRST down for 20 us and leaves its reason. */
TEST(resets) {
    rig_start();
    CHECK(get(RCC_CSR) == (BIT(26) | BIT(27)));
    set(RCC_CSR, BIT(23));
    CHECK(get(RCC_CSR) == 0);
    set(RCC_AHB2ENR, 1);
    set(MODER(A), 0xabfffffd);
    set(0x20000100, 0x12345678);
    CHECK(bench_level(b, PIN_PG10));
    set(AIRCR, 0x05fa0004);
    CHECK(!bench_level(b, PIN_PG10));
    CHECK(!rig_runs());
    run_for(19 * NH_US);
    CHECK(!bench_level(b, PIN_PG10));
    run_for(2 * NH_US);
    CHECK(bench_level(b, PIN_PG10));
    run_for(NH_MS);
    CHECK(rig_runs());
    CHECK(get(RCC_CSR) == (BIT(26) | BIT(28)));
    CHECK(get(RCC_AHB2ENR) == 0);
    CHECK(get(0x20000100) == 0x12345678);

    set(RCC_CSR, BIT(23));
    bench_wire(b, PIN_PG10, NH_LOW);
    run_for(NH_MS);
    CHECK(!rig_runs());
    bench_wire(b, PIN_PG10, NH_Z);
    run_for(NH_MS);
    CHECK(rig_runs());
    CHECK(get(RCC_CSR) == BIT(26));
}

/* RM 2.6 */
TEST(boot_pin) {
    rig_new();
    bench_wire(b, PIN_PB8, NH_HIGH);
    bench_power(b, true);
    run_for(10 * NH_MS);
    CHECK(!rig_runs());
    expect_fault("BOOT0");
}

/* 47.6.1 */
TEST(identity) {
    rig_start();
#ifdef BIG
    CHECK((get(0xe0042000) & 0xfff) == 0x469);
#else
    CHECK((get(0xe0042000) & 0xfff) == 0x468);
#endif
    CHECK(get(0xe0042000) >> 28 == 2);
    /* ChibiOS halts its timer along with the core, RM 47.16.4. */
    set_bits(0xe0042008, 1);
    CHECK(get(0xe0042008) == 1);
    set(0xe0042004, 7);
    CHECK(get(0xe0042004) == 7);
    no_fault();
    set(0xe0042000, 1);
    expect_fault("not modelled");
}

int main(void) {
    RUN(after_a_reset);
    RUN(dividers);
    RUN(at_full_speed);
    RUN(current);
    RUN(too_few_wait_states);
    RUN(without_a_cache);
    RUN(with_a_cache);
    RUN(too_fast_for_the_voltage);
    RUN(limits_of_the_pll);
    RUN(clocks_of_a_sleeping_core);
    RUN(power_in_advance);
    RUN(supply_detector);
    RUN(detector_with_a_pin);
    RUN(detector_stops_the_outputs);
    RUN(no_source_chosen);
    RUN(crystals);
    RUN(watched_crystal);
    RUN(crystal_that_nobody_watches);
    RUN(clock_at_a_pin);
    RUN(clock_error);
    RUN(resets);
    RUN(boot_pin);
    RUN(identity);
    return verdict();
}
