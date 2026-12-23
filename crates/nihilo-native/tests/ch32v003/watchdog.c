/* watchdog.c - IWDG and WWDG. RM chapters 4 and 5. */
#include "rig.h"

#include <stdio.h>

enum { RMVF = 1 << 24, BY_IWDG = 1 << 29, BY_WWDG = 1 << 30 };
#define TICK (NH_S / 128000) /* of LSI */

static uint32_t cause(void) {
    return get(RCC_RSTSCKR) & 0xfc000000;
}

static void start(void) {
    rig_start(NULL);
    set(RCC_RSTSCKR, RMVF);
    set(RCC_APB2PCENR, ON_PORT_C); /* gone after a reset */
}

static bool was_reset(void) {
    return get(RCC_APB2PCENR) == 0;
}

/* The order of RM 4.2.1, as WCH's library has it. */
static void iwdg(uint32_t prescaler, uint32_t reload) {
    set16(IWDG_CTLR, 0x5555);
    set16(IWDG_PSCR, prescaler);
    set16(IWDG_CTLR, 0x5555);
    set16(IWDG_RLDR, reload);
    set16(IWDG_CTLR, 0xaaaa);
    set16(IWDG_CTLR, 0xcccc);
}

/* Timeout: (reload + 1) * prescaler / LSI. The values take 5 ticks to arrive, and
 * LSI 80 us to start (DS table 3-12). */
TEST(iwdg_timeouts) {
    static const int by[] = {4, 8, 16, 32, 64, 128, 256, 256};
    for (uint32_t code = 0; code < 8; code++) {
        start();
        iwdg(code, 99);
        nh_time timeout = 100 * (nh_time)by[code] * TICK, late = 80 * NH_US + 5 * TICK;
        nh_time begin = bench_now(b);
        run_to(begin + late + timeout - TICK);
        CHECK(!was_reset());
        CHECK((get(RCC_RSTSCKR) & 2) && get16(IWDG_PSCR) == code && get16(IWDG_RLDR) == 99);
        run_to(begin + late + timeout + NH_US);
        CHECK(was_reset());
        run_for(NH_MS);
        CHECK(!cpu()->asleep && cause() == BY_IWDG);
        rig_end();
    }
}

TEST(iwdg_is_fed) {
    start();
    iwdg(0, 99); /* 3.125 ms */
    for (int i = 0; i < 20; i++) {
        run_for(3 * NH_MS);
        CHECK(!was_reset());
        set16(IWDG_CTLR, 0xaaaa);
    }
    run_for(4 * NH_MS);
    CHECK(was_reset() && cause() == BY_IWDG);
}

/* DS table 3-12: the slow oscillator has 100 to 150 kHz. */
TEST(iwdg_at_the_edges_of_its_clock) {
    static const double hertz[] = {100e3, 150e3};
    for (int i = 0; i < 2; i++) {
        start();
        bench_stimulus(b, STIM_SLOW_CLOCK, hertz[i]);
        iwdg(3, 999);
        nh_time tick = (nh_time)(NH_S / hertz[i]), begin = bench_now(b) + 80 * NH_US + 5 * tick;
        run_to(begin + 32000 * tick - tick);
        CHECK(!was_reset());
        run_to(begin + 32000 * tick + NH_US);
        CHECK(was_reset());
        rig_end();
    }
    /* A quarter of the time at 128 kHz, the rest at 100 kHz */
    start();
    iwdg(3, 999);
    nh_time begin = bench_now(b) + 80 * NH_US + 5 * TICK;
    run_to(begin + 8000 * TICK);
    bench_stimulus(b, STIM_SLOW_CLOCK, 100e3);
    run_to(begin + 8000 * TICK + 239 * NH_MS);
    CHECK(!was_reset());
    run_for(2 * NH_MS);
    CHECK(was_reset());
}

TEST(iwdg_rules) {
    start();
    set16(IWDG_PSCR, 1);
    fault("need the key 0x5555");
    set16(IWDG_CTLR, 0x5555);
    set16(IWDG_RLDR, 7);
    CHECK(get16(IWDG_STATR) == 2);
    /* Nothing arrives as long as LSI is off. */
    run_for(NH_S);
    CHECK(get16(IWDG_STATR) == 2);
    get16(IWDG_RLDR);
    fault("is read before its last value has arrived");
    set16(IWDG_RLDR, 8);
    fault("is written again before its last value has arrived");
    set(RCC_RSTSCKR, 1);
    run_for(NH_MS);
    CHECK(get16(IWDG_STATR) == 0 && get16(IWDG_RLDR) == 7);
    set16(IWDG_CTLR, 0xaaaa); /* locks again */
    set16(IWDG_RLDR, 9);
    fault("need the key 0x5555");
    set16(IWDG_CTLR, 0x1234);
    fault("does not know the key 0x1234");
}

/* RM 2.3.3: it goes on in standby and ends it by a reset. */
TEST(iwdg_in_standby) {
    start();
    iwdg(3, 999); /* 250 ms */
    set(RCC_APB1PCENR, ON_PWR);
    set(PWR_CTLR, 2);
    set(PFIC_SCTLR, 1 << 2 | 1 << 3 | 1 << 4); /* SLEEPDEEP, WFITOWFE, SEVONPEND */
    wfi();
    CHECK(cpu()->asleep);
    run_for(240 * NH_MS);
    CHECK(cpu()->asleep);
    run_for(20 * NH_MS);
    CHECK(!cpu()->asleep && cpu()->pc == 0 && cause() == BY_IWDG);
}

/* ------------------------------------------------------------------- WWDG */

enum { WDGA = 1 << 7, EWI = 1 << 9 };

/* RM 5.2.1: 4096 * 2^WDGTB cycles of HCLK (8 MHz here) a step, reset at 0x3f */
TEST(wwdg_timeouts) {
    for (uint32_t base = 0; base < 4; base++) {
        start();
        set(RCC_APB1PCENR, ON_WWDG);
        nh_time step = 512 * NH_US << base;
        set16(WWDG_CFGR, base << 7 | 0x7f);
        CHECK(get16(WWDG_CFGR) == (base << 7 | 0x7f));
        set16(WWDG_CTLR, WDGA | 0x50);
        run_for(17 * step - 10 * NH_US);
        CHECK(!was_reset() && get16(WWDG_CTLR) == (WDGA | 0x40) && get16(WWDG_STATR) == 1);
        run_for(20 * NH_US);
        CHECK(was_reset());
        run_for(NH_MS);
        CHECK(cause() == BY_WWDG);
        rig_end();
    }
}

TEST(wwdg_window) {
    start();
    set(RCC_APB1PCENR, ON_WWDG);
    set16(WWDG_CFGR, 0x50);
    set16(WWDG_CTLR, WDGA | 0x60);
    run_for(16 * 512 * NH_US + NH_US);
    CHECK((get16(WWDG_CTLR) & 0x7f) == 0x50);
    set16(WWDG_CTLR, 0x60); /* the window is open; WDGA stays */
    CHECK(!was_reset() && get16(WWDG_CTLR) == (WDGA | 0x60));
    run_for(15 * 512 * NH_US);
    set16(WWDG_CTLR, 0x60); /* too early */
    CHECK(was_reset());
    rig_end();
    start();
    set(RCC_APB1PCENR, ON_WWDG);
    set16(WWDG_CTLR, WDGA | 0x3f); /* bit 6 is clear */
    CHECK(was_reset());
    run_for(NH_MS);
    CHECK(cause() == BY_WWDG);
}

TEST(wwdg_warns) {
    rig_play(0);
    set(RCC_APB1PCENR, ON_WWDG);
    enable(V_WWDG);
    set16(WWDG_CFGR, EWI | 0x7f);
    set16(WWDG_CTLR, WDGA | 0x42);
    /* The steps go on in time with HCLK, whenever the counter is written. */
    for (int i = 1; i <= 5; i++) {
        nh_time warning = 13500 * NH_US + (nh_time)(2 * i) * 512 * NH_US;
        run_to(warning - NH_US);
        CHECK(entered() < 0);
        run_to(warning + NH_US);
        CHECK(entered() == V_WWDG && get16(WWDG_CTLR) == (WDGA | 0x40));
        set16(WWDG_CTLR, 0x42);
        set16(WWDG_STATR, 0);
        mret();
        CHECK(entered() < 0 && get16(WWDG_STATR) == 0);
    }
    run_for(3 * 512 * NH_US);
    CHECK(get(RCC_APB1PCENR) == 0);
}

/* RM 5.2.1: without its clock it stands still. */
TEST(wwdg_without_clock) {
    start();
    set(RCC_APB1PCENR, ON_WWDG);
    set16(WWDG_CTLR, WDGA | 0x41);
    set(RCC_APB1PCENR, 0);
    run_for(NH_S);
    CHECK(!was_reset());
    set(RCC_APB1PCENR, ON_WWDG);
    run_for(600 * NH_US);
    CHECK(!was_reset());
    run_for(600 * NH_US);
    CHECK(was_reset());
}

int main(void) {
    RUN(iwdg_timeouts);
    RUN(iwdg_is_fed);
    RUN(iwdg_at_the_edges_of_its_clock);
    RUN(iwdg_rules);
    RUN(iwdg_in_standby);
    RUN(wwdg_timeouts);
    RUN(wwdg_window);
    RUN(wwdg_warns);
    RUN(wwdg_without_clock);
    puts("ok");
}
