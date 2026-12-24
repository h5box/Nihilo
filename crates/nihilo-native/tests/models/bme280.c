/* BME280 against the datasheet BST-BME280-DS001-23: the memory map of table 18, times of
 * appendix 9.1, filter of table 6. The counts for pressure and temperature are those of
 * the worked example in Bosch's datasheet of the BMP280, whose trimming the model has. */
#include "bench.h"

#include <string.h>

extern const nh_model bme280;

enum { ID = 0xd0, RESET = 0xe0, HUM = 0xf2, STATUS, MEAS, CONFIG, DATA = 0xf7 };

static bench *supplied(void) {
    bench *b = bench_new(&bme280, 8);
    bench_wire(b, PIN_CSB, NH_HIGH);
    bench_stimulus(b, STIM_TEMPERATURE, 25.08);
    bench_stimulus(b, STIM_PRESSURE, 100653.27);
    bench_stimulus(b, STIM_HUMIDITY, 0.5);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, 0);
    bench_power(b, true);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static void get_bytes(bench *b, int reg, uint8_t *v, int n) {
    uint8_t first = (uint8_t)reg;
    CHECK(bench_i2c_write(b, PORT_I2C, &first, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, v, n) == n);
}
static unsigned get(bench *b, int reg) {
    uint8_t v;
    get_bytes(b, reg, &v, 1);
    return v;
}
static void put(bench *b, int reg, unsigned value) {
    uint8_t v[] = {(uint8_t)reg, (uint8_t)value};
    CHECK(bench_i2c_write(b, PORT_I2C, v, 2, true) == 2);
}
typedef struct {
    int p, t, h;
} counts;
static counts data(bench *b) {
    uint8_t v[8];
    get_bytes(b, DATA, v, 8);
    bench_i2c_write(b, PORT_I2C, v, 0, true); /* the stop condition */
    return (counts){v[0] << 12 | v[1] << 4 | v[2] >> 4, v[3] << 12 | v[4] << 4 | v[5] >> 4, v[6] << 8 | v[7]};
}

static void starts_as_the_map_says(void) {
    bench *b = supplied();
    uint8_t reg = ID, v[8];
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, true) < 1);
    wait_ms(b, 2.1);
    CHECK(get(b, ID) == 0x60 && get(b, RESET) == 0 && get(b, HUM) == 0 && get(b, MEAS) == 0 && get(b, CONFIG) == 0);
    get_bytes(b, DATA, v, 8);
    CHECK(!memcmp(v, (uint8_t[]){0x80, 0, 0, 0x80, 0, 0, 0x80, 0}, 8));
    get_bytes(b, 0x88, v, 8);
    CHECK((v[0] | v[1] << 8) == 27504 && (v[2] | v[3] << 8) == 26435 && (int16_t)(v[4] | v[5] << 8) == -1000);
    CHECK((v[6] | v[7] << 8) == 36477);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.1e-6, 1e-9);
    bench_free(b);
}

static void sends_the_counts_of_the_example(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    /* All with 16 samples, for 20 bits: 1 + 32 + 32.5 + 32.5 ms. */
    static const uint8_t pairs[] = {HUM, 5, MEAS, 0xb5};
    CHECK(bench_i2c_write(b, PORT_I2C, pairs, 4, true) == 4);
    CHECK(get(b, STATUS) == 8);
    wait_ms(b, 97.9);
    CHECK(get(b, STATUS) == 8 && data(b).p == 0x80000);
    wait_ms(b, 0.2);
    CHECK(get(b, STATUS) == 0 && get(b, MEAS) == 0xb4); /* asleep again */
    counts c = data(b);
    CHECK_NEAR(c.t, 519888, 40); /* its 25.08 C are rounded, one is 0.0003 C */
    CHECK_NEAR(c.p, 415148, 12);
    CHECK(c.h > 20000 && c.h < 40000);
    /* With a sample each there are 16 bits, and a humidity that is not wanted is 0x8000. */
    put(b, HUM, 0);
    put(b, MEAS, 0x25);
    wait_ms(b, 5.4);
    CHECK(get(b, STATUS) == 8);
    wait_ms(b, 0.2);
    c = data(b);
    CHECK(c.p % 16 == 0 && c.t % 16 == 0 && c.h == 0x8000);
    CHECK_NEAR(c.t, 519888, 48);
    bench_free(b);
}

static void takes_the_longest_times(void) {
    bench *b = supplied();
    bench_stimulus(b, STIM_SLOWNESS, 1);
    wait_ms(b, 2.1);
    put(b, MEAS, 0x2d); /* the example of appendix 9.1: 13.325 ms */
    wait_ms(b, 13.2);
    CHECK(get(b, STATUS) == 8);
    wait_ms(b, 0.2);
    CHECK(get(b, STATUS) == 0);
    bench_free(b);
}

/* "Changes to this register only become effective after a write operation to ctrl_meas". */
static void takes_humidity_with_the_mode(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    put(b, MEAS, 0x27);
    put(b, HUM, 1);
    wait_ms(b, 20);
    CHECK(data(b).h == 0x8000);
    put(b, MEAS, 0x27);
    wait_ms(b, 20);
    CHECK(data(b).h != 0x8000);
    bench_free(b);
}

static void filters(void) {
    static const int COEFFICIENT[] = {2, 4, 8, 16}, SAMPLES[] = {2, 5, 11, 22};
    for (int i = 0; i < 4; i++) {
        bench *b = supplied();
        wait_ms(b, 2.1);
        put(b, CONFIG, (unsigned)(i + 1) << 2); /* a pause of 0.5 ms */
        put(b, MEAS, 0x27);
        wait_ms(b, 5.7);
        int from = data(b).p, n = 0;
        bench_stimulus(b, STIM_PRESSURE, 90000);
        bench *still = supplied();
        bench_stimulus(still, STIM_PRESSURE, 90000);
        wait_ms(still, 2.1);
        put(still, MEAS, 0xb5);
        wait_ms(still, 200);
        double to = data(still).p;
        while ((data(b).p - from) / (to - from) < 0.75) {
            wait_ms(b, 6);
            CHECK(++n < 60);
        }
        CHECK(n >= SAMPLES[i] - 1 && n <= SAMPLES[i] + 1 && COEFFICIENT[i] > 0);
        bench_free(still);
        bench_free(b);
    }
}

/* "The content of shadow registers is transferred ... as soon as the user ends the burst". */
static void keeps_a_burst_together(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    put(b, MEAS, 0x27);
    wait_ms(b, 6);
    unsigned before = get(b, DATA);
    bench_stimulus(b, STIM_PRESSURE, 50000);
    wait_ms(b, 20);
    uint8_t more;
    CHECK(bench_i2c_read(b, PORT_I2C, &more, 1) == 1);
    CHECK(get(b, DATA) != before);
    bench_free(b);
}

static void resets(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    put(b, HUM, 3);
    put(b, RESET, 0x11);
    CHECK(get(b, HUM) == 3);
    put(b, RESET, 0xb6);
    wait_ms(b, 2.1);
    CHECK(get(b, HUM) == 0 && bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    starts_as_the_map_says();
    sends_the_counts_of_the_example();
    takes_the_longest_times();
    takes_humidity_with_the_mode();
    filters();
    keeps_a_burst_together();
    resets();
    return 0;
}
