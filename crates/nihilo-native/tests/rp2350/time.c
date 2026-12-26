/* time.c - TIMER0 and TIMER1, the watchdog, and the timer of the RISC-V architecture. DS 12.8, 12.9, 3.1.8. */
#include "rig.h"

enum { IRQ_TIMER0_0 = 0, IRQ_TIMER1_2 = 6, IRQ_MTIMECMP = 29, R_TIMER0 = 23, R_TIMER1 = 24 };
#define SIO_MTIME_CTRL 0xd00001a4u
#define SIO_MTIME 0xd00001b0u
#define SIO_MTIMEH 0xd00001b4u
#define SIO_MTIMECMP 0xd00001b8u
#define SIO_MTIMECMPH 0xd00001bcu

static void ready(void) {
    rig_start();
    rig_fast();
    unreset(BIT(R_TIMER0) | BIT(R_TIMER1));
}

TEST(counts_microseconds) {
    ready();
    uint32_t from = get(TIMER0_ + TIMERAWL);
    run_for(1234 * NH_US);
    CHECK(get(TIMER0_ + TIMERAWL) - from == 1234);
    /* TIMELR keeps the upper half for TIMEHR; written, the lower half waits for the upper. */
    set(TIMER0_ + TIMELW, 0xfffffff0);
    set(TIMER0_ + TIMEHW, 7);
    uint32_t low = get(TIMER0_ + TIMELR);
    CHECK(low == 0xfffffff0);
    run_for(20 * NH_US);
    CHECK(get(TIMER0_ + TIMEHR) == 7);
    CHECK(get(TIMER0_ + TIMERAWH) == 8 && get(TIMER0_ + TIMERAWL) == 4);
    set(TIMER0_ + PAUSE, 1);
    run_for(NH_MS);
    CHECK(get(TIMER0_ + TIMERAWL) == 4);
    /* TIMER1 with SOURCE = 1 counts clk_sys. */
    set(TIMER1_ + SOURCE, 1);
    from = get(TIMER1_ + TIMERAWL);
    run_for(100 * NH_US);
    CHECK_NEAR(get(TIMER1_ + TIMERAWL) - from, 15000, 1);
}

TEST(alarms_fire_once) {
    ready();
    enable(IRQ_TIMER0_0);
    enable(IRQ_TIMER1_2);
    set(TIMER0_ + INTE, 1);
    set(TIMER1_ + INTE, BIT(2));
    set(TIMER0_ + ALARM0, get(TIMER0_ + TIMERAWL) + 50);
    set(TIMER1_ + ALARM0 + 8, get(TIMER1_ + TIMERAWL) + 500);
    CHECK(get(TIMER0_ + ARMED) == 1 && get(TIMER1_ + ARMED) == BIT(2));
    run_for(49 * NH_US);
    CHECK(entered() == NO_HANDLER);
    run_for(NH_US);
    CHECK(entered() == IRQ_TIMER0_0);
    CHECK(get(TIMER0_ + ARMED) == 0 && get(TIMER0_ + INTS) == 1);
    set(TIMER0_ + INTR, 1);
    leave();
    CHECK(entered() == NO_HANDLER);
    /* Writing ARMED takes an alarm back. */
    set(TIMER1_ + ARMED, BIT(2));
    run_for(NH_MS);
    CHECK(entered() == NO_HANDLER);
    /* One that lies in the past waits for the counter to come round. */
    set(TIMER0_ + ALARM0, get(TIMER0_ + TIMERAWL) - 1);
    run_for(10 * NH_MS);
    CHECK(get(TIMER0_ + ARMED) == 1);
}

TEST(watchdog_resets) {
    ready();
    set(PSM_WDSEL, 0x1ffffff & ~(BIT(2) | BIT(3)));
    set(WATCHDOG_SCRATCH(3), 0x12345678);
    set(WATCHDOG_LOAD, 1000);
    on(WATCHDOG_CTRL, BIT(30));
    for (int i = 0; i < 10; i++) {
        run_for(900 * NH_US);
        CHECK((get(WATCHDOG_CTRL) & 0xffffff) == 100);
        set(WATCHDOG_LOAD, 1000);
    }
    CHECK(rig_hertz() > 149e6);
    CHECK(get(WATCHDOG_REASON) == 0);
    run_for(1001 * NH_US);
    CHECK(!rig_runs());
    run_for(5 * NH_MS);
    CHECK(rig_runs());
    CHECK(get(WATCHDOG_REASON) == 1);
    CHECK(get(WATCHDOG_SCRATCH(3)) == 0x12345678);
    CHECK(get(POWMAN_CHIP_RESET) & BIT(28));
    CHECK(rig_hertz() < 50e6);         /* the clocks are those of the start again */
    CHECK(get(XOSC_STATUS) & BIT(31)); /* the crystal was spared */
}

TEST(watchdog_can_be_forced) {
    ready();
    set(PSM_WDSEL, 0x1ffffff & ~(BIT(2) | BIT(3)));
    on(WATCHDOG_CTRL, BIT(31));
    run_for(5 * NH_MS);
    CHECK(get(WATCHDOG_REASON) == 2);
}

TEST(watchdog_needs_ticks_and_a_choice) {
    ready();
    set(TICKS_CTRL(4), 0);
    set(WATCHDOG_LOAD, 1000);
    on(WATCHDOG_CTRL, BIT(30));
    expect_fault("while its ticks are off");
    rig_start();
    rig_fast();
    on(WATCHDOG_CTRL, BIT(31));
    expect_fault("says what it resets");
}

TEST(mtime) {
    ready();
    CHECK(get(SIO_MTIMECMP) == ~0u && get(SIO_MTIMECMPH) == ~0u &&
          !(get(NVIC_PENDING(IRQ_MTIMECMP)) >> IRQ_MTIMECMP & 1));
    enable(IRQ_MTIMECMP);
    set(SIO_MTIMECMPH, 0);
    set(SIO_MTIMECMP, 300);
    set(SIO_MTIME, 0);
    set(SIO_MTIMEH, 0);
    set(SIO_MTIMECMP, 300);
    if (entered() == IRQ_MTIMECMP)
        leave();
    set(SIO_MTIME_CTRL, 1);
    run_for(299 * NH_US);
    CHECK(entered() == NO_HANDLER && get(SIO_MTIME) == 299);
    run_for(NH_US);
    CHECK(entered() == IRQ_MTIMECMP);
    set(SIO_MTIMECMPH, 1);
    leave();
    CHECK(entered() == NO_HANDLER);
    set(SIO_MTIME_CTRL, 3);
    uint32_t from = get(SIO_MTIME);
    run_for(NH_US);
    CHECK_NEAR(get(SIO_MTIME) - from, 150, 1);
}

int main(void) {
    RUN(counts_microseconds);
    RUN(alarms_fire_once);
    RUN(watchdog_resets);
    RUN(watchdog_can_be_forced);
    RUN(watchdog_needs_ticks_and_a_choice);
    RUN(mtime);
    return verdict();
}
