/* rng.c - the generator of random numbers: when they come, what an interrupt tells, and a clock that is missing.
 * RM chapter 24. */
#include "rig.h"

#define RNG_ 0x50060800u
#define RNG_CR (RNG_ + 0)
#define RNG_SR (RNG_ + 4)
#define RNG_DR (RNG_ + 8)
#define PENDING 0xe000e208u /* ISPR2 of the NVIC: RNG is 80, bit 16 (RM table 62) */
#define NO_LONGER 0xe000e288u
enum { RNGEN = 4, IE = 8, DRDY = 1, CECS = 2, CEIS = 32 };
#define PERIODS 833333 /* ps: 40 of 48 MHz */

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB2ENR, BIT(6));
}

static uint32_t next(void) {
    CHECK(get(RNG_SR) == DRDY);
    return get(RNG_DR);
}

/* 24.4.3: 40 periods of 48 MHz behind each that is read. */
TEST(times) {
    start();
    CHECK(get(RNG_CR) == 0 && get(RNG_SR) == 0 && get(RNG_DR) == 0);
    expect_fault("DRDY = 0");
    set(RNG_CR, RNGEN);
    run_for(PERIODS + 50000);
    uint32_t all[12];
    for (int i = 0; i < 12; i++) {
        nh_time from = bench_now(b);
        all[i] = next();
        CHECK(get(RNG_SR) == 0);
        run_to(from + PERIODS - 30000);
        CHECK(get(RNG_SR) == 0);
        run_to(from + PERIODS + 50000);
    }
    int ones = 0;
    for (int i = 0; i < 12; i++) {
        CHECK(all[i]);
        for (int k = 0; k < i; k++)
            CHECK(all[i] != all[k]);
        ones += __builtin_popcount(all[i]);
    }
    CHECK(ones > 153 && ones < 231); /* of 384 bits, four sigmas */
    no_fault();
    set8(RNG_CR, 0);
    expect_fault("RNG has no such register"); /* 24.4: by words */
}

/* 24.4.1: pending as soon as there is a number. */
TEST(interrupt) {
    start();
    set(RNG_CR, RNGEN | IE);
    CHECK(!(get(PENDING) & BIT(16)));
    run_for(PERIODS + 50000);
    CHECK(get(PENDING) & BIT(16));
    next();
    set(NO_LONGER, BIT(16));
    CHECK(!(get(PENDING) & BIT(16)));
    run_for(PERIODS + 50000);
    CHECK(get(PENDING) & BIT(16));
}

/* Off it makes none, and after a reset others than before. */
TEST(off_and_reset) {
    start();
    set(RNG_CR, RNGEN);
    run_for(2 * PERIODS);
    uint32_t first = next();
    set(RNG_CR, 0);
    run_for(10 * PERIODS);
    CHECK(get(RNG_SR) == 0);
    set(RCC_AHB2RSTR, BIT(6));
    set(RCC_AHB2RSTR, 0);
    set(RNG_CR, RNGEN);
    run_for(2 * PERIODS);
    CHECK(next() != first);
}

/* 24.3.2: a clock error leaves the number that is there, and the generator goes on when the clock is back. */
TEST(clock) {
    start();
    set(RNG_CR, RNGEN | IE);
    run_for(2 * PERIODS);
    set(RCC_CFGR, get(RCC_CFGR) & ~3u); /* to HSI */
    CHECK(wait_bits(RCC_CFGR, 12, 0, NH_MS));
    clear_bits(RCC_CR, BIT(24));
    run_for(NH_US);
    CHECK(get(RNG_SR) == (DRDY | CECS | CEIS));
    get(RNG_DR);
    run_for(10 * PERIODS);
    CHECK(get(RNG_SR) == (CECS | CEIS));
    CHECK(get(PENDING) & BIT(16));
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    run_for(2 * PERIODS);
    CHECK(get(RNG_SR) == (DRDY | CEIS));
    set(RNG_SR, ~(uint32_t)CEIS);
    CHECK(next());
    no_fault();
    set(RNG_CR, 0);
    clear_bits(RCC_CR, BIT(24));
    set(RNG_CR, RNGEN);
    expect_fault("without its clock");
}

/* 7.3.2: at most 48 MHz. */
TEST(too_fast) {
    rig_start();
    set(RCC_PLLCFGR, 8 | 168 << 6 | 6 << 24);
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    set_bits(RCC_AHB2ENR, BIT(6));
    set(RNG_CR, RNGEN);
    expect_fault("RNG gets 56.00 MHz");
}

int main(void) {
    RUN(times);
    RUN(interrupt);
    RUN(off_and_reset);
    RUN(clock);
    RUN(too_fast);
    return verdict();
}
