/* The driver of the BME688 with the model on the other side of the bus. */
#include "bme688_drv.h"
#include "bus.h"

extern const nh_model bme688;

enum { ADDRESS = 0x76 };

typedef struct {
    double celsius, pascals, percent, kohm;
} air;

static bench *connected(air is) {
    bench *b = bench_new(&bme688, 8);
    bench_wire(b, PIN_CSB, NH_HIGH);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, is.celsius);
    bench_stimulus(b, STIM_PRESSURE, is.pascals);
    bench_stimulus(b, STIM_HUMIDITY, is.percent / 100);
    bench_stimulus(b, STIM_GAS, is.kohm * 1e3);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, 1);
    bench_power(b, true);
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}

static void read_well(air is) {
    bme688_air got;
    CHECK(bme688_read(0, ADDRESS, &got) == HAL_OK);
    CHECK_NEAR(got.milli_celsius / 1000.0, is.celsius, 0.011);
    CHECK_NEAR(got.pascals, is.pascals, 4);
    CHECK_NEAR(got.milli_percent / 1000.0, is.percent, 0.05);
    CHECK_NEAR(got.gas_ohms / 1e3, is.kohm, 0.002 * is.kohm); /* 0.11 % at most, table 2 */
}

static const air ROOM = {25.08, 100653, 50, 50};

static void reads_the_air(void) {
    static const air ROWS[] = {{25.08, 100653, 50, 50}, {0, 101325, 100, 2},      {-40, 30000, 0, 10000},
                               {85, 110000, 20, 199},   {-9.99, 95000, 73, 1000}, {59.4, 70000, 5, 3.13}};
    for (int hurry = 0; hurry < 3; hurry++)
        for (int i = 0; i < 6; i++) {
            bench *b = connected(ROWS[i]);
            BUS.hurry = hurry ? 0.99e-3 : 0;
            BUS.fast = hurry == 2 ? 0.05 : 0;
            for (int n = 0; n < 2; n++)
                read_well(ROWS[i]);
            CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
            CHECK(bench_load(b, PIN_VDD) < 0.2e-6);
            bench_free(b);
        }
}

static void survives_a_refused_byte(void) {
    int refusals = 0;
    for (long byte = 0; byte < 110; byte++) {
        bench *b = connected(ROOM);
        BUS.refused = byte;
        bme688_air got = {7, 7, 7, 7};
        int e = bme688_read(0, ADDRESS, &got);
        CHECK(e == HAL_OK ? got.pascals > 100600 : e == HAL_ENACK && got.pascals == 7);
        refusals += e != HAL_OK;
        BUS.refused = -1;
        read_well(ROOM);
        bench_free(b);
    }
    CHECK(refusals > 5);
}

static void goes_on_after_a_reset(void) {
    for (volatile long byte = 0; byte < 110; byte++) {
        bench *volatile b = connected(ROOM);
        BUS.reset_at = byte;
        bme688_air got;
        if (!setjmp(BUS.reset))
            (void)bme688_read(0, ADDRESS, &got);
        BUS.reset_at = -1;
        BUS.error = HAL_ETIMEOUT;
        BUS.errors = 1;
        read_well(ROOM);
        bench_free(b);
    }
}

/* Any bytes at all, as with a disturbed bus: no number overflows on the way. */
static void bears_any_bytes(void) {
    uint32_t noise = 1;
    for (int i = 0; i < 20000; i++) {
        uint8_t bytes[32];
        for (int k = 0; k < 32; k++) {
            noise = noise * 1103515245 + 12345;
            bytes[k] = noise >> 28 ? (uint8_t)(noise >> 16) : (noise >> 27 & 1 ? 0xff : 0);
        }
        bytes[0] = 0x61; /* the number of the chip */
        bench *b = connected(ROOM);
        BUS.answer = bytes;
        bme688_air got = {0, 0, 0, 0};
        int e = bme688_read(0, ADDRESS, &got);
        CHECK(e == HAL_OK || e == HAL_EDATA);
        CHECK(got.milli_percent <= 100000);
        bench_free(b);
    }
}

static void knows_who_answers(void) {
    static const uint8_t other[32] = {0x60};
    bench *b = connected(ROOM);
    bme688_air got = {7, 7, 7, 7};
    CHECK(bme688_read(0, ADDRESS + 1, &got) == HAL_ENACK && got.pascals == 7);
    BUS.answer = other;
    CHECK(bme688_read(0, ADDRESS, &got) == HAL_EDATA && got.pascals == 7);
    bench_free(b);
}

int main(void) {
    reads_the_air();
    survives_a_refused_byte();
    goes_on_after_a_reset();
    bears_any_bytes();
    knows_who_answers();
    return 0;
}
