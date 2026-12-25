/* The MAX31865 and its driver against datasheet 19-6478, Rev 3, and IEC 751. */
#include "max31865_drv.h"
#include "pins.h"

#include <math.h>
#include <string.h>

extern const nh_model max31865_model;

/* The circuit around it, for direct current: 400 ohm, and a sensor with two wires. */
static double sensor, to_ground;
static void settle(bench *b) {
    double closed = bench_tuned(b, ELEM_RETURN_CLOSED), rest = isnan(closed) || closed > 0 ? 10 : 1e9;
    double bias = bench_tuned(b, ELEM_BIAS_CLOSED) > 0 ? 2 : 0;
    double low = to_ground ? rest * to_ground / (rest + to_ground) : rest;
    double amps = bias / (30 + 400 + 10 + sensor + low);
    bench_volts(b, PIN_REFINP, bias - amps * 30);
    bench_volts(b, PIN_REFINM, bias - amps * 430);
    bench_volts(b, PIN_RTDINP, bias - amps * 440);
    bench_volts(b, PIN_FORCEP, bias - amps * 440);
    bench_volts(b, PIN_RTDINM, amps * low);
    bench_volts(b, PIN_FORCEM, amps * low);
    bench_volts(b, PIN_FORCE2, 0);
}
/* In steps, for its switches move meanwhile. */
static void pass(bench *b, nh_time t) {
    for (nh_time end = bench_now(b) + t; bench_now(b) < end;) {
        nh_time next = bench_now(b) + 50 * NH_US;
        settle(b);
        bench_run(b, next < end ? next : end);
    }
    settle(b);
}

static bench *chip(double ohms, bool clock_rests_high) {
    bench *b = bench_new(&max31865_model, 21);
    sensor = ohms;
    to_ground = 0;
    bench_stimulus(b, STIM_OFFSET, 0);
    bench_volts(b, PIN_VDD, 3.3);
    bench_volts(b, PIN_DVDD, 3.3);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_SCLK, clock_rests_high ? NH_HIGH : NH_LOW);
    bench_wire(b, PIN_SDI, NH_LOW);
    settle(b);
    bench_power(b, true);
    settle(b);
    return b;
}

/* Figures 1, 2 and 5, with either polarity. */
static unsigned swap(bench *b, unsigned out, bool high, bool silent) {
    unsigned in = 0;
    for (int i = 7; i >= 0; i--) {
        bench_wire(b, PIN_SCLK, high ? NH_LOW : NH_HIGH);
        bench_wire(b, PIN_SDI, out >> i & 1 ? NH_HIGH : NH_LOW);
        CHECK((bench_drives(b, PIN_SDO) == NH_Z) == silent);
        in = in << 1 | (bench_drives(b, PIN_SDO) == NH_HIGH);
        bench_wire(b, PIN_SCLK, high ? NH_HIGH : NH_LOW);
    }
    return in;
}
static void put(bench *b, unsigned address, unsigned value) {
    bool high = bench_level(b, PIN_SCLK);
    bench_wire(b, PIN_CS, NH_LOW);
    swap(b, 0x80 | address, high, true);
    swap(b, value, high, true);
    bench_wire(b, PIN_CS, NH_HIGH);
    settle(b);
}
static void get(bench *b, unsigned address, unsigned char *in, int n) {
    bool high = bench_level(b, PIN_SCLK);
    bench_wire(b, PIN_CS, NH_LOW);
    swap(b, address, high, true);
    while (n--)
        *in++ = (unsigned char)swap(b, 0, high, false);
    bench_wire(b, PIN_CS, NH_HIGH);
}
static unsigned one(bench *b, unsigned address) {
    unsigned char in;
    get(b, address, &in, 1);
    return in;
}
static unsigned rtd(bench *b) {
    unsigned char in[2];
    get(b, 1, in, 2);
    return (unsigned)in[0] << 8 | in[1];
}
static bool ready(const bench *b) {
    return bench_drives(b, PIN_DRDY) == NH_LOW;
}

/* Table 1, and the addresses that go round. */
static void the_registers(bool high) {
    static const unsigned char START[8] = {0, 0, 0, 0xff, 0xff, 0, 0, 0};
    unsigned char in[130];
    bench *b = chip(100, high);
    get(b, 0, in, 8);
    CHECK(memcmp(in, START, 8) == 0);
    put(b, 3, 0x12);
    put(b, 6, 0x34);
    get(b, 3, in, 4);
    CHECK(in[0] == 0x12 && in[1] == 0xff && in[2] == 0 && in[3] == 0x34);
    get(b, 0x7f, in, 5);
    CHECK(in[0] == 0xff && in[1] == 0 && in[4] == 0x12);
    put(b, 1, 0x55);
    CHECK(one(b, 1) == 0 && strstr(bench_log(b), "can only be read") != NULL);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Table 5: the ratio of the two resistances. */
static void the_ratios(void) {
    static const struct {
        double ratio;
        unsigned code;
    } TABLE[] = {{0.025, 0x0666}, {0.125, 0x2000}, {0.25, 0x4000}, {0.5, 0x8000}, {0.75, 0xc000}};
    for (int i = 0; i < 5; i++) {
        bench *b = chip(TABLE[i].ratio * 400, false);
        put(b, 0, 0x80);
        pass(b, 10 * NH_MS);
        put(b, 0, 0xa0);
        pass(b, 51 * NH_MS);
        CHECK(!ready(b)); /* 52 ms are typical, 55 the most */
        pass(b, 5 * NH_MS);
        CHECK(ready(b) && one(b, 0) == 0x80 && ready(b));
        CHECK(rtd(b) == TABLE[i].code && !ready(b));
        CHECK(one(b, 7) == 0 && bench_faults(b) == 0);
        bench_free(b);
    }
}

/* 50 Hz: 66 ms for the first, 21 for the next ones. */
static void one_after_the_other(void) {
    bench *b = chip(100, false);
    put(b, 0, 0x81);
    pass(b, 10 * NH_MS);
    put(b, 0, 0xc1);
    pass(b, 65 * NH_MS);
    CHECK(!ready(b));
    pass(b, 2 * NH_MS);
    CHECK(ready(b) && rtd(b) == 0x4000);
    sensor = 200;
    pass(b, 42 * NH_MS);
    CHECK(ready(b) && rtd(b) == 0x8000);
    CHECK(bench_faults(b) == 0);
    put(b, 0, 0xc0);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

/* Table 7 and figure 4: thresholds, the search for broken wires, and how they are forgotten. */
static void the_faults(void) {
    bench *b = chip(100, false);
    put(b, 3, 0x40); /* the high one: exactly what a PT100 has at 0 C */
    put(b, 4, 0x00);
    put(b, 0, 0x80);
    pass(b, 10 * NH_MS);
    put(b, 0, 0xa0);
    pass(b, 56 * NH_MS);
    CHECK(rtd(b) == 0x4001 && one(b, 7) == 0x80);
    put(b, 0, 0x82);
    CHECK(one(b, 7) == 0 && one(b, 0) == 0x80 && rtd(b) == 0x4000);
    /* Nothing is wrong. */
    put(b, 0, 0x84);
    CHECK(one(b, 0) == 0x84);
    pass(b, 600 * NH_US);
    CHECK(one(b, 0) == 0x80 && one(b, 7) == 0);
    /* Broken: no current, so REFIN- is as high as BIAS. */
    sensor = 1e9;
    put(b, 0, 0x84);
    pass(b, 600 * NH_US);
    CHECK(one(b, 7) == 0x20 + 0x08);
    /* RTDIN- touches ground: current flows though FORCE- is open. In two steps this time. */
    sensor = 100;
    to_ground = 1;
    put(b, 0, 0x82);
    put(b, 0, 0x88);
    pass(b, NH_MS);
    CHECK(one(b, 0) == 0x88 && one(b, 7) == 0);
    put(b, 0, 0x8c);
    pass(b, NH_MS);
    CHECK(one(b, 0) == 0x80 && one(b, 7) == 0x18);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Page 11: the switches at the inputs open above VDD + 100 mV and below GND - 400 mV, and without a supply. */
static void keeps_off_what_is_too_much(void) {
    static const struct {
        double volts;
        bool closed;
    } ROWS[] = {{3.35, true}, {5, false}, {1, true}, {-0.3, true}, {-0.5, false}, {-45, false}, {1, true}};
    bench *b = chip(100, false);
    CHECK_NEAR(bench_tuned(b, ELEM_FORCE_CLOSED), 1, 0);
    for (int i = 0; i < 7; i++) {
        bench_volts(b, PIN_FORCEP, ROWS[i].volts);
        bench_run(b, bench_now(b) + 2 * NH_MS);
        CHECK((bench_tuned(b, ELEM_FORCE_CLOSED) == 1) == ROWS[i].closed);
        CHECK((bench_tuned(b, ELEM_RETURN_CLOSED) == 1) == ROWS[i].closed);
    }
    bench_power(b, false);
    CHECK(bench_tuned(b, ELEM_FORCE_CLOSED) != 1);
    bench_free(b);
}

static void three_wires(void) {
    bench *b = chip(100, false);
    put(b, 0, 0x90);
    settle(b);
    bench_volts(b, PIN_REFINP, 2);
    bench_volts(b, PIN_REFINM, 1);
    bench_volts(b, PIN_FORCE2, 0.75); /* 0.05 V fall along each lead */
    bench_volts(b, PIN_RTDINP, 0.70);
    bench_volts(b, PIN_RTDINM, 0.40);
    put(b, 0, 0x90);
    bench_volts(b, PIN_REFINP, 2);
    bench_volts(b, PIN_REFINM, 1);
    bench_volts(b, PIN_FORCE2, 0.75);
    bench_volts(b, PIN_RTDINP, 0.70);
    bench_volts(b, PIN_RTDINM, 0.40);
    bench_wire(b, PIN_CS, NH_LOW);
    swap(b, 0x80, false, true);
    swap(b, 0xb0, false, true);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_run(b, bench_now(b) + 56 * NH_MS);
    CHECK(rtd(b) == 0x4000);
    bench_free(b);
}

/* IEC 751: ohms of a PT100 as its tables print them. */
static void the_driver(void) {
    static const struct {
        int celsius;
        double ohms;
    } TABLE[] = {{-200, 18.52}, {-100, 60.26}, {0, 100},      {25, 109.73},
                 {100, 138.51}, {300, 212.05}, {600, 313.71}, {850, 390.48}};
    for (int i = 0; i < 8; i++) {
        double code = TABLE[i].ohms / 400 * 32768;
        CHECK_NEAR(max31865_centidegrees((uint16_t)(code + 0.5)) / 100.0, TABLE[i].celsius, 0.06);
    }
    for (int clock = -1; clock <= 1; clock++) {
        max31865 m;
        uint16_t ratio;
        uint8_t fault;
        bench *b = chip(138.51, false);
        pins_of(b, clock * 0.05, clock > 0 ? 1 : 0);
        CHECK(max31865_init(&m, PIN_CS, PIN_SCLK, PIN_SDI, PIN_SDO, false, clock == 0) == HAL_OK);
        /* The bias is there, but what it makes of it has to be put on the pins first. */
        bench_volts(b, PIN_REFINP, 1.9);
        bench_volts(b, PIN_REFINM, 0.9);
        bench_volts(b, PIN_FORCEP, 0.4);
        bench_volts(b, PIN_RTDINP, 0.02 + 0.346275);
        bench_volts(b, PIN_RTDINM, 0.02);
        CHECK(max31865_read(&m, &ratio, &fault) == HAL_OK && fault == 0);
        CHECK_NEAR(max31865_centidegrees(ratio) / 100.0, 100, 0.06);
        bench_volts(b, PIN_RTDINP, 1.9);
        CHECK(max31865_read(&m, &ratio, &fault) == HAL_EDATA && fault == MAX31865_ABOVE);
        bench_volts(b, PIN_REFINM, 1.9);
        CHECK(max31865_look(&m, &fault) == HAL_EDATA && fault & MAX31865_OPEN);
        CHECK(bench_faults(b) == 0);
        bench_power(b, false);
        CHECK(max31865_read(&m, &ratio, &fault) == HAL_ENACK);
        CHECK(max31865_init(&m, PIN_CS, PIN_SCLK, PIN_SDI, PIN_SDO, false, true) == HAL_ENACK);
        bench_free(b);
    }
}

int main(void) {
    the_registers(false);
    the_registers(true);
    the_ratios();
    one_after_the_other();
    the_faults();
    three_wires();
    keeps_off_what_is_too_much();
    the_driver();
    return 0;
}
