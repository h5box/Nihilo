/* BMP581 against the datasheet BST-BMP581-DS004-13: its memory map, the times of table 4,
 * the rates of table 7, the modes of section 4.3 and the interrupts of section 4.7. */
#include "bench.h"

#include <string.h>

extern const nh_model bmp581;

enum {
    ID = 1,
    INT_CONFIG = 0x14,
    SOURCE,
    DATA = 0x1d,
    INT_STATUS = 0x27,
    STATUS,
    IIR = 0x31,
    OOR = 0x32,
    OSR = 0x36,
    ODR,
    EFF,
    CMD = 0x7e
};
enum { NORMAL = 1, FORCED, CONTINUOUS };

static bench *raw(void) {
    bench *b = bench_new(&bmp581, 10);
    bench_wire(b, PIN_CSB, NH_HIGH);
    bench_volts(b, PIN_VDDIO, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    bench_stimulus(b, STIM_PRESSURE, 100000);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, 0);
    bench_power(b, true);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static bench *supplied(void) {
    bench *b = raw();
    wait_ms(b, 2.1);
    return b;
}
static void get_bytes(bench *b, int reg, uint8_t *v, int n) {
    uint8_t first = (uint8_t)reg;
    CHECK(bench_i2c_write(b, PORT_I2C, &first, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, v, n) == n);
    bench_i2c_write(b, PORT_I2C, &first, 0, true); /* the stop condition */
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
static double celsius(bench *b) {
    uint8_t v[3];
    get_bytes(b, DATA, v, 3);
    return (v[0] | v[1] << 8 | (int8_t)v[2] * 65536) / 65536.0;
}
static double pascals(bench *b) {
    uint8_t v[3];
    get_bytes(b, DATA + 3, v, 3);
    return (v[0] | v[1] << 8 | v[2] << 16) / 64.0;
}

static void starts_as_the_map_says(void) {
    bench *b = raw();
    uint8_t reg = ID, v[6];
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, true) < 1);
    wait_ms(b, 2.1);
    CHECK(get(b, ID) == 0x50 && get(b, STATUS) == 2 && get(b, INT_CONFIG) == 0x35 && get(b, ODR) == 0x70);
    get_bytes(b, DATA, v, 6);
    CHECK(!memcmp(v, (uint8_t[]){0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f}, 6));
    CHECK(get(b, INT_STATUS) == 0x10 && get(b, INT_STATUS) == 0);
    CHECK(bench_drives(b, PIN_INT) == NH_Z);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.55e-6, 1e-9);
    bench_free(b);
}

static void measures_once(void) {
    bench *b = supplied();
    bench_stimulus(b, STIM_TEMPERATURE, -12.25);
    put(b, OSR, 0x60); /* 16 and 1: 3 + 1 + 10.4 ms, or 4 from deep standby */
    put(b, ODR, 0x72);
    CHECK(get(b, ODR) == 0x72);
    wait_ms(b, 15.2);
    CHECK(get(b, ODR) == 0x72);
    wait_ms(b, 0.3);
    /* Section 4.7.1: with INT_SOURCE at reset (0), only POR (0x10) stands in INT_STATUS, not drdy. */
    CHECK(get(b, ODR) == 0x70 && get(b, INT_STATUS) == 0x10);
    CHECK_NEAR(celsius(b), -12.25, 1e-4);
    CHECK_NEAR(pascals(b), 100000, 0.02);
    put(b, SOURCE, 1); /* now drdy_data_reg_en is set */
    put(b, OSR, 0); /* without pressure */
    put(b, ODR, 0x72);
    wait_ms(b, 5.2);
    CHECK(get(b, INT_STATUS) == 0x01);
    CHECK_NEAR(celsius(b), -12.25, 1e-4);
    CHECK(pascals(b) == 0x7f7f7f / 64.0);
    bench_free(b);
}

static int results(bench *b, double ms) {
    int n = 0;
    (void)get(b, INT_STATUS);
    for (double t = 0; t < ms; t += 0.5) {
        wait_ms(b, 0.5);
        n += get(b, INT_STATUS) & 1;
    }
    return n;
}

static void keeps_its_rates(void) {
    /* Table 9 gives 498 Hz without a pause; two conversions of 1 ms are 500. */
    static const struct {
        unsigned osr, odr;
        double hertz;
    } ROWS[] = {{0x40, NORMAL | 0x13 << 2, 30},
                {0x40, NORMAL | 0x18 << 2, 5},
                {0x60, NORMAL | 0x0f << 2, 50.056},
                {0x40, NORMAL, 240},
                {0x40, CONTINUOUS, 498},
                {0x60, CONTINUOUS, 87}};
    for (int i = 0; i < 6; i++) {
        bench *b = supplied();
        put(b, SOURCE, 1);
        put(b, OSR, ROWS[i].osr);
        put(b, ODR, ROWS[i].odr);
        wait_ms(b, 20);
        CHECK_NEAR(results(b, 1000), ROWS[i].hertz, 1.5 + ROWS[i].hertz * 0.01);
        bench_free(b);
    }
}

static void says_which_rate_is_too_fast(void) {
    /* From table 7: 16 samples of pressure go at 80 Hz, not at 89.6. */
    bench *b = supplied();
    put(b, OSR, 0x60);
    put(b, ODR, NORMAL | 0x0c << 2);
    CHECK(get(b, EFF) == 0xa0);
    put(b, ODR, NORMAL | 0x0b << 2);
    CHECK(get(b, EFF) == 0x09); /* two and two samples */
    put(b, ODR, NORMAL | 0x04 << 2);
    CHECK(get(b, EFF) == 0x00);
    put(b, OSR, 0x50); /* 4 samples go at 220 Hz, not at 240 */
    put(b, ODR, NORMAL | 0x01 << 2);
    CHECK(get(b, EFF) == 0x90);
    put(b, ODR, NORMAL);
    CHECK(get(b, EFF) == 0x00);
    bench_free(b);
}

static void changes_modes_by_standby(void) {
    bench *b = supplied();
    put(b, SOURCE, 1);
    put(b, OSR, 0x40);
    put(b, ODR, 0x70 | NORMAL);
    put(b, ODR, 0x70 | CONTINUOUS);
    CHECK(get(b, ODR) == 0x71);
    put(b, ODR, 0x70);
    CHECK(get(b, ODR) == 0x71);
    wait_ms(b, 2.6);
    CHECK(get(b, ODR) == 0x70);
    CHECK(results(b, 200) == 0);
    bench_free(b);
}

static void raises_its_interrupt(void) {
    bench *b = supplied();
    put(b, SOURCE, 1);
    put(b, OSR, 0x40);
    put(b, INT_CONFIG, 0x3b); /* latched, high, push-pull */
    put(b, ODR, 0x72);
    CHECK(bench_drives(b, PIN_INT) == NH_LOW);
    wait_ms(b, 6.2);
    CHECK(bench_drives(b, PIN_INT) == NH_HIGH);
    (void)get(b, INT_STATUS);
    CHECK(bench_drives(b, PIN_INT) == NH_LOW);
    put(b, INT_CONFIG, 0x3c); /* a pulse of 105 us, low, open drain */
    CHECK(bench_drives(b, PIN_INT) == NH_Z);
    put(b, ODR, 0x72);
    nh_time low = 0;
    while (bench_drives(b, PIN_INT) == NH_Z && low++ < 1000)
        bench_run(b, bench_now(b) + 10 * NH_US);
    for (low = 0; bench_drives(b, PIN_INT) == NH_LOW && low < 1000; low++)
        bench_run(b, bench_now(b) + 1 * NH_US);
    CHECK(low >= 90 && low <= 121);
    bench_free(b);
}

/* The example of the sheet: 97100 to 97200 Pa. */
static void watches_the_pressure(void) {
    static const uint8_t window[] = {OOR, 0x7e, 0x7b, 0x32, 0x41}; /* three times */
    bench *b = supplied();
    CHECK(bench_i2c_write(b, PORT_I2C, window, 5, true) == 5);
    put(b, SOURCE, 8);
    put(b, OSR, 0x40);
    bench_stimulus(b, STIM_PRESSURE, 97199);
    for (int i = 0; i < 9; i++) {
        if (i == 4)
            bench_stimulus(b, STIM_PRESSURE, 97201);
        (void)get(b, INT_STATUS);
        put(b, ODR, 0x72);
        wait_ms(b, 6.2);
        CHECK(get(b, INT_STATUS) == (i < 6 ? 0 : 8));
    }
    bench_stimulus(b, STIM_PRESSURE, 97099);
    put(b, ODR, 0x72);
    wait_ms(b, 6.2);
    CHECK(get(b, INT_STATUS) == 8);
    bench_free(b);
}

/* "The normalized bandwidth" of table 10 belongs to y = (y * k + x) / (k + 1), whose step
 * reaches 1 - (k / (k + 1))^n. */
static void filters(void) {
    bench *b = supplied();
    put(b, IIR, 0x10);  /* pressure with 3 */
    put(b, 0x30, 0x23); /* and that in the registers */
    put(b, OSR, 0x40);
    put(b, ODR, 0x72);
    wait_ms(b, 6.2);
    bench_stimulus(b, STIM_PRESSURE, 101000);
    double left = 1;
    for (int n = 1; n < 12; n++) {
        put(b, ODR, 0x72);
        wait_ms(b, 6.2);
        left *= 0.75;
        CHECK_NEAR(pascals(b), 101000 - 1000 * left, 0.05);
    }
    bench_free(b);
}

static void tells_what_it_cannot(void) {
    bench *b = supplied();
    put(b, 0x18, 3);
    CHECK(bench_faults(b) == 1);
    put(b, CMD, 0x5d);
    CHECK(bench_faults(b) == 2);
    bench_free(b);
}

static void resets(void) {
    bench *b = supplied();
    put(b, OSR, 0x40);
    put(b, CMD, 0xb6);
    wait_ms(b, 2.1);
    CHECK(get(b, OSR) == 0 && get(b, INT_STATUS) == 0x10 && bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    starts_as_the_map_says();
    measures_once();
    keeps_its_rates();
    says_which_rate_is_too_fast();
    changes_modes_by_standby();
    raises_its_interrupt();
    watches_the_pressure();
    filters();
    tells_what_it_cannot();
    resets();
    return 0;
}
