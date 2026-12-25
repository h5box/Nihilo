/* MMC5603NJ against its datasheet, revision B: the times of page 9, the rates of page 2, and its driver. */
#include "bus.h"
#include "mmc5603_drv.h"

extern const nh_model mmc5603_model;

enum { ADDRESS = 0x30, STATUS = 0x18, ODR = 0x1a, CONTROL0, CONTROL1, CONTROL2 };
enum { MEASURE = 0x01, SETS = 0x20, COUNTS = 0x80, DONE = 0x40 };

static bench *started(void) {
    bench *b = bench_new(&mmc5603_model, 4);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    bench_stimulus(b, STIM_NOISE, 0);
    bench_stimulus(b, STIM_BIAS, 0);
    bench_stimulus(b, STIM_FIELD_X, 30);
    bench_stimulus(b, STIM_FIELD_Y, -45);
    bench_stimulus(b, STIM_FIELD_Z, 60);
    bench_power(b, true);
    bench_run(b, 6 * NH_MS);
    return b;
}
static void put(bench *b, int reg, unsigned value) {
    uint8_t v[] = {(uint8_t)reg, (uint8_t)value};
    CHECK(bench_i2c_write(b, PORT_I2C, v, 2, true) == 2);
}
static bool done(bench *b) {
    uint8_t reg = STATUS, v = 0;
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, &v, 1) == 1);
    bench_i2c_write(b, PORT_I2C, &reg, 0, true);
    return v & DONE;
}
static void take(bench *b) {
    uint8_t reg = 0, v[9];
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, v, 9) == 9);
    bench_i2c_write(b, PORT_I2C, &reg, 0, true);
}

/* With a set and a reset around it, it measures both ways: 75 a second are the most with 6.6 ms, not 150. */
static void takes_its_time(void) {
    static const double MS[4] = {6.6, 3.5, 2.0, 1.2};
    for (int width = 0; width < 4; width++)
        for (int sets = 0; sets < 2; sets++) {
            bench *b = started();
            double ms = MS[width] * (sets ? 2 : 1);
            put(b, CONTROL1, (unsigned)width);
            nh_time start = bench_now(b);
            put(b, CONTROL0, sets ? SETS | MEASURE : MEASURE);
            bench_run(b, start + (nh_time)(ms * 0.95 * NH_MS));
            CHECK(!done(b));
            bench_run(b, start + (nh_time)((ms + 0.3) * NH_MS));
            CHECK(done(b) && bench_faults(b) == 0);
            bench_free(b);
        }
}

static void keeps_its_rates(void) {
    static const int ROWS[][2] = {{0, 75}, {1, 150}, {2, 255}};
    for (int i = 0; i < 3; i++) {
        bench *b = started();
        put(b, CONTROL1, (unsigned)ROWS[i][0]);
        put(b, ODR, (unsigned)ROWS[i][1]);
        put(b, CONTROL0, COUNTS | SETS);
        put(b, CONTROL2, 0x10);
        int n = 0;
        for (nh_time end = bench_now(b) + NH_S; bench_now(b) < end; bench_run(b, bench_now(b) + 500 * NH_US))
            if (done(b)) {
                n++;
                take(b);
            }
        CHECK_NEAR(n, ROWS[i][1], 2 + ROWS[i][1] * 0.02);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

static void driver_waits_for_it(void) {
    for (int hurry = 0; hurry < 3; hurry++) {
        bench *b = started();
        bus_new(b, PORT_I2C, ADDRESS);
        BUS.hurry = hurry ? 0.99e-3 : 0;
        BUS.fast = hurry == 2 ? 0.05 : 0;
        field_sample s;
        CHECK(mmc5603_start(0, ADDRESS) == HAL_OK);
        for (int n = 0; n < 3; n++) {
            CHECK(mmc5603_read(0, ADDRESS, &s) == HAL_OK);
            CHECK_NEAR(s.nanotesla[0], 30000, 7);
            CHECK_NEAR(s.nanotesla[1], -45000, 7);
            CHECK_NEAR(s.nanotesla[2], 60000, 7);
        }
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

int main(void) {
    takes_its_time();
    keeps_its_rates();
    driver_waits_for_it();
    return 0;
}
