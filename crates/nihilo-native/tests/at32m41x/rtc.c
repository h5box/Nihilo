/* rtc.c - ERTC: the calendar, its wake-up timer and what protects them. RM chapter 17. */
#include "rig.h"

#define TIME 0x40002800u
#define DATE 0x40002804u
#define CTRL 0x40002808u
#define STS 0x4000280cu
#define DIVIDERS 0x40002810u
#define WAT 0x40002814u
#define WP 0x40002824u
#define SBS 0x40002828u
#define BPR1 0x40002850u
#define PWC_CTRL_ 0x40007000u
#define BPDC 0x40023870u
enum { BPWEN = 1 << 8, IMF = 1 << 6, IMEN = 1 << 7, WATWF = 1 << 2, WATF = 1 << 10 };
enum { DREN = 1 << 5, WATEN = 1 << 10, WATIEN = 1 << 14 };
enum { LEXTEN = 1, LEXTSTBL = 2, OF_LEXT = 1 << 8, ERTCEN = 1 << 15 };
enum { IRQ_WAKE = 3, LINE_WAKE = 20 };

/* 23:59:58 on 28 February of the leap year 2028, a Monday, from a crystal of 32.768 kHz */
static void starts(void) {
    rig_start_low(32768);
    set_bits(CRM_APB1EN, BIT(28));
    set_bits(PWC_CTRL_, BPWEN);
    set_bits(BPDC, LEXTEN);
    CHECK(wait_bits(BPDC, LEXTSTBL, LEXTSTBL, NH_S));
    set_bits(BPDC, OF_LEXT | ERTCEN);
    set(WP, 0xca);
    set(WP, 0x53);
    set(STS, IMEN);
    CHECK(wait_bits(STS, IMF, IMF, NH_MS));
    set(DIVIDERS, 127 << 16 | 255);
    set(TIME, 0x235958);
    set(DATE, 0x282228);
    set(CTRL, DREN);
    set(STS, 0);
}

TEST(calendar) {
    starts();
    run_for(500 * NH_MS);
    CHECK(get(TIME) == 0x235958);
    CHECK_NEAR(get(SBS), 128, 1);
    run_for(2 * NH_S);
    CHECK(get(TIME) == 0 && get(DATE) == 0x284229);
    run_for(NH_S);
    CHECK(get(TIME) == 1);
}

static bool woken(void) {
    return entered() == IRQ_WAKE;
}
/* Whole seconds, and 16 periods of the crystal at a time */
TEST(wakes) {
    starts();
    set(EXINT_INTEN, BIT(LINE_WAKE));
    set(EXINT_POLCFG1, BIT(LINE_WAKE));
    enable(IRQ_WAKE);
    CHECK(get(STS) & WATWF);
    set(WAT, 2);
    set(CTRL, DREN | 4 | WATEN | WATIEN);
    CHECK(run_until(woken, 3100 * NH_MS));
    CHECK_NEAR((double)bench_now(b) / NH_S, 3.09, 0.02); /* and the start of the crystal */
    CHECK(get(STS) & WATF);
    set(CTRL, DREN | 4);
    set(STS, 0);
    set(EXINT_INTSTS, BIT(LINE_WAKE));
    leave();
    CHECK(wait_bits(STS, WATWF, WATWF, NH_MS));
    set(WAT, 2047);
    nh_time from = bench_now(b);
    set(CTRL, DREN | WATEN | WATIEN);
    CHECK(run_until(woken, 2 * NH_S));
    CHECK_NEAR((double)(bench_now(b) - from) / NH_S, 1, 1e-3);
}

TEST(protected) {
    starts();
    set(WP, 0);
    set(CTRL, 0);
    expect_fault("ERTC_WP");
    CHECK(get(CTRL) == DREN);
    set(BPR1, 0x12345678); /* needs no key */
    CHECK(get(BPR1) == 0x12345678);
    clear_bits(PWC_CTRL_, BPWEN);
    set(BPR1, 1);
    expect_fault("BPWEN in PWC_CTRL");
    CHECK(get(BPR1) == 0x12345678);
}
TEST(no_new_time_while_it_runs) {
    starts();
    set(TIME, 0);
    expect_fault("IMF in ERTC_STS");
}

int main(void) {
    RUN(calendar);
    RUN(wakes);
    RUN(protected);
    RUN(no_new_time_while_it_runs);
    return verdict();
}
