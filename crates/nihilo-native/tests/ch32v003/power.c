/* power.c - start, reset pin, supply detector, standby and the current drawn. RM chapters 2, 3.2
 * and 15; DS chapter 3.3. */
#include "rig.h"

#include <stdio.h>

enum { RMVF = 1 << 24, PIN = 1 << 26, POWER = 1 << 27, SOFTWARE = 1 << 28, IWDG = 1 << 29, WWDG = 1 << 30 };
enum { PDDS = 1 << 1, PVDE = 1 << 4, PVDO = 1 << 2 };
enum { SLEEPDEEP = 1 << 2, WFITOWFE = 1 << 3, SEVONPEND = 1 << 4 };
enum { PVD_LINE = 1 << 8, AWU_LINE = 1 << 9 };

TEST(power_on) {
    rig_new(NULL);
    bench_power(b, true);
    CHECK(cpu()->asleep);
    CHECK_TIME(rig_wakes(), 0, 0);
    run_for(12 * NH_MS);
    CHECK(cpu()->asleep && bench_drives(b, PIN_PD4) == NH_Z);
    run_for(3 * NH_MS);
    CHECK(!cpu()->asleep && cpu()->pc == 0);
    /* RM 3.2.1 and 16.5: 12 ms until NRST counts, DS table 3-4: 1.5 ms before */
    CHECK_TIME(rig_resumes(), 13500 * NH_US, 10 * NH_NS);
    CHECK(get(RCC_RSTSCKR) == (POWER | PIN | SOFTWARE));
    set(RCC_RSTSCKR, RMVF);
    CHECK(get(RCC_RSTSCKR) == 0);
}

/* RAM and registers hold anything after power-on, and not all of it is 0. */
TEST(nothing_is_zero) {
    rig_start(NULL);
    int zeros = 0;
    for (uint32_t i = 0; i < 512; i++)
        zeros += get(0x20000000 + 4 * i) == 0;
    CHECK(zeros < 4);
    for (int i = 1; i < 16; i++)
        CHECK(cpu()->x[i] != 0);
}

TEST(nobody_has_programmed_it) {
    rig_new(BLANK);
    bench_power(b, true);
    run_for(NH_S);
    CHECK(cpu()->asleep);
    for (int pin = 0; pin < 20; pin++)
        CHECK(bench_drives(b, pin) == NH_Z);
}

static uint32_t cause_after(nh_time low) {
    set(RCC_RSTSCKR, RMVF);
    set(RCC_APB2PCENR, ON_PORT_C);
    set(PORT_C + CFGLR, 0x44444443);
    CHECK(bench_drives(b, PIN_PC0) == NH_LOW);
    bench_wire(b, PIN_PD7, NH_LOW);
    run_for(0);
    CHECK(cpu()->asleep && bench_drives(b, PIN_PC0) == NH_Z);
    run_for(low);
    CHECK(cpu()->asleep);
    nh_time up = bench_now(b);
    bench_wire(b, PIN_PD7, NH_Z);
    run_for(NH_MS);
    CHECK(!cpu()->asleep);
    CHECK_TIME(rig_resumes() - up, 300 * NH_US, 10 * NH_NS); /* DS table 3-4 */
    return get(RCC_RSTSCKR);
}

TEST(reset_pin) {
    rig_start(NULL);
    CHECK(cause_after(10 * NH_US) == PIN);
    CHECK(cause_after(10 * NH_MS) == PIN);
    rig_end();
    /* Held since before power-on */
    rig_new(NULL);
    bench_wire(b, PIN_PD7, NH_LOW);
    bench_power(b, true);
    run_for(50 * NH_MS);
    CHECK(cpu()->asleep);
    bench_wire(b, PIN_PD7, NH_Z);
    run_for(NH_MS);
    CHECK(!cpu()->asleep && (get(RCC_RSTSCKR) & POWER));
}

/* RM 2.4.1: the thresholds while VDD falls and rises, and what EXTI line 8 makes of them. */
TEST(supply_detector) {
    static const double levels[8][2] = {{2.85, 2.7}, {3.05, 2.9}, {3.3, 3.15}, {3.5, 3.3},
                                        {3.7, 3.5},  {3.9, 3.7},  {4.1, 3.9},  {4.4, 4.2}};
    rig_play(0);
    set(RCC_APB1PCENR, ON_PWR);
    set(EXTI_INTENR, PVD_LINE);
    set(EXTI_RTENR, PVD_LINE);
    enable(V_PVD);
    for (uint32_t i = 0; i < 8; i++) {
        bench_volts(b, PIN_VDD, 5);
        set(PWR_CTLR, i << 5 | PVDE);
        CHECK(get(PWR_CTLR) == (i << 5 | PVDE) && !(get(PWR_CSR) & PVDO));
        bench_volts(b, PIN_VDD, levels[i][1] + 0.01);
        run_for(NH_MS);
        CHECK(!(get(PWR_CSR) & PVDO) && entered() < 0);
        bench_volts(b, PIN_VDD, levels[i][1] - 0.01);
        run_for(NH_MS);
        CHECK((get(PWR_CSR) & PVDO) && entered() == V_PVD);
        set(EXTI_INTFR, PVD_LINE);
        mret();
        bench_volts(b, PIN_VDD, levels[i][0] - 0.01);
        run_for(NH_MS);
        CHECK(get(PWR_CSR) & PVDO);
        bench_volts(b, PIN_VDD, levels[i][0] + 0.01);
        run_for(NH_MS);
        CHECK(!(get(PWR_CSR) & PVDO) && entered() < 0);
        set(PWR_CTLR, 0);
    }
}

/* ---------------------------------------------------------------- standby */

static void into_standby(uint32_t sctlr) {
    set(RCC_APB1PCENR, get(RCC_APB1PCENR) | ON_PWR);
    set(PWR_CTLR, PDDS);
    set(PFIC_SCTLR, SLEEPDEEP | sctlr);
    wfi();
    CHECK(cpu()->asleep);
}

/* RM 2.3.3 and 2.3.4 */
TEST(standby_ends_by_the_wake_up_timer) {
    rig_play(0);
    set(FLASH_ACTLR, 1);
    set(RCC_CTLR, 1 | 16 << 3 | 1 << 24);
    run_for(NH_MS);
    set(RCC_CFGR0, 2);
    set(RCC_RSTSCKR, RMVF | 1);
    set(RCC_APB1PCENR, ON_PWR);
    set(RCC_APB2PCENR, ON_PORT_C);
    set(PORT_C + CFGLR, 0x44444443);
    set(PORT_C + BSHR, 1);
    run_for(NH_MS);
    CHECK(rig_hertz() > 47e6);
    set(EXTI_EVENR, AWU_LINE);
    set(EXTI_RTENR, AWU_LINE);
    set(PWR_AWUPSC, 13); /* 128 kHz / 4096 */
    set(PWR_AWUWR, 9);
    set(PWR_AWUCSR, 2);
    CHECK(get(PWR_AWUPSC) == 13 && get(PWR_AWUWR) == 9 && get(PWR_AWUCSR) == 2);
    set(STK_CTLR, 5);
    set(STK_CNTL, 0);
    nh_time before = bench_now(b);
    into_standby(WFITOWFE);
    CHECK_NEAR(bench_load(b, PIN_VDD), 9.1e-6, 1e-9);
    CHECK(bench_drives(b, PIN_PC0) == NH_HIGH);
    run_for(400 * NH_MS);
    CHECK(!cpu()->asleep);
    CHECK_TIME(rig_resumes() - before, 320 * NH_MS + 200 * NH_US, NH_US);
    /* Everything is still there, but the clock is HSI. */
    CHECK((get(RCC_CFGR0) & 15) == 0 && !(get(RCC_CTLR) & 1 << 24));
    CHECK_NEAR(rig_hertz(), 24e6, 1);
    CHECK_NEAR(get(STK_CNTL), 24e6 * 0.08, 24e6 * 0.0003); /* it did not count asleep */
    CHECK(get(RCC_RSTSCKR) == 3);
}

/* An input between the levels takes more than all the rest, an analog one and one with a pull do not. */
TEST(standby_with_an_input_that_hangs) {
    static const struct {
        uint32_t mode;
        double amps;
    } modes[] = {{4, 100e-6}, {8, 7.6e-6}, {0, 7.6e-6}, {1, 7.6e-6}, {5, 100e-6}};
    for (int i = 0; i < (int)(sizeof modes / sizeof *modes); i++) {
        rig_play(0);
        set(RCC_APB2PCENR, ON_PORT_C);
        set(PORT_C + CFGLR, 0x44444044 | modes[i].mode << 8);
        set(PORT_C + BSHR, 4); /* an open drain lets go */
        bench_hangs(b, PIN_PC2, true);
        bench_hangs(b, PIN_PD1, true); /* that of the debugger */
        into_standby(0);
        CHECK_NEAR(bench_load(b, PIN_VDD), modes[i].amps, 1e-9);
    }
}

TEST(standby_ends_by_a_pin) {
    rig_play(0);
    set(RCC_APB2PCENR, ON_PORT_C | ON_AFIO);
    set(AFIO_EXTICR, 2);
    set(EXTI_INTENR, 1);
    set(EXTI_RTENR, 1);
    enable(V_EXTI);
    into_standby(0);
    CHECK_NEAR(bench_load(b, PIN_VDD), 7.6e-6, 1e-9);
    run_for(NH_S);
    CHECK(cpu()->asleep);
    bench_wire(b, PIN_PC0, NH_HIGH);
    nh_time before = bench_now(b);
    run_for(NH_MS);
    CHECK(entered() == V_EXTI);
    CHECK_TIME(rig_resumes() - before, 200 * NH_US, 5 * NH_US);
}

/* Without PDDS it is an ordinary sleep: timers go on. */
TEST(deep_sleep_needs_both_bits) {
    rig_play(0);
    enable(V_SYSTICK);
    set(STK_CMPLR, 8000);
    set(STK_CTLR, 7);
    set(PFIC_SCTLR, SLEEPDEEP);
    wfi();
    CHECK(cpu()->asleep && bench_load(b, PIN_VDD) > 1e-4);
    run_for(2 * NH_MS);
    CHECK(entered() == V_SYSTICK);
}

/* ---------------------------------------------------------------- current */

static void clocks(bool on) {
    set(RCC_AHBPCENR, on ? 5 : 4);
    set(RCC_APB2PCENR, on ? ON_APB2 | 1 << 12 : 0);
    set(RCC_APB1PCENR, on ? ON_APB1 : 0);
}

static void draws(double volts, double run_on, double run_off, double sleep_on, double sleep_off) {
    bench_volts(b, PIN_VDD, volts);
    for (int on = 0; on < 2; on++) {
        clocks(!on);
        clocks(on);
        CHECK_NEAR(bench_load(b, PIN_VDD) * 1e3, on ? run_on : run_off, 0.005);
        set_csr(MSTATUS, 0);
        set(PFIC_SCTLR, WFITOWFE | SEVONPEND);
        wfi();
        CHECK(cpu()->asleep);
        if (volts < 4)
            CHECK_NEAR(bench_load(b, PIN_VDD) * 1e3, on ? sleep_on : sleep_off, 0.005);
        set(PFIC_SCTLR, 1 << 5);
        run_for(NH_MS);
        CHECK(!cpu()->asleep);
    }
}

/* DS tables 3-6 to 3-10, from HSI */
TEST(current) {
    rig_play(0);
    bench_pull_up(b, PIN_PC1);
    bench_pull_up(b, PIN_PC2);
    set(RCC_CFGR0, 2 << 4);
    draws(3.3, 2.4, 2.0, 1.0, 0.6);
    draws(5, 3.2, 2.8, 0, 0);
    set(RCC_CFGR0, 0);
    draws(3.3, 4.6, 3.5, 2.1, 1.0);
    draws(5, 5.7, 4.6, 0, 0);
    set(FLASH_ACTLR, 1);
    set(RCC_CTLR, 1 | 16 << 3 | 1 << 24);
    run_for(NH_MS);
    set(RCC_CFGR0, 2);
    run_for(NH_MS);
    draws(3.3, 6.4, 4.0, 4.1, 1.7);
    draws(5, 7.4, 5.1, 0, 0);
    set(RCC_CFGR0, 2 | 13 << 4); /* 750 kHz */
    draws(3.3, 1.1, 1.1, 0.5, 0.4);
}

TEST(current_of_the_converter) {
    rig_start(NULL);
    set(RCC_APB2PCENR, ON_ADC);
    double before = bench_load(b, PIN_VDD);
    set(ADC_CTLR2, 1);
    CHECK_NEAR(bench_load(b, PIN_VDD) - before, 370e-6, 1e-9); /* DS table 3-23 */
    set(ADC_CTLR2, 0);
    CHECK_NEAR(bench_load(b, PIN_VDD) - before, 0, 1e-9);
}

/* ------------------------------------------------------ words of the factory */

/* RM chapters 15 and 16.5 */
TEST(factory_words) {
    rig_start(NULL);
    CHECK(get16(ESIG_FLACAP) == 16);
    CHECK(get(ESIG_UNIID1) != get(ESIG_UNIID1 + 4) && get(ESIG_UNIID1) != 0xffffffff);
    CHECK(get(ESIG_UNIID1 + 8) == 0xffffffff);
    CHECK((get(0x1ffff7c4) & 0xffffff0f) == 0x00300500); /* the F4P6 */
    CHECK((get(0x1ffff7d4) & 0xff) == 16);
    for (uint32_t i = 0; i < 12; i += 2)
        CHECK((get16(0x1ffff800 + i) & 0xff) == (~get16(0x1ffff800 + i) >> 8 & 0xff));
    CHECK((get16(0x1ffff800) & 0xff) == 0xa5);
    get(0x1ffff000);
    fault("reading the boot loader is not modelled");
}

int main(void) {
    RUN(power_on);
    RUN(nothing_is_zero);
    RUN(nobody_has_programmed_it);
    RUN(reset_pin);
    RUN(supply_detector);
    RUN(standby_ends_by_the_wake_up_timer);
    RUN(standby_with_an_input_that_hangs);
    RUN(standby_ends_by_a_pin);
    RUN(deep_sleep_needs_both_bits);
    RUN(current);
    RUN(current_of_the_converter);
    RUN(factory_words);
    puts("ok");
}
