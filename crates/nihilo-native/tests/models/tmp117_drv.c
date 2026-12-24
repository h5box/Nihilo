/* The driver of the TMP117 with the model on the other side of the bus. */
#include "tmp117_drv.h"
#include "bus.h"

extern const nh_model tmp117;

enum { ADDRESS = 0x48 };

static bench *connected(double celsius) {
    bench *b = bench_new(&tmp117, 6);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_NOISE, 0);
    bench_stimulus(b, STIM_SLOWNESS, 1);
    bench_power(b, true);
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}

static void reads_the_sensor(void) {
    static const double air[] = {25, -40, 125, -9.99, 0, 59.4};
    for (int hurry = 0; hurry < 2; hurry++)
        for (int i = 0; i < 6; i++) {
            bench *b = connected(air[i]);
            BUS.hurry = hurry * 0.99e-3;
            int32_t milli = 1;
            /* twice: just after the supply came, and later */
            for (int n = 0; n < 2; n++) {
                CHECK(tmp117_read(0, ADDRESS, &milli) == HAL_OK);
                CHECK_NEAR(milli, air[i] * 1000, 4.9);
            }
            CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
            CHECK(bench_load(b, PIN_VDD) < 0.5e-6);
            bench_free(b);
        }
}

/* The oscillator inside a small processor is a few percent off. */
static void waits_with_a_fast_clock(void) {
    bench *b = connected(25);
    int32_t milli = 7;
    BUS.fast = 0.05;
    BUS.hurry = 0.99e-3;
    CHECK(tmp117_read(0, ADDRESS, &milli) == HAL_OK && milli == 25000);
    bench_free(b);
}

/* It never gets ready: something is broken, and firmware goes on without it. */
static void gives_up_soon(void) {
    bench *b = connected(25);
    int32_t milli = 7;
    BUS.fast = 0.5;
    double start = (double)bench_now(b);
    CHECK(tmp117_read(0, ADDRESS, &milli) == HAL_EDATA && milli == 7);
    CHECK((double)bench_now(b) - start < 0.2 * (double)NH_S);
    bench_free(b);
}

/* Eight transfers acknowledge bytes; one lost makes an error or a second try. */
static void survives_a_refused_byte(void) {
    for (long byte = 0; byte < 12; byte++) {
        bench *b = connected(25);
        BUS.refused = byte;
        int32_t milli = 7;
        int e = tmp117_read(0, ADDRESS, &milli);
        CHECK(e == HAL_OK ? milli == 25000 : e == HAL_ENACK && milli == 7);
        CHECK(tmp117_read(0, ADDRESS, &milli) == HAL_OK && milli == 25000);
        bench_free(b);
    }
}

static void knows_who_answers(void) {
    static const uint8_t other[] = {0x01, 0x90};
    bench *b = connected(25);
    int32_t milli = 7;
    BUS.answer = other;
    CHECK(tmp117_read(0, ADDRESS, &milli) == HAL_EDATA && milli == 7);
    CHECK(tmp117_read(0, ADDRESS + 1, &milli) == HAL_ENACK && milli == 7);
    bench_free(b);
}

int main(void) {
    reads_the_sensor();
    waits_with_a_fast_clock();
    gives_up_soon();
    survives_a_refused_byte();
    knows_who_answers();
    return 0;
}
