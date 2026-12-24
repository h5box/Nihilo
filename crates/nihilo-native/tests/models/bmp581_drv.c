/* The driver of the BMP581 with the model on the other side of the bus. */
#include "bmp581_drv.h"
#include "bus.h"

extern const nh_model bmp581;

enum { ADDRESS = 0x46 };

typedef struct {
    double celsius, pascals;
} air;

static bench *connected(air is) {
    bench *b = bench_new(&bmp581, 10);
    bench_wire(b, PIN_CSB, NH_HIGH);
    bench_volts(b, PIN_VDD, 3.3);
    bench_volts(b, PIN_VDDIO, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, is.celsius);
    bench_stimulus(b, STIM_PRESSURE, is.pascals);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, 1);
    bench_power(b, true);
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}

static void read_well(air is) {
    bmp581_air got;
    CHECK(bmp581_read(0, ADDRESS, &got) == HAL_OK);
    CHECK_NEAR(got.milli_celsius / 1000.0, is.celsius, 0.011);
    CHECK_NEAR(got.centi_pascals / 100.0, is.pascals, 0.02);
}

static const air ROOM = {25.08, 100653};

static void reads_the_air(void) {
    static const air ROWS[] = {{25.08, 100653}, {0, 101325}, {-40, 30000}, {85, 125000}, {-9.99, 95000}, {59.4, 70000}};
    for (int hurry = 0; hurry < 3; hurry++)
        for (int i = 0; i < 6; i++) {
            bench *b = connected(ROWS[i]);
            BUS.hurry = hurry ? 0.99e-3 : 0;
            BUS.fast = hurry == 2 ? 0.05 : 0;
            for (int n = 0; n < 2; n++)
                read_well(ROWS[i]);
            CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
            CHECK(bench_load(b, PIN_VDD) < 1.1e-6);
            bench_free(b);
        }
}

static void survives_a_refused_byte(void) {
    int refusals = 0;
    for (long byte = 0; byte < 90; byte++) {
        bench *b = connected(ROOM);
        BUS.refused = byte;
        bmp581_air got = {7, 7};
        int e = bmp581_read(0, ADDRESS, &got);
        CHECK(e == HAL_OK ? got.centi_pascals > 10000000 : e == HAL_ENACK && got.centi_pascals == 7);
        refusals += e != HAL_OK;
        BUS.refused = -1;
        read_well(ROOM);
        bench_free(b);
    }
    CHECK(refusals > 5);
}

static void goes_on_after_a_reset(void) {
    for (volatile long byte = 0; byte < 90; byte++) {
        bench *volatile b = connected(ROOM);
        BUS.reset_at = byte;
        bmp581_air got;
        if (!setjmp(BUS.reset))
            (void)bmp581_read(0, ADDRESS, &got);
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
        bytes[0] = 0x50; /* the number of the chip, and a status without measurement */
        bench *b = connected(ROOM);
        BUS.answer = bytes;
        bmp581_air got = {0, 0};
        int e = bmp581_read(0, ADDRESS, &got);
        CHECK(e == HAL_OK || e == HAL_EDATA);
        bench_free(b);
    }
}

static void knows_who_answers(void) {
    static const uint8_t other[32] = {0x58};
    bench *b = connected(ROOM);
    bmp581_air got = {7, 7};
    CHECK(bmp581_read(0, ADDRESS + 1, &got) == HAL_ENACK && got.centi_pascals == 7);
    BUS.answer = other;
    CHECK(bmp581_read(0, ADDRESS, &got) == HAL_EDATA && got.centi_pascals == 7);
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
