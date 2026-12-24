/* The BH1750 against its technical note. */
#include "bench.h"

extern const nh_model bh1750;

static bench *supplied(double lux, double slowness) {
    bench *b = bench_new(&bh1750, 6);
    bench_volts(b, PIN_VCC, 3);
    bench_volts(b, PIN_DVI, 0);
    bench_wire(b, PIN_ADDR, NH_LOW);
    bench_stimulus(b, STIM_LIGHT, lux);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, slowness);
    bench_power(b, true);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static bool tell(bench *b, uint8_t command) {
    return bench_i2c_write(b, PORT_I2C, &command, 1, true) == 1;
}
static unsigned counts(bench *b) {
    uint8_t v[2];
    CHECK(bench_i2c_read(b, PORT_I2C, v, 2) == 2);
    bench_i2c_write(b, PORT_I2C, v, 0, true);
    return (unsigned)v[0] << 8 | v[1];
}
static bench *ready(double lux, double slowness) {
    bench *b = supplied(lux, slowness);
    CHECK(!tell(b, 1)); /* DVI is low */
    bench_volts(b, PIN_DVI, 3);
    wait_ms(b, 0.2);
    return b;
}

/* Page 10 works out 0x8390 as 28067 lx; page 12 0x0012 in the finest mode as 7.5 lx. */
static void counts_as_the_examples(void) {
    bench *b = ready(28066.7 + 0.1, 0);
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.01e-6, 1e-9);
    CHECK(tell(b, 0x10));
    CHECK_NEAR(bench_load(b, PIN_VCC), 120e-6, 1e-9);
    wait_ms(b, 119);
    CHECK(counts(b) == 0);
    wait_ms(b, 2);
    CHECK(counts(b) == 0x8390);
    bench_stimulus(b, STIM_LIGHT, 7.51);
    CHECK(tell(b, 0x21));
    wait_ms(b, 121);
    CHECK(counts(b) == 0x0012);
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.01e-6, 1e-9); /* off by itself */
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* 120 to 180 ms and 16 to 24 ms, in proportion to MTreg; page 11: 138 makes 240 ms. */
static void takes_its_time(void) {
    bench *b = ready(1000, 1);
    CHECK(tell(b, 0x20));
    wait_ms(b, 179);
    CHECK(counts(b) == 0);
    wait_ms(b, 2);
    CHECK_NEAR(counts(b), 1200, 1);
    CHECK(tell(b, 0x07) && counts(b) != 0); /* no reset while it is off */
    CHECK(tell(b, 0x01) && tell(b, 0x07) && counts(b) == 0);
    CHECK(tell(b, 0x23));
    wait_ms(b, 23);
    CHECK(counts(b) == 0);
    wait_ms(b, 2);
    CHECK(counts(b) == 1200);
    bench_stimulus(b, STIM_SLOWNESS, 0);
    CHECK(tell(b, 0x44) && tell(b, 0x6a) && tell(b, 0x20));
    wait_ms(b, 239);
    CHECK_NEAR(counts(b), 1200, 1);
    wait_ms(b, 2);
    CHECK_NEAR(counts(b), 2400, 1);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void tells_what_is_wrong(void) {
    static const uint8_t two[] = {0x01, 0x10};
    bench *b = ready(1000, 0);
    CHECK(bench_i2c_write(b, PORT_I2C, two, 2, true) == 1 && bench_faults(b) == 0);
    CHECK(tell(b, 0x55) && bench_faults(b) == 1);
    CHECK(tell(b, 0x40) && tell(b, 0x61) && bench_faults(b) == 2); /* MTreg 1 */
    bench_free(b);
    b = bench_new(&bh1750, 6);
    bench_volts(b, PIN_VCC, 3);
    bench_volts(b, PIN_DVI, 3);
    bench_power(b, true);
    CHECK(bench_faults(b) == 1); /* no reset */
    bench_free(b);
}

int main(void) {
    counts_as_the_examples();
    takes_its_time();
    tells_what_is_wrong();
    return 0;
}
