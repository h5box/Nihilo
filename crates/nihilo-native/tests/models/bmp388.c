/* BMP388 against the datasheet BST-BMP388-DS001-07: the memory map of table 24, times of table 22, and the
 * formulas of appendix 9 in floating point as they are printed there. */
#include "bench.h"

#include <string.h>

extern const nh_model bmp388;

enum { ID = 0, ERR = 2, STATUS = 3, DATA = 4, EVENT = 0x10, INT_STATUS = 0x11, INT_CTRL = 0x19 };
enum { PWR = 0x1b, OSR = 0x1c, ODR = 0x1d, CONFIG = 0x1f, CMD = 0x7e };

static bench *supplied(void) {
    bench *b = bench_new(&bmp388, 10);
    bench_wire(b, PIN_CSB, NH_HIGH);
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    bench_stimulus(b, STIM_PRESSURE, 101325);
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
    bench_i2c_write(b, PORT_I2C, v, 0, true);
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
    double celsius, pascals;
} air;
static air compensated(bench *b) {
    uint8_t c[21], v[6];
    get_bytes(b, 0x31, c, 21);
    get_bytes(b, DATA, v, 6);
    double up = v[0] | v[1] << 8 | v[2] << 16, ut = v[3] | v[4] << 8 | v[5] << 16;
#define TWO(at) (c[(at) - 0x31] | c[(at) - 0x30] << 8)
#define ONE(at) ((int8_t)c[(at) - 0x31])
    double t1 = TWO(0x31) * 256.0, t2 = TWO(0x33) / 1073741824.0, t3 = ONE(0x35) / 281474976710656.0;
    double p1 = ((int16_t)TWO(0x36) - 16384) / 1048576.0, p2 = ((int16_t)TWO(0x38) - 16384) / 536870912.0;
    double p3 = ONE(0x3a) / 4294967296.0, p4 = ONE(0x3b) / 137438953472.0, p5 = TWO(0x3c) * 8.0, p6 = TWO(0x3e) / 64.0;
    double p7 = ONE(0x40) / 256.0, p8 = ONE(0x41) / 32768.0, p9 = (int16_t)TWO(0x42) / 281474976710656.0;
    double p10 = ONE(0x44) / 281474976710656.0, p11 = ONE(0x45) / 36893488147419103232.0;
    double t = (ut - t1) * t2 + (ut - t1) * (ut - t1) * t3;
    double out1 = p5 + p6 * t + p7 * t * t + p8 * t * t * t;
    double out2 = up * (p1 + p2 * t + p3 * t * t + p4 * t * t * t);
    return (air){t, out1 + out2 + up * up * (p9 + p10 * t) + up * up * up * p11};
}

static void starts_as_the_map_says(void) {
    bench *b = supplied();
    uint8_t reg = ID, v[6];
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, true) < 1);
    wait_ms(b, 2.1);
    CHECK(get(b, ID) == 0x50 && get(b, STATUS) == 0x10 && get(b, OSR) == 2 && get(b, INT_CTRL) == 2);
    CHECK(get(b, PWR) == 0 && get(b, ODR) == 0 && get(b, CONFIG) == 0);
    get_bytes(b, DATA, v, 6);
    CHECK(!memcmp(v, (uint8_t[]){0, 0, 0x80, 0, 0, 0x80}, 6));
    /* "Clear-on-read". */
    CHECK(get(b, EVENT) == 1 && get(b, EVENT) == 0);
    CHECK_NEAR(bench_load(b, PIN_VDD), 2e-6, 1e-9);
    put(b, OSR, 0x0c);
    put(b, CMD, 0xb6);
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, true) < 1);
    wait_ms(b, 2.1);
    CHECK(get(b, OSR) == 2 && get(b, EVENT) == 1);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void takes_its_time(void) {
    static const struct {
        unsigned osr;
        double typical, longest;
    } ROWS[] = {
        {0, 4.82, 5.70},           {1, 6.84, 7.96}, {2, 10.88, 12.48}, {3, 18.69, 21.53}, {4 | 1 << 3, 37.14, 41.89},
        {5 | 1 << 3, 69.46, 78.09}};
    for (int i = 0; i < 6; i++)
        for (int slow = 0; slow < 2; slow++) {
            bench *b = supplied();
            bench_stimulus(b, STIM_SLOWNESS, slow);
            wait_ms(b, 2.1);
            put(b, OSR, ROWS[i].osr);
            put(b, PWR, 0x13);
            double ms = slow ? ROWS[i].longest : ROWS[i].typical;
            /* The equation of page 27 and the table differ by 2.5 %. */
            wait_ms(b, 0.97 * ms);
            CHECK(get(b, STATUS) == 0x10 && get(b, PWR) == 0x13);
            CHECK_NEAR(bench_load(b, PIN_VDD), 800e-6, 1e-9);
            wait_ms(b, 0.06 * ms);
            CHECK(get(b, STATUS) == 0x70 && get(b, PWR) == 3);
            bench_free(b);
        }
}

static void counts_what_the_formulas_want(void) {
    static const air ROWS[] = {{25, 101325}, {-40, 30000}, {85, 125000}, {0, 110000}, {60, 30000}};
    for (int i = 0; i < 5; i++) {
        bench *b = supplied();
        bench_stimulus(b, STIM_TEMPERATURE, ROWS[i].celsius);
        bench_stimulus(b, STIM_PRESSURE, ROWS[i].pascals);
        wait_ms(b, 2.1);
        put(b, PWR, 0x13);
        wait_ms(b, 12);
        air a = compensated(b);
        CHECK_NEAR(a.celsius, ROWS[i].celsius, 1e-4);
        CHECK_NEAR(a.pascals, ROWS[i].pascals, 0.05);
        /* Reading has taken them. */
        CHECK(get(b, STATUS) == 0x10);
        bench_free(b);
    }
    bench *b = supplied();
    bench_stimulus(b, STIM_DEVIATION, 1);
    wait_ms(b, 2.1);
    put(b, PWR, 0x13);
    wait_ms(b, 12);
    air a = compensated(b);
    CHECK_NEAR(a.celsius, 25.3, 1e-4);
    CHECK_NEAR(a.pascals, 101375, 0.05);
    /* The temperature alone. */
    put(b, PWR, 0x12);
    wait_ms(b, 12);
    CHECK(get(b, STATUS) == 0x50);
    bench_free(b);
}

/* 50 Hz, and a filter of 3: a quarter of the step with each measurement. */
static void goes_on_by_itself(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    put(b, ODR, 2);
    put(b, OSR, 2);
    put(b, CONFIG, 2 << 1);
    put(b, PWR, 0x33);
    wait_ms(b, 15);
    CHECK_NEAR(compensated(b).pascals, 101325, 0.05);
    CHECK(get(b, STATUS) == 0x10);
    bench_stimulus(b, STIM_PRESSURE, 91325);
    for (int i = 1; i <= 4; i++) {
        wait_ms(b, 20);
        CHECK(get(b, STATUS) == 0x70);
        double want = 91325 + 10000 * (i == 1 ? 0.75 : i == 2 ? 0.5625 : i == 3 ? 0.421875 : 0.31640625);
        CHECK_NEAR(compensated(b).pascals, want, 40); /* the formula is not quite straight */
    }
    CHECK(get(b, PWR) == 0x33);
    put(b, PWR, 0x13);
    CHECK(get(b, PWR) == 0x33);
    put(b, PWR, 3);
    wait_ms(b, 15);
    CHECK(get(b, PWR) == 3);
    /* 200 Hz have no time for four samples. */
    CHECK(get(b, ERR) == 0);
    put(b, ODR, 0);
    put(b, PWR, 0x33);
    CHECK(get(b, ERR) == 4 && get(b, ERR) == 0);
    bench_free(b);
}

static void raises_int(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    CHECK(!bench_level(b, PIN_INT));
    put(b, INT_CTRL, 0x42);
    put(b, PWR, 0x13);
    wait_ms(b, 11.5);
    CHECK(bench_level(b, PIN_INT));
    wait_ms(b, 2);
    CHECK(!bench_level(b, PIN_INT)); /* 2.5 ms, page 22 */
    CHECK(get(b, INT_STATUS) == 8 && get(b, INT_STATUS) == 0);
    put(b, INT_CTRL, 0x46);
    put(b, PWR, 0x13);
    wait_ms(b, 50);
    CHECK(bench_level(b, PIN_INT) && get(b, INT_STATUS) == 8 && !bench_level(b, PIN_INT));
    put(b, INT_CTRL, 0x44);
    CHECK(bench_level(b, PIN_INT));
    bench_free(b);
}

static void keeps_a_burst_together(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    put(b, ODR, 2);
    put(b, PWR, 0x33);
    wait_ms(b, 12);
    uint8_t reg = DATA, first[6], more[5];
    get_bytes(b, DATA, first, 6);
    bench_stimulus(b, STIM_PRESSURE, 50000);
    bench_stimulus(b, STIM_TEMPERATURE, -20);
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, more, 1) == 1);
    CHECK(more[0] == first[0]);
    wait_ms(b, 20);
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 0, true) == 0);
    CHECK_NEAR(compensated(b).pascals, 50000, 0.05);
    bench_free(b);
}

int main(void) {
    starts_as_the_map_says();
    takes_its_time();
    counts_what_the_formulas_want();
    goes_on_by_itself();
    raises_int();
    keeps_a_burst_together();
    return 0;
}
