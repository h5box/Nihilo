/* Drivers that ask a sensor for one number, with the model on the other side of the bus.
 * Each gets the same treatment: times that are too short, a byte that is refused, a bus that
 * was held, a stranger at the address. */
#include "bus.h"

#include <math.h>

typedef struct {
    double truth, near; /* what the sensor is in, and how close the driver comes, both in the unit */
} row;

#if defined DRIVER_TMP112
#include "tmp112_drv.h"
extern const nh_model tmp112;
#define MODEL tmp112
#define READ tmp112_read
#define NUMBER int32_t
#define KNOB STIM_TEMPERATURE
#define SLOWNESS STIM_SLOWNESS
enum { PINS = 6, ADDRESS = 0x48 };
static const double STANDBY = 0.2e-6, LONGEST = 0.1;
static const uint8_t STRANGER[] = {0x02, 0x20, 0, 0, 0};
static const row ROWS[] = {{25, 0.001}, {-40, 0.001}, {125, 0.001}, {-9.99, 0.032}, {0, 0.001}, {59.4, 0.032}};

#elif defined DRIVER_VEML7700
#include "veml7700_drv.h"
extern const nh_model veml7700;
#define MODEL veml7700
#define ANONYMOUS
#define READ veml7700_read
#define NUMBER uint32_t
#define KNOB STIM_LIGHT
#define SLOWNESS STIM_SLOWNESS
enum { PINS = 4, ADDRESS = 0x10 };
static const double STANDBY = 0.6e-6, LONGEST = 1.5;
/* The dark counts are 0.0126 lx, whatever gain and time. */
static const row ROWS[] = {{0, 0.02},   {0.5, 0.02}, {3, 0.05},  {40, 0.1},  {60, 0.7},
                           {1000, 1.2}, {1658, 1.5}, {20e3, 10}, {120e3, 60}};

#elif defined DRIVER_LTR303
#include "ltr303_drv.h"
extern const nh_model ltr303;
#define MODEL ltr303
#define READ ltr303_read
#define NUMBER uint32_t
#define KNOB STIM_LIGHT
#ifdef PIN_INT
enum { PINS = 6, ADDRESS = 0x29 };
static const double STANDBY = 6e-6, LONGEST = 0.45, START_UP = 0.1;
#else /* the LTR-329 */
enum { PINS = 4, ADDRESS = 0x29 };
static const double STANDBY = 6e-6, LONGEST = 1.35, START_UP = 1;
#endif
static const uint8_t STRANGER[] = {0x92, 0x05, 0, 0, 0};
/* The dark counts are 0.18 lx, and Lite-On's formula makes 4 % more of its own typical counts at 200 lx. */
static const row ROWS[] = {{0, 0.2}, {1, 0.25}, {200, 8}, {300, 12}, {500, 21}, {10e3, 400}, {60e3, 2400}};

#elif defined DRIVER_BH1750
#include "bh1750_drv.h"
extern const nh_model bh1750;
#define MODEL bh1750
#define READ bh1750_read
#define NUMBER uint32_t
#define KNOB STIM_LIGHT
#define SLOWNESS STIM_SLOWNESS
#define PIN_VDD PIN_VCC
#define ANONYMOUS
enum { PINS = 6, ADDRESS = 0x23 };
static const double STANDBY = 0.02e-6, LONGEST = 0.32;
static const row ROWS[] = {{0, 0.001}, {10, 0.84}, {300, 0.9}, {5000, 2}, {54e3, 10}, {60e3, 10}, {100e3, 10}};
#endif

enum { ROW_COUNT = sizeof ROWS / sizeof ROWS[0] };

static bench *connected(double truth) {
    bench *b = bench_new(&MODEL, PINS);
#ifdef DRIVER_BH1750
    bench_volts(b, PIN_DVI, 0); /* the circuit of its technical note */
#endif
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, KNOB, truth);
    bench_stimulus(b, STIM_DEVIATION, 0);
#ifdef SLOWNESS
    bench_stimulus(b, SLOWNESS, 1);
#endif
#ifdef DRIVER_LTR303
    bench_param(b, PARAM_START_UP, START_UP);
#endif
#ifdef DRIVER_TMP112
    bench_param(b, PARAM_TYPICAL, 0.026); /* the sensors of 2009, slower than those of today */
    bench_param(b, PARAM_LONGEST, 0.035);
#endif
    bench_power(b, true);
#ifdef DRIVER_BH1750
    bench_volts(b, PIN_DVI, 3.3);
    bench_run(b, bench_now(b) + NH_MS);
#endif
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}

static void read_well(bench *b, row want) {
    NUMBER milli = 1;
    nh_time start = bench_now(b);
    CHECK(READ(0, ADDRESS, &milli) == HAL_OK);
    CHECK_NEAR(milli / 1000.0, want.truth, want.near);
    CHECK((double)(bench_now(b) - start) < LONGEST * (double)NH_S);
    CHECK(bench_load(b, PIN_VDD) < STANDBY);
}

static void reads_the_sensor(void) {
    static const double fast[] = {0, 0, 0.05};
    for (int hurry = 0; hurry < 3; hurry++)
        for (int i = 0; i < ROW_COUNT; i++) {
            bench *b = connected(ROWS[i].truth);
            BUS.hurry = hurry ? 0.99e-3 : 0;
            BUS.fast = fast[hurry];     /* the oscillator of a small processor */
            for (int n = 0; n < 2; n++) /* just after the supply came, and later */
                read_well(b, ROWS[i]);
            bench_stimulus(b, KNOB, ROWS[0].truth);
            read_well(b, ROWS[0]);
            CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
            bench_free(b);
        }
}

/* One lost byte makes an error or a second try, and the next time all is well. */
static void survives_a_refused_byte(void) {
    int refusals = 0;
    for (long byte = 0; byte < 60; byte++) {
        bench *b = connected(ROWS[1].truth);
        BUS.refused = byte;
        NUMBER milli = 7;
        int e = READ(0, ADDRESS, &milli);
        CHECK(e == HAL_OK || (e == HAL_ENACK && milli == 7));
        CHECK(e != HAL_OK || fabs(milli / 1000.0 - ROWS[1].truth) <= ROWS[1].near);
        refusals += e != HAL_OK;
        BUS.refused = -1;
        read_well(b, ROWS[1]);
        bench_free(b);
    }
#ifdef DRIVER_BH1750 /* which says each command twice: only the address of the answer is left */
    CHECK(refusals == 1);
#else
    CHECK(refusals > 5);
#endif
}

/* The processor alone starts again, at any byte. */
static void goes_on_after_a_reset(void) {
    for (volatile long byte = 0; byte < 40; byte++) {
        bench *volatile b = connected(ROWS[1].truth);
        BUS.reset_at = byte;
        NUMBER milli = 7;
        if (!setjmp(BUS.reset))
            READ(0, ADDRESS, &milli);
        BUS.reset_at = -1;
        BUS.error = HAL_ETIMEOUT;
        BUS.errors = 1;
        read_well(b, ROWS[1]);
        bench_free(b);
    }
}

static void knows_who_answers(void) {
    bench *b = connected(ROWS[1].truth);
    NUMBER milli = 7;
    CHECK(READ(0, ADDRESS + 1, &milli) == HAL_ENACK && milli == 7);
#ifndef ANONYMOUS /* which has no register that says who it is */
    BUS.answer = STRANGER;
    CHECK(READ(0, ADDRESS, &milli) == HAL_EDATA && milli == 7);
#endif
    bench_free(b);
}

int main(void) {
    reads_the_sensor();
    survives_a_refused_byte();
    goes_on_after_a_reset();
    knows_who_answers();
    return 0;
}
