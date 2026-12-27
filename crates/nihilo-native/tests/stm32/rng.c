/* rng.c - the generator of random numbers: when they come, and what a slow clock does. RM0440 chapter 26. */
#include "rig.h"

#define RNG_ 0x50060800u
#define RNG_CR (RNG_ + 0)
#define RNG_SR (RNG_ + 4)
#define RNG_DR (RNG_ + 8)
#define CRRCR (RCC_ + 0x98)
enum { RNGEN = 4, IE = 8, CED = 32, DRDY = 1, CECS = 2, CEIS = 32 };
#define CLOCK (1e6 / 170)   /* ps, of HCLK */
#define SLOWER (1e6 / 48.0) /* ps, of HSI48 */

static void start(void) {
    rig_start();
    rig_fast();
    set(CRRCR, 1);
    CHECK(wait_bits(CRRCR, 2, 2, 10 * NH_US));
    set_bits(RCC_AHB2ENR, BIT(26));
}

/* 26.5: the first come after 192 periods of the generator's clock and 213 of HCLK, which is above 213 / 64 * 48 MHz;
 * 26.3.3: four at a time, four more behind them, and a round takes 213 cycles. */
TEST(times) {
    start();
    CHECK(get(RNG_CR) == 0 && get(RNG_SR) == 0);
    nh_time from = bench_now(b);
    set(RNG_CR, RNGEN);
    double first = 192 * SLOWER + 213 * CLOCK;
    run_to(from + (nh_time)(first - 10 * CLOCK));
    CHECK(get(RNG_SR) == 0);
    run_to(from + (nh_time)(first + 10 * CLOCK));
    CHECK(get(RNG_SR) == DRDY);
    run_for(2 * NH_US);
    uint32_t all[12];
    for (int i = 0; i < 8; i++) {
        CHECK(get(RNG_SR) == DRDY);
        all[i] = get(RNG_DR);
    }
    CHECK(get(RNG_SR) == 0);
    run_for((nh_time)(150 * CLOCK));
    CHECK(get(RNG_SR) == 0);
    run_for((nh_time)(70 * CLOCK));
    for (int i = 8; i < 12; i++) {
        CHECK(get(RNG_SR) == DRDY);
        all[i] = get(RNG_DR);
    }
    int ones = 0;
    for (int i = 0; i < 12; i++) {
        CHECK(all[i]);
        for (int k = 0; k < i; k++)
            CHECK(all[i] != all[k]);
        ones += __builtin_popcount(all[i]);
    }
    CHECK(ones > 150 && ones < 234); /* of 384 bits, four sigmas */
    get(RNG_DR);
    expect_fault("DRDY = 0");
}

/* 26.3.8: what is there can still be read when it is off, up to eight. */
TEST(off_again) {
    start();
    set(RNG_CR, RNGEN);
    run_for(20 * NH_US);
    set(RNG_CR, 0);
    for (int i = 0; i < 8; i++) {
        CHECK(get(RNG_SR) == DRDY);
        get(RNG_DR);
    }
    run_for(20 * NH_US);
    CHECK(get(RNG_SR) == 0);
}

TEST(clock) {
    start();
    clear_bits(CRRCR, 1);
    run_for(10 * NH_US);
    set(RNG_CR, RNGEN | IE);
    expect_fault("without its clock");
    CHECK(get(RNG_SR) == (CECS | CEIS));
    set(CRRCR, 1);
    run_for(20 * NH_US);
    CHECK(get(RNG_SR) == (CEIS | DRDY)); /* the numbers are good all the same, 26.3.7 */
    set(RNG_SR, 0);
    CHECK(get(RNG_SR) == DRDY);
    set(RNG_CR, RNGEN | IE | CED);
    expect_fault("while RNGEN = 1");
}

int main(void) {
    RUN(times);
    RUN(off_again);
    RUN(clock);
    return verdict();
}
