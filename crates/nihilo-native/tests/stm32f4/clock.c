/* clock.c - what a program finds after a reset, oscillators, the PLL, wait states, the voltage of the
 * core and resets. RM chapters 3, 5 and 7. */
#include "rig.h"

#include <string.h>

#define DEMCR 0xe000edfcu
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u
#define AIRCR 0xe000ed0cu
#define DBGMCU 0xe0042000u
#define FLASH 0x40023c00u
enum { HSI, HSE, PLL };
#define PLLON BIT(24)
#define PLLRDY BIT(25)

/* HCLK as the counter of the core sees it */
static double counted(void) {
    set(DEMCR, BIT(24));
    set(DWT_CTRL, get(DWT_CTRL) | 1);
    uint32_t from = get(DWT_CYCCNT);
    run_for(10 * NH_MS);
    return (get(DWT_CYCCNT) - from) * 100.0;
}

/* RM 7.2.6, 7.3.1 to 7.3.4, 7.3.10, 7.3.21, 3.9.1, 5.4.1 */
TEST(after_a_reset) {
    rig_start();
    CHECK_NEAR(counted(), 16e6, 200);
    CHECK(rig_wait() == 0);
    CHECK((get(RCC_CR) & 0xffff00ff) == 0x83);
    CHECK(get(RCC_PLLCFGR) == 0x24003010);
    CHECK(get(RCC_CFGR) == 0 && get(RCC_CIR) == 0);
    CHECK(get(RCC_AHB1ENR) == 0x00100000 && get(RCC_APB1ENR) == 0 && get(RCC_APB2ENR) == 0);
    CHECK(get(RCC_CSR) == 0x0e000000);
    CHECK(get(FLASH_ACR) == 0);
    set_bits(RCC_APB1ENR, BIT(28));
    CHECK(get(PWR_CR) == 0x4000 && get(PWR_CSR) == 0x4000);
}

/* RM 7.3.3, HPRE */
TEST(dividers) {
    static const int by[] = {1, 1, 1, 1, 1, 1, 1, 1, 2, 4, 8, 16, 64, 128, 256, 512};
    rig_start();
    for (uint32_t code = 0; code < 16; code++) {
        set(RCC_CFGR, code << 4);
        CHECK_NEAR(rig_hertz(), 16e6 / by[code], 1);
        CHECK_NEAR(counted(), 16e6 / by[code], 200);
    }
}

TEST(at_full_speed) {
    rig_start();
    rig_fast();
    CHECK_NEAR(counted(), 168e6, 1e3);
    CHECK(rig_wait() == 0);
    /* The clock that is in use stays. */
    clear_bits(RCC_CR, PLLON);
    expect_fault("cannot be switched off");
    CHECK(get(RCC_CR) & PLLON);
    /* DS table 14 */
    set(RCC_CFGR, 4 << 10 | 4 << 13 | PLL);
    expect_fault("PCLK1 is 84 MHz");
    set(RCC_CFGR, 5 << 10 | 0 << 13 | PLL);
    expect_fault("PCLK2 168 MHz");
}

/* DS tables 20 and 22: 5 mA at 16 MHz, 40 mA at 168 MHz and 12 mA in sleep */
TEST(current) {
    rig_start();
    CHECK_NEAR(bench_load(b, PIN_VDD), 5e-3, 1e-6);
    rig_fast();
    CHECK_NEAR(bench_load(b, PIN_VDD), 40e-3, 1e-6);
    wfi();
    CHECK_NEAR(bench_load(b, PIN_VDD), 12e-3, 1e-6);
}

/* RM 7.3.18: the bits count while the core sleeps, and only for a block that is on. */
static void sleeps_without_wwdg(void) {
    enum { WWDG_BIT = 1 << 11, LPENR = RCC_APB1ENR + 0x20 };
    uint32_t all = get(LPENR);
    set(LPENR, all & ~(uint32_t)WWDG_BIT);
    CHECK(get(LPENR) == (all & ~(uint32_t)WWDG_BIT));
    no_fault();
    wfi();
}

TEST(block_that_sleeps) {
    rig_start();
    set(RCC_APB1ENR, 1 << 11);
    sleeps_without_wwdg();
    expect_fault("a block whose clock is on and stops while the core sleeps");
}

TEST(block_that_is_off_anyway) {
    rig_start();
    sleeps_without_wwdg();
    no_fault();
}

/* RM table 11 */
TEST(too_few_wait_states) {
    rig_start();
    rig_fast();
    set(FLASH_ACR, 0x700 | 4);
    expect_fault("with 4 wait states");
    rig_start();
    set(RCC_PLLCFGR, 16 | 300 << 6 | 7 << 24); /* 150 MHz */
    set_bits(RCC_CR, PLLON);
    CHECK(wait_bits(RCC_CR, PLLRDY, PLLRDY, NH_MS));
    set(FLASH_ACR, 0x700 | 4);
    set(RCC_CFGR, 5 << 10 | 4 << 13 | PLL);
    run_for(NH_US);
    CHECK_NEAR(rig_hertz(), 150e6, 500);
    no_fault();
    /* The same at 2.5 V: 24 MHz for each */
    bench_volts(b, PIN_VDD, 2.5);
    set(FLASH_ACR, 0x700 | 4);
    expect_fault("only 120 MHz are allowed");
    set(FLASH_ACR, 0x700 | 6);
    no_fault();
}

/* DS 3.2: the cache hides the wait states; without it the core waits. */
TEST(without_a_cache) {
    rig_start();
    set(FLASH_ACR, 5);
    CHECK(rig_wait() == 2);
    set(FLASH_ACR, BIT(9) | 5);
    CHECK(rig_wait() == 0);
}

/* RM 5.4.1 and 3.5.1: 144 MHz in scale 2 */
TEST(too_fast_for_the_voltage) {
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    set(PWR_CR, 0);
    CHECK(get(PWR_CSR) == 0);
    CHECK(wait_bits(PWR_CSR, BIT(14), BIT(14), NH_MS));
    set(FLASH_ACR, 0x700 | 5);
    set(RCC_PLLCFGR, 8 | 168 << 6 | 7 << 24);
    set_bits(RCC_CR, PLLON);
    CHECK(wait_bits(RCC_CR, PLLRDY, PLLRDY, NH_MS));
    set(RCC_CFGR, 5 << 10 | 4 << 13 | PLL);
    run_for(NH_US);
    expect_fault("scale 2 of the regulator allows 144 MHz");
}

/* DS table 36 and RM 7.3.2 */
TEST(limits_of_the_pll) {
    rig_start();
    set(RCC_PLLCFGR, 8 | 250 << 6 | 7 << 24);
    set_bits(RCC_CR, PLLON);
    expect_fault("500 MHz");
    set(RCC_PLLCFGR, 8 | 168 << 6 | 7 << 24);
    expect_fault("only while the PLL is off");
    clear_bits(RCC_CR, PLLON);
    set(RCC_PLLCFGR, 4 | 100 << 6 | 7 << 24);
    set_bits(RCC_CR, PLLON);
    expect_fault("gets 4.00 MHz");
    clear_bits(RCC_CR, PLLON);
    set(RCC_PLLCFGR, 16 | 40 << 6 | 7 << 24);
    set_bits(RCC_CR, PLLON);
    expect_fault("PLLN = 40");
}

/* RM 7.2.6: the switch waits until the clock is there. */
TEST(crystals) {
    rig_start_with(25e6);
    set_bits(RCC_CR, BIT(16));
    set(RCC_CFGR, HSE);
    CHECK((get(RCC_CFGR) & 12) == HSI << 2);
    CHECK_NEAR(rig_hertz(), 16e6, 1);
    CHECK(wait_bits(RCC_CFGR, 12, HSE << 2, 10 * NH_MS));
    CHECK_NEAR(rig_hertz(), 25e6, 1);
    /* 25 / 25 * 336 / 2: the PLL may be told before its input is there. */
    rig_start_with(25e6);
    set(FLASH_ACR, 0x700 | 5);
    set(RCC_PLLCFGR, 25 | 336 << 6 | 7 << 24 | BIT(22));
    set_bits(RCC_CR, BIT(16) | PLLON);
    set(RCC_CFGR, 5 << 10 | 4 << 13 | PLL);
    CHECK(wait_bits(RCC_CFGR, 12, PLL << 2, 10 * NH_MS));
    CHECK_NEAR(rig_hertz(), 168e6, 500);

    rig_start(); /* and without a crystal it never comes */
    set_bits(RCC_CR, BIT(16));
    CHECK(!wait_bits(RCC_CR, BIT(17), BIT(17), 100 * NH_MS));
    CHECK(strstr(bench_log(b), "no crystal"));
}

/* RM 26.3.6: a read of RTC_TR holds the calendar until RTC_DR is read. */
static uint32_t seconds(void) {
    enum { RTC = 0x40002800 };
    uint32_t time = get(RTC);
    get(RTC + 4);
    return (time >> 4 & 7) * 10 + (time & 15);
}

/* DS table 33: up to 2 s until it runs. RM 7.1.3: a reset of the system leaves it alone, also while it starts;
 * RM 26.3.1: 128 times 256 of its periods make a second. */
TEST(slow_crystal) {
    enum { SYSRESETREQ = 0x05fa0004, LSERDY = 2, FROM_LSE = 0x8101 }; /* RTCEN, RTCSEL and LSEON */
    for (int early = 0; early < 2; early++) {
        rig_new();
        bench_param(b, PARAM_LSE, 32768);
        rig_on();
        set_bits(RCC_APB1ENR, BIT(28));
        set_bits(PWR_CR, BIT(8));
        set(RCC_BDCR, FROM_LSE);
        run_for(NH_S);
        CHECK(!(get(RCC_BDCR) & LSERDY));
        if (early)
            set(AIRCR, SYSRESETREQ);
        run_for(NH_S + 50 * NH_MS);
        CHECK(get(RCC_BDCR) == (FROM_LSE | LSERDY));
        if (!early)
            set(AIRCR, SYSRESETREQ);
        run_for(NH_MS);
        CHECK(get(RCC_BDCR) == (FROM_LSE | LSERDY));
        /* It has begun at 2 s, so it is somewhere before the middle of its first second. */
        CHECK(seconds() == 0);
        run_for(7 * NH_S);
        CHECK(seconds() == 7);
        no_fault();
    }
    rig_start(); /* and without a crystal it never comes */
    set_bits(RCC_APB1ENR, BIT(28));
    set_bits(PWR_CR, BIT(8));
    set(RCC_BDCR, 1);
    run_for(3 * NH_S);
    CHECK(!(get(RCC_BDCR) & LSERDY));
    CHECK(strstr(bench_log(b), "LSE is switched on, but the board has no crystal"));
}

/* RM 5.2.3, 5.4.1 and 5.4.2; the thresholds from DS table 19, typical */
TEST(supply_detector) {
    enum { PVDE = BIT(4), PVDO = BIT(2), LINE = BIT(16), PVD = 1 };
    static const double falls[] = {2.04, 2.19, 2.35, 2.51, 2.66, 2.84, 2.93, 3.03};
    static const double rises[] = {2.14, 2.30, 2.45, 2.60, 2.76, 2.93, 3.03, 3.14};
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    enable(PVD);
    set_bits(EXTI_IMR, LINE);
    set(EXTI_RTSR, LINE); /* PVDO rises when VDD falls */
    for (uint32_t level = 0; level < 8; level++) {
        bench_volts(b, PIN_VDD, 3.3);
        set(PWR_CR, level << 5 | PVDE);
        CHECK(!(get(PWR_CSR) & PVDO) && get(PWR_CR) == (level << 5 | PVDE));
        bench_volts(b, PIN_VDD, falls[level] + 0.005);
        run_for(50 * NH_US);
        CHECK(!(get(PWR_CSR) & PVDO) && entered() == NO_HANDLER);
        bench_volts(b, PIN_VDD, falls[level] - 0.005);
        run_for(50 * NH_US);
        CHECK(entered() == PVD && get(PWR_CSR) & PVDO);
        set(EXTI_PR, LINE);
        leave();
        bench_volts(b, PIN_VDD, rises[level] - 0.005);
        CHECK(get(PWR_CSR) & PVDO);
        bench_volts(b, PIN_VDD, rises[level] + 0.005);
        CHECK(!(get(PWR_CSR) & PVDO)); /* whoever asks is told at once */
        run_for(50 * NH_US);
        CHECK(entered() == NO_HANDLER);
    }
    /* The other edge, and off. */
    set(EXTI_RTSR, 0);
    set(EXTI_FTSR, LINE);
    bench_volts(b, PIN_VDD, 2.5);
    run_for(50 * NH_US);
    CHECK(get(PWR_CSR) & PVDO && entered() == NO_HANDLER);
    bench_volts(b, PIN_VDD, 3.3);
    run_for(50 * NH_US);
    CHECK(entered() == PVD);
    set(EXTI_PR, LINE);
    leave();
    set(PWR_CR, 0);
    bench_volts(b, PIN_VDD, 2.0);
    run_for(50 * NH_US);
    CHECK(!(get(PWR_CSR) & PVDO));
    no_fault();
}

/* RM 5.1.2, 5.4.2 and 7.1.3: the 4 KiB beside the calendar, and their regulator */
TEST(backup_ram) {
    enum { DBP = BIT(8), BRR = BIT(3), BRE = BIT(9), BKPSRAM = 0x40024000, SYSRESETREQ = 0x05fa0004 };
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    get(BKPSRAM);
    expect_fault("BKPSRAM is used while its clock is off");
    set_bits(RCC_AHB1ENR, BIT(18));
    CHECK(get(RCC_AHB1ENR) & BIT(18));
    set(BKPSRAM, get(BKPSRAM) ^ 1);
    expect_fault("while DBP in PWR_CR protects it");
    set_bits(PWR_CSR, BRE);
    expect_fault("while DBP in PWR_CR protects it");
    CHECK(!(get(PWR_CSR) & BRE));
    set_bits(PWR_CR, DBP);
    set(BKPSRAM, 0x11223344);
    set(BKPSRAM + 0xffc, 0x55667788);
    set8(BKPSRAM + 1, 0xaa);
    CHECK(get(BKPSRAM) == 0x1122aa44 && get(BKPSRAM + 0xffc) == 0x55667788);
    CHECK(get(BKPSRAM) == 0x1122aa44 && get(BKPSRAM + 0xffc) == 0x55667788);
    set_bits(PWR_CSR, BRE);
    CHECK((get(PWR_CSR) & (BRE | BRR)) == BRE);
    CHECK(wait_bits(PWR_CSR, BRR, BRR, NH_MS));
    no_fault();
    /* A reset of the chip leaves both alone, one of the domain only the memory. */
    set(AIRCR, SYSRESETREQ);
    run_for(NH_MS);
    set_bits(RCC_APB1ENR, BIT(28));
    set_bits(RCC_AHB1ENR, BIT(18));
    CHECK((get(PWR_CSR) & (BRE | BRR)) == (BRE | BRR) && get(BKPSRAM) == 0x1122aa44);
    set_bits(PWR_CR, DBP);
    set(RCC_BDCR, BIT(16));
    set(RCC_BDCR, 0);
    CHECK(!(get(PWR_CSR) & (BRE | BRR)) && get(BKPSRAM) == 0x1122aa44);
    no_fault();
    set_bits(PWR_CSR, BIT(8));
    expect_fault("the pin WKUP (EWUP in PWR_CSR) is not modelled");
    /* It has no reset of its own. */
    set(RCC_AHB1RSTR, BIT(18));
    CHECK(get(BKPSRAM) == 0x1122aa44);
}

/* RM 7.3.4: a flag for each oscillator that is ready */
TEST(interrupt) {
    rig_start();
    enable(5);
    set(RCC_CIR, BIT(12)); /* PLLRDYIE */
    set(RCC_PLLCFGR, 8 | 168 << 6 | 7 << 24);
    set_bits(RCC_CR, PLLON);
    CHECK(entered() == NO_HANDLER);
    run_for(NH_MS);
    CHECK(entered() == 5 && get(RCC_CIR) == (BIT(12) | BIT(4)));
    set(RCC_CIR, BIT(12) | BIT(20));
    leave();
    CHECK(entered() == NO_HANDLER && get(RCC_CIR) == BIT(12));
}

/* The oscillator of a specimen is off by some part, and everything with it. */
/* RM 7.2.7 and 17.4.18: a crystal that breaks while SYSCLK comes from it, directly or through the PLL */
static void crystal_breaks(bool watched, bool pll) {
    rig_new();
    bench_param(b, PARAM_HSE, 8e6);
    bench_param(b, PARAM_HSE_LASTS, 10e-3);
    rig_on();
    set_bits(RCC_CR, BIT(16));
    CHECK(wait_bits(RCC_CR, BIT(17), BIT(17), 5 * NH_MS));
    if (pll) {
        set(RCC_PLLCFGR, 4 | 64 << 6 | 7 << 24 | BIT(22)); /* 8 MHz / 4 * 64 / 2 */
        set(FLASH_ACR, 0x700 | 2);
        set_bits(RCC_CR, PLLON);
        CHECK(wait_bits(RCC_CR, PLLRDY, PLLRDY, NH_MS));
        set(RCC_CFGR, 4 << 10 | PLL);
    } else {
        set(RCC_CFGR, HSE);
    }
    CHECK(wait_bits(RCC_CFGR, 12, pll ? PLL << 2 : HSE << 2, NH_MS));
    CHECK_NEAR(rig_hertz(), pll ? 64e6 : 8e6, 500);
    set_bits(RCC_CR, BIT(19));
    CHECK(get(RCC_CR) & BIT(19));
    if (!watched)
        clear_bits(RCC_CR, BIT(19));
    CHECK(!(get(RCC_CR) & BIT(19)) == !watched);
    set_bits(RCC_APB2ENR, BIT(0) | BIT(1));
    for (uint32_t tim = 0x40010000; tim <= 0x40010400; tim += 0x400) { /* TIM1, TIM8 */
        set(tim + 0x20, 1);                                            /* CC1E */
        set(tim + 0x18, 0x50);                                         /* high */
        set(tim + 0x44, BIT(15) | BIT(12) | BIT(13));                  /* MOE, BKE, and BKP: no pin trips it */
        CHECK(get(tim + 0x44) & BIT(15));
    }
    run_to(9999 * NH_US);
    CHECK(get(RCC_CR) & BIT(17));
    CHECK(entered() == NO_HANDLER);
    run_to(10001 * NH_US);
}
TEST(watched_crystal) {
    for (int pll = 0; pll < 2; pll++) {
        crystal_breaks(true, pll);
        CHECK(entered() == -14); /* NMI */
        CHECK(!(get(RCC_CR) & (BIT(16) | BIT(17) | PLLON | PLLRDY)));
        CHECK((get(RCC_CFGR) & 15) == 0);
        CHECK_NEAR(rig_hertz(), 16e6, 1);
        for (uint32_t tim = 0x40010000; tim <= 0x40010400; tim += 0x400) {
            CHECK(get(tim + 0x10) & BIT(7));
            CHECK(!(get(tim + 0x44) & BIT(15)));
        }
        CHECK(get(RCC_CIR) & BIT(7));
        set(RCC_CIR, BIT(23));
        CHECK(!(get(RCC_CIR) & BIT(7)));
        leave();
        CHECK(entered() == NO_HANDLER);
        set_bits(RCC_CR, BIT(16)); /* it does not come back */
        CHECK(!wait_bits(RCC_CR, BIT(17), BIT(17), 20 * NH_MS));
        no_fault();
        rig_end();
    }
}
TEST(crystal_that_nobody_watches) {
    crystal_breaks(false, true);
    expect_fault("nothing watches it");
    CHECK(entered() == NO_HANDLER);
    CHECK(get(0x40010044) & BIT(15));
}

TEST(clock_error) {
    rig_start();
    bench_stimulus(b, STIM_CLOCK_ERROR, 0.04);
    CHECK_NEAR(counted(), 16.64e6, 200);
    rig_fast_off(0.04); /* the limits are meant for the nominal value */
}

/* RM 7.1.1, 7.1.2 and 7.3.21: a reset pulls NRST down for 20 us and leaves its reason. */
TEST(resets) {
    rig_start();
    set(RCC_CSR, BIT(24));
    CHECK(get(RCC_CSR) == 0);
    set_bits(RCC_AHB1ENR, 1);
    set(MODER(A), 0xa8000001);
    set(0x20000100, 0x12345678);
    set(0x10000100, 0x9abcdef0);
    /* DBGMCU: what goes on while a debugger halts the core outlives a reset (RM 38.16.3). */
    CHECK((get(DBGMCU) & 0xfff) == 0x413);
    set(DBGMCU + 0xc, 0xffffffff);
    CHECK(get(DBGMCU + 0xc) == 0x70003);
    CHECK(bench_level(b, PIN_NRST));
    set(AIRCR, 0x05fa0004);
    CHECK(!bench_level(b, PIN_NRST));
    CHECK(!rig_runs());
    run_for(19 * NH_US);
    CHECK(!bench_level(b, PIN_NRST));
    run_for(2 * NH_US);
    CHECK(bench_level(b, PIN_NRST));
    run_for(NH_MS);
    CHECK(rig_runs());
    CHECK(get(RCC_CSR) == (BIT(26) | BIT(28)));
    CHECK(get(RCC_AHB1ENR) == BIT(20));
    CHECK(get(DBGMCU + 0xc) == 0x70003);
    CHECK(get(0x20000100) == 0x12345678 && get(0x10000100) == 0x9abcdef0);

    set(RCC_CSR, BIT(24));
    bench_wire(b, PIN_NRST, NH_LOW);
    run_for(NH_MS);
    CHECK(!rig_runs());
    bench_wire(b, PIN_NRST, NH_Z);
    run_for(NH_MS);
    CHECK(rig_runs());
    CHECK(get(RCC_CSR) == BIT(26));
}

/* RM table 2 */
/* RM 3.6.4: without the standard sequence nothing is written, and a flag says so. */
TEST(stray_write) {
    rig_start();
    uint32_t was = get(0x08000010);
    CHECK(get(FLASH + 0x10) == 0x80000000 && get(FLASH + 0xc) == 0);
    set(0x08000010, ~was);
    set(0x00000010, ~was);
    CHECK(get(0x08000010) == was && get(FLASH + 0xc) == BIT(7));
    set(FLASH + 0xc, BIT(7));
    CHECK(get(FLASH + 0xc) == 0);
}

TEST(boot_pin) {
    rig_new();
    bench_wire(b, PIN_BOOT0, NH_HIGH);
    bench_power(b, true);
    run_for(10 * NH_MS);
    CHECK(!rig_runs());
    expect_fault("BOOT0");
}

/* RM0090 7.3.17: RCC_APB1LPENR is a matter of a core that sleeps, and of blocks whose clock is on. */
TEST(clocks_of_a_sleeping_core) {
    uint32_t lpenr = RCC_APB1ENR + 0x20;
    rig_start();
    clear_bits(lpenr, BIT(28) | BIT(4)); /* PWR and TIM6 */
    CHECK(!(get(lpenr) & (BIT(28) | BIT(4))));
    set_bits(RCC_APB1ENR, BIT(28));
    wfi();
    no_fault();
    rig_start();
    clear_bits(lpenr, BIT(4));
    set_bits(RCC_APB1ENR, BIT(4));
    no_fault();
    wfi();
    expect_fault("stops while the core sleeps");
}

int main(void) {
    RUN(after_a_reset);
    RUN(dividers);
    RUN(at_full_speed);
    RUN(current);
    RUN(block_that_sleeps);
    RUN(block_that_is_off_anyway);
    RUN(too_few_wait_states);
    RUN(without_a_cache);
    RUN(too_fast_for_the_voltage);
    RUN(limits_of_the_pll);
    RUN(crystals);
    RUN(slow_crystal);
    RUN(watched_crystal);
    RUN(crystal_that_nobody_watches);
    RUN(interrupt);
    RUN(supply_detector);
    RUN(backup_ram);
    RUN(clock_error);
    RUN(resets);
    RUN(stray_write);
    RUN(boot_pin);
    RUN(clocks_of_a_sleeping_core);
    return verdict();
}
