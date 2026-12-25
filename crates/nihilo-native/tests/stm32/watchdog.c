/* watchdog.c - IWDG and WWDG. RM chapters 35 and 36, times from tables 79 and 80 of DS12589. */
#include "rig.h"

#define KR 0x40003000u
#define PR 0x40003004u
#define RLR 0x40003008u
#define IWDG_SR_ 0x4000300cu
#define WINR 0x40003010u
#define CR 0x40002c00u
#define CFR 0x40002c04u
#define WWDG_SR_ 0x40002c08u
enum { OPEN = 0x5555, FEED = 0xaaaa, GO = 0xcccc };
enum { WDGA = 128, EWI = 512 };
enum { BY_PIN = 1 << 26, BY_IWDG = 1 << 29, BY_WWDG = 1 << 30, ALL_CAUSES = 0xfe << 24 };
enum { IRQ_WWDG = 0 };

static bool stopped(void) {
    return !rig_runs();
}
/* Runs until the chip resets itself, says after how long, and waits until it has started again. */
static double resets_after(nh_time limit, uint32_t cause) {
    nh_time from = bench_now(b);
    CHECK(run_until(stopped, limit));
    double after = (double)(bench_now(b) - from) / NH_MS;
    CHECK(run_until(rig_runs, NH_MS));
    CHECK((get(RCC_CSR) & ALL_CAUSES) == (cause | BY_PIN));
    return after;
}

static void starts(uint32_t pr, uint32_t rlr) {
    rig_start();
    set(RCC_CSR, BIT(23));
    set(KR, GO);
    set(KR, OPEN);
    set(PR, pr);
    set(RLR, rlr);
    CHECK(get(IWDG_SR_) == 3);
    CHECK(wait_bits(IWDG_SR_, 7, 0, NH_MS));
    CHECK(get(PR) == pr && get(RLR) == rlr);
}

static void independent(void) {
    static const struct {
        uint32_t pr, rlr;
        double ms;
    } rows[] = {{0, 0, 0.125}, {0, 0xfff, 512}, {3, 0xfff, 4096}, {4, 0, 2}, {6, 1, 16}, {7, 1, 16}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        starts(rows[i].pr, rows[i].rlr);
        set(KR, FEED);
        CHECK_NEAR(resets_after(10 * NH_S, BY_IWDG), rows[i].ms, 1e-6 * rows[i].ms);
        CHECK(!(get(RCC_CSR) & 3) && get(RLR) == 0xfff); /* it is off again */
    }
    /* As it comes: 4096 steps of an eighth of a millisecond, once LSI runs */
    rig_start();
    set(RCC_CSR, BIT(23));
    set(KR, GO);
    CHECK_NEAR(resets_after(NH_S, BY_IWDG), 512.08, 0.01);
}

static void feeding(void) {
    starts(0, 79); /* 10 ms */
    for (int i = 0; i < 5; i++) {
        set(KR, FEED);
        run_for(9900 * NH_US);
    }
    set(RCC_CSR, 0); /* LSI goes on */
    CHECK((get(RCC_CSR) & 3) == 3);
    CHECK_NEAR(resets_after(NH_MS, BY_IWDG), 0.1, 1e-4);
    /* Half as fast in the middle */
    starts(0, 79);
    set(KR, FEED);
    run_for(5 * NH_MS);
    bench_stimulus(b, STIM_SLOW_CLOCK, 16e3);
    CHECK_NEAR(resets_after(NH_S, BY_IWDG), 10, 0.3);
}

static void window(void) {
    starts(0, 79);
    set(KR, FEED);
    set(WINR, 39);
    expect_fault("without the key");
    set(KR, OPEN);
    set(WINR, 39);
    CHECK(wait_bits(IWDG_SR_, 7, 0, NH_MS)); /* and that feeds it */
    run_for(5200 * NH_US);
    set(KR, FEED);
    run_for(4800 * NH_US);
    CHECK(rig_runs());
    set(KR, FEED);
    CHECK(resets_after(NH_MS, BY_IWDG) < 0.01);
}

static void protection(void) {
    starts(0, 0xfff);
    set(KR, FEED);
    set(RLR, 5);
    expect_fault("without the key");
    CHECK(get(RLR) == 0xfff);
    set(KR, OPEN);
    set(RLR, 5);
    set(RLR, 6);
    expect_fault("still taking over");
}

static void bus_starts(uint32_t cfr) {
    rig_start();
    rig_fast();
    set(RCC_CSR, BIT(23));
    set_bits(RCC_APB1ENR, BIT(11));
    CHECK(get(CR) <= 0x7f && get(CFR) == 0x7f);
    set(CFR, cfr);
}

static void by_the_bus(void) {
    /* In milliseconds: DS, "WWDG min/max timeout value"; DS12992 has no such table, and these are 4096 * 2^WDGTB
     * cycles of 64 MHz, once and 64 times (RM0444, WWDG, "How to program the watchdog timeout"). */
#ifdef STM32G031
    static const double shortest[] = {0.064, 0.128, 0.256, 0.512}, longest[] = {4.096, 8.192, 16.384, 32.768};
#else
    static const double shortest[] = {0.0241, 0.0482, 0.0964, 0.1928}, longest[] = {1.542, 3.084, 6.168, 12.336};
#endif
    for (uint32_t tb = 0; tb < 4; tb++) {
        bus_starts(0x7f | tb << 11);
        set(CR, WDGA | 0x40);
        CHECK_NEAR(resets_after(NH_S, BY_WWDG), shortest[tb], 0.0001);
        bus_starts(0x7f | tb << 11);
        set(CR, WDGA | 0x7f);
        CHECK_NEAR(resets_after(NH_S, BY_WWDG), longest[tb], 0.001);
    }
}

static void bus_window(void) {
    const nh_time step = 4096 * NH_US / MHZ;
    bus_starts(0x50 | EWI);
    enable(IRQ_WWDG);
    set(CR, WDGA | 0x60);
    run_for(17 * step);
    CHECK(get(CR) == (WDGA | 0x4f));
    set(CR, WDGA | 0x60); /* in time */
    run_for(32 * step - NH_US);
    CHECK(get(CR) == (WDGA | 0x41) && entered() == NO_HANDLER);
    run_for(2 * NH_US);
    CHECK(get(CR) == (WDGA | 0x40) && entered() == IRQ_WWDG && get(WWDG_SR_) == 1);
    set(CR, 0x60); /* the last moment, and WDGA stays */
    set(WWDG_SR_, 0);
    leave();
    run_for(10 * step);
    CHECK(entered() == NO_HANDLER && rig_runs());
    set(CR, WDGA | 0x60); /* too early */
    CHECK(resets_after(NH_US, BY_WWDG) < 0.001);
    bus_starts(0x7f);
    set(CR, WDGA | 0x3f);
    CHECK(resets_after(NH_US, BY_WWDG) < 0.001);
}

int main(void) {
    RUN(independent);
    RUN(feeding);
    RUN(window);
    RUN(protection);
    RUN(by_the_bus);
    RUN(bus_window);
    return verdict();
}
