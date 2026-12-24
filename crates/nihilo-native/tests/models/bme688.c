/* BME688 against the datasheet BST-BME688-DS000-01, revision 1.1: the memory map of table 22 and the formulas of
 * section 3.6 in floating point as they are printed there. */
#include "bench.h"

#include <string.h>

extern const nh_model bme688;

enum {
    STATUS = 0x1d,
    DATA = 0x1f,
    GAS = 0x2c,
    RES_HEAT = 0x5a,
    WAIT = 0x64,
    GAS_0 = 0x70,
    GAS_1,
    HUM,
    MEAS = 0x74,
    CONFIG
};

static bench *supplied(void) {
    bench *b = bench_new(&bme688, 8);
    bench_wire(b, PIN_CSB, NH_HIGH);
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    bench_stimulus(b, STIM_PRESSURE, 101325);
    bench_stimulus(b, STIM_HUMIDITY, 0.5);
    bench_stimulus(b, STIM_GAS, 50e3);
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
static double two(bench *b, int reg) {
    return (int16_t)(get(b, reg) | get(b, reg + 1) << 8);
}
static double one(bench *b, int reg) {
    return (int8_t)get(b, reg);
}
static void put(bench *b, int reg, unsigned value) {
    uint8_t v[] = {(uint8_t)reg, (uint8_t)value};
    CHECK(bench_i2c_write(b, PORT_I2C, v, 2, true) == 2);
}

typedef struct {
    double celsius, pascals, percent, ohms;
} air;
static air compensated(bench *b) {
    uint8_t v[8], g[2];
    get_bytes(b, DATA, v, 8);
    get_bytes(b, GAS, g, 2);
    double press = v[0] << 12 | v[1] << 4 | v[2] >> 4, temp = v[3] << 12 | v[4] << 4 | v[5] >> 4,
           hum = v[6] << 8 | v[7];
    double t1 = (uint16_t)two(b, 0xe9), t2 = two(b, 0x8a), t3 = one(b, 0x8c);
    double v1 = (temp / 16384.0 - t1 / 1024.0) * t2;
    double v2 = (temp / 131072.0 - t1 / 8192.0) * (temp / 131072.0 - t1 / 8192.0) * (t3 * 16.0);
    double t_fine = v1 + v2;
    air a = {.celsius = t_fine / 5120.0};

    v1 = t_fine / 2.0 - 64000.0;
    v2 = v1 * v1 * (one(b, 0x99) / 131072.0);
    v2 = v2 + v1 * two(b, 0x96) * 2.0;
    v2 = v2 / 4.0 + two(b, 0x94) * 65536.0;
    v1 = (one(b, 0x92) * v1 * v1 / 16384.0 + two(b, 0x90) * v1) / 524288.0;
    v1 = (1.0 + v1 / 32768.0) * (uint16_t)(get(b, 0x8e) | get(b, 0x8f) << 8);
    double p = 1048576.0 - press;
    p = (p - v2 / 4096.0) * 6250.0 / v1;
    v1 = two(b, 0x9e) * p * p / 2147483648.0;
    v2 = p * (two(b, 0x9c) / 32768.0);
    double v3 = (p / 256.0) * (p / 256.0) * (p / 256.0) * (get(b, 0xa0) / 131072.0);
    a.pascals = p + (v1 + v2 + v3 + one(b, 0x98) * 128.0) / 16.0;

    double h1 = get(b, 0xe3) << 4 | (get(b, 0xe2) & 15), h2 = get(b, 0xe1) << 4 | get(b, 0xe2) >> 4;
    v1 = hum - (h1 * 16.0 + one(b, 0xe4) / 2.0 * a.celsius);
    v2 = v1 * (h2 / 262144.0 *
               (1.0 + one(b, 0xe5) / 16384.0 * a.celsius + one(b, 0xe6) / 1048576.0 * a.celsius * a.celsius));
    a.percent = v2 + (get(b, 0xe7) / 16384.0 + one(b, 0xe8) / 2097152.0 * a.celsius) * v2 * v2;

    a.ohms = 1000000.0 * (262144u >> (g[1] & 15)) / (4096 + ((g[0] << 2 | g[1] >> 6) - 512) * 3);
    return a;
}
/* The code for the plate, as printed. */
static unsigned code(bench *b, double target, double ambient) {
    double v1 = one(b, 0xed) / 16.0 + 49.0, v2 = two(b, 0xeb) / 32768.0 * 0.0005 + 0.00235, v3 = one(b, 0xee) / 1024.0;
    double v5 = v1 * (1.0 + v2 * target) + v3 * ambient;
    double range = get(b, 0x02) >> 4 & 3, value = one(b, 0x00);
    return (uint8_t)(3.4 * (v5 * (4.0 / (4.0 + range)) * (1.0 / (1.0 + value * 0.002)) - 25));
}

static void starts_as_the_map_says(void) {
    bench *b = supplied();
    uint8_t reg = 0xd0, v[8];
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, true) < 1);
    wait_ms(b, 2.1);
    CHECK(get(b, 0xd0) == 0x61 && get(b, 0xf0) == 1 && get(b, 0x73) == 1 && get(b, STATUS) == 0);
    CHECK(get(b, HUM) == 0 && get(b, MEAS) == 0 && get(b, CONFIG) == 0 && get(b, GAS_1) == 0 && get(b, WAIT) == 0);
    get_bytes(b, DATA, v, 8);
    CHECK(!memcmp(v, (uint8_t[]){0x80, 0, 0, 0x80, 0, 0, 0x80, 0}, 8));
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.15e-6, 1e-9);
    put(b, HUM, 3);
    put(b, 0xe0, 0xb6);
    wait_ms(b, 2.1);
    CHECK(get(b, HUM) == 0 && bench_faults(b) == 0);
    bench_free(b);
}

/* The quick start of section 3.5: 2 samples of the temperature, 16 of the pressure, one of the humidity, 300 C for 100
 * ms. */
static void quick_start(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    put(b, HUM, 1);
    put(b, WAIT, 0x59);
    put(b, RES_HEAT, code(b, 300, 25));
    put(b, GAS_1, 0x20);
    put(b, MEAS, 2 << 5 | 5 << 2 | 1);
    CHECK(get(b, STATUS) == 0x20);
    CHECK_NEAR(bench_load(b, PIN_VDD), 714e-6, 1e-9);
    wait_ms(b, 40.5); /* 1 + 2 * 19 + 2 * 0.5 ms before the plate */
    CHECK(get(b, STATUS) == 0x60);
    CHECK_NEAR(bench_load(b, PIN_VDD), 18e-3, 1e-9);
    wait_ms(b, 1);
    CHECK_NEAR(bench_load(b, PIN_VDD), 13e-3, 1e-9);
    wait_ms(b, 97);
    CHECK(get(b, STATUS) == 0x60);
    wait_ms(b, 5);
    CHECK(get(b, STATUS) == 0x80 && (get(b, MEAS) & 3) == 0 && (get(b, GAS + 1) & 0x30) == 0x30);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.15e-6, 1e-9);
    air a = compensated(b);
    CHECK_NEAR(a.celsius, 25, 0.01);
    CHECK_NEAR(a.pascals, 101325, 1);
    CHECK_NEAR(a.percent, 50, 0.02);
    CHECK_NEAR(a.ohms, 50e3, 60); /* 0.11 %, table 2 */
    CHECK(get(b, STATUS) == 0);   /* it has been read */
    bench_free(b);
}

static bool warm(double target, unsigned wait, unsigned off) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    /* Step 7 of ten. */
    put(b, RES_HEAT + 7, code(b, target, 25));
    put(b, WAIT + 7, wait);
    put(b, GAS_0, off);
    put(b, GAS_1, 0x27);
    put(b, MEAS, 0x25);
    wait_ms(b, 250);
    CHECK((get(b, STATUS) & 0x8f) == 0x87 && bench_faults(b) == 0);
    bool stable = get(b, GAS + 1) & 0x10;
    CHECK(get(b, GAS + 1) & 0x20);
    bench_free(b);
    return stable;
}
static void says_whether_the_plate_is_warm(void) {
    CHECK(warm(320, 0x1e, 0));  /* 30 ms */
    CHECK(!warm(320, 0x0a, 0)); /* 10 ms */
    CHECK(warm(200, 0x59, 0));
    CHECK(!warm(480, 0x59, 0));
    CHECK(!warm(320, 0x59, 8)); /* heat_off */
}

static void every_range(void) {
    for (double ohms = 1500; ohms < 90e6; ohms *= 1.37) {
        bench *b = supplied();
        bench_stimulus(b, STIM_GAS, ohms);
        wait_ms(b, 2.1);
        put(b, GAS_1, 0x20);
        put(b, MEAS, 0x25);
        wait_ms(b, 20);
        CHECK_NEAR(compensated(b).ohms, ohms, 0.0011 * ohms);
        bench_free(b);
    }
}

static void leaves_out_what_is_not_wanted(void) {
    bench *b = supplied();
    wait_ms(b, 2.1);
    put(b, MEAS, 0x21);
    wait_ms(b, 5);
    uint8_t v[8];
    CHECK(get(b, STATUS) == 0x80 && get(b, GAS + 1) == 0);
    get_bytes(b, DATA, v, 8);
    CHECK(v[0] == 0x80 && !v[1] && !v[2] && v[3] != 0x80 && v[6] == 0x80 && !v[7]);
    /* The parallel mode is not there, and says so. */
    put(b, MEAS, 0x22);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

int main(void) {
    starts_as_the_map_says();
    quick_start();
    says_whether_the_plate_is_warm();
    every_range();
    leaves_out_what_is_not_wanted();
    return 0;
}
