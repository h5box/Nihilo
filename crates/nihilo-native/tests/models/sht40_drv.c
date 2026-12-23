/* The driver of the SHT40 with the model on the other side of the bus. */
#include "sht40_drv.h"
#include "bus.h"

#include <math.h>
#include <string.h>

extern const nh_model sht40;

enum { ADDRESS = 0x44 };

static bench *connected(double celsius, double percent) {
    bench *b = bench_new(&sht40, 4);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_HUMIDITY, percent / 100);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_NOISE, 0);
    bench_stimulus(b, STIM_SLOWNESS, 0);
    bench_power(b, true);
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static double seconds(const bench *b) {
    return (double)bench_now(b) * 1e-12;
}

static uint8_t crc(const uint8_t *word) {
    unsigned message = (unsigned)(word[0] << 8 | word[1]) ^ 0xff00;
    for (int i = 0; i < 16; i++)
        message = message & 0x8000 ? (message << 1 ^ 0x3100) & 0xffff : message << 1 & 0xffff;
    return (uint8_t)(message >> 8);
}
static void compose(uint8_t *bytes, unsigned t, unsigned rh) {
    uint8_t all[] = {(uint8_t)(t >> 8), (uint8_t)t, 0, (uint8_t)(rh >> 8), (uint8_t)rh, 0};
    all[2] = crc(all), all[5] = crc(all + 3);
    memcpy(bytes, all, 6);
}

/* Every value the sensor can send, against the formulas of section 4.6. */
static void converts_and_rounds(void) {
    bench *b = connected(25, 50);
    wait_ms(b, 10);
    for (unsigned raw = 0; raw < 65536; raw++) {
        uint8_t bytes[6];
        sht40_sample s;
        compose(bytes, raw, raw);
        BUS.answer = bytes;
        CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK);
        double percent = -6 + 125.0 * raw / 65535;
        percent = percent < 0 ? 0 : percent > 100 ? 100 : percent;
        CHECK(s.centi_celsius == lround((-45 + 175.0 * raw / 65535) * 100));
        CHECK(s.centi_percent == lround(percent * 100));
    }
    bench_free(b);
}

static void reads_the_sensor(void) {
    static const double air[][2] = {{25, 50}, {-40, 0}, {125, 100}, {-9.99, 33.33}, {59.4, 87.6}};
    for (int i = 0; i < 5; i++) {
        bench *b = connected(air[i][0], air[i][1]);
        wait_ms(b, 10);
        double start = seconds(b);
        sht40_sample s;
        CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK);
        CHECK_NEAR(s.centi_celsius, air[i][0] * 100, 0.7);
        CHECK_NEAR(s.centi_percent, air[i][1] * 100, 0.7);
        CHECK(seconds(b) - start < 10.3e-3 && BUS.transfers == 2);
        CHECK(bench_log(b)[0] == 0);
        bench_free(b);
    }
}

/* The best repeatability of tables 1 and 2: three standard deviations are 0.04 C
 * and 0.08 % relative humidity. */
static void asks_for_the_best_precision(void) {
    bench *b = connected(25, 50);
    bench_stimulus(b, STIM_NOISE, 1);
    int widest = 0;
    for (int i = 0; i < 300; i++) {
        sht40_sample s;
        wait_ms(b, 10);
        CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK);
        CHECK_NEAR(s.centi_celsius, 2500, 4.5);
        CHECK_NEAR(s.centi_percent, 5000, 8.5);
        widest = s.centi_celsius > widest ? s.centi_celsius : widest;
    }
    CHECK(widest > 2501);
    bench_free(b);
}

/* The longest times of the datasheet, and a sleep that ends a tick early. */
static void waits_for_the_slowest_sensor(void) {
    for (int hurry = 0; hurry < 2; hurry++) {
        bench *b = connected(25, 50);
        bench_stimulus(b, STIM_SLOWNESS, 1);
        wait_ms(b, 10);
        BUS.hurry = hurry * 0.99e-3;
        sht40_sample s;
        CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK && s.centi_celsius == 2500);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* Called as soon as the supply is there: the sensor needs up to 1 ms. */
static void waits_for_a_sensor_that_starts(void) {
    for (int us = 0; us < 1100; us += 50) {
        bench *b = connected(25, 50);
        bench_power(b, false);
        bench_stimulus(b, STIM_SLOWNESS, 1);
        bench_power(b, true);
        wait_ms(b, us * 1e-3);
        sht40_sample s;
        CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK && s.centi_celsius == 2500);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* The processor was reset while the sensor measured or heated. */
static void interrupts_a_busy_sensor(void) {
    static const uint8_t before[] = {0xfd, 0xf6, 0xe0, 0x89, 0x94, 0x15};
    for (int i = 0; i < 6; i++)
        for (double ms = 0; ms < 10; ms += 0.3) {
            bench *b = connected(25, 50);
            bench_stimulus(b, STIM_SLOWNESS, 1);
            wait_ms(b, 10);
            CHECK(bench_i2c_write(b, PORT_I2C, &before[i], 1, true) == 1);
            wait_ms(b, ms);
            double start = seconds(b);
            sht40_sample s;
            CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK);
            CHECK_NEAR(s.centi_celsius, 2500, before[i] == 0x15 ? 40 : 0.7); /* it was warm */
            CHECK(seconds(b) - start < 13e-3 && bench_faults(b) == 0);
            bench_free(b);
        }
}

/* The sensor acknowledges three bytes: its address, the command, its address. One
 * of them lost makes a second try or an error, but no wrong value, and the next
 * call finds everything in order. */
static void survives_a_refused_byte(void) {
    for (long byte = 0; byte < 3; byte++) {
        bench *b = connected(25, 50);
        wait_ms(b, 10);
        BUS.refused = byte;
        sht40_sample s = {1, 2};
        CHECK(sht40_read(0, ADDRESS, &s) == (byte < 2 ? HAL_OK : HAL_ENACK));
        CHECK(s.centi_celsius == (byte < 2 ? 2500 : 1) && s.centi_percent == (byte < 2 ? 5000 : 2));
        CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK && s.centi_celsius == 2500);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

static void finds_every_wrong_bit(void) {
    bench *b = connected(25, 50);
    wait_ms(b, 10);
    for (int bit = 0; bit < 48; bit++) {
        uint8_t bytes[6];
        sht40_sample s = {1, 2};
        compose(bytes, 0x1234, 0xabcd);
        bytes[bit / 8] ^= (uint8_t)(1 << bit % 8);
        BUS.answer = bytes;
        CHECK(sht40_read(0, ADDRESS, &s) == HAL_EDATA);
        CHECK(s.centi_celsius == 1 && s.centi_percent == 2);
    }
    bench_free(b);
}

static const int BUS_ERRORS[] = {HAL_EBUS, HAL_ETIMEOUT};

/* The processor was reset while the sensor, or the display next to it, held the
 * data line. The first transfer fails, and frees the bus. */
static void starts_with_a_bus_that_is_held(void) {
    for (int i = 0; i < 2; i++)
        for (int busy = 0; busy < 2; busy++) {
            bench *b = connected(25, 50);
            wait_ms(b, 10);
            if (busy)
                CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0x39}, 1, true) == 1);
            BUS.error = BUS_ERRORS[i];
            BUS.errors = 1;
            sht40_sample s;
            CHECK(sht40_read(0, ADDRESS, &s) == HAL_OK);
            CHECK_NEAR(s.centi_celsius, 2500, 40);
            bench_free(b);
        }
}

static void gives_up_soon(void) {
    bench *b = connected(25, 50);
    wait_ms(b, 10);
    sht40_sample s;
    BUS.errors = -1;
    for (int i = 0; i < 2; i++) {
        double start = seconds(b);
        BUS.error = BUS_ERRORS[i];
        CHECK(sht40_read(0, ADDRESS, &s) == BUS_ERRORS[i]);
        CHECK(seconds(b) - start < 7e-3); /* 3 ms for each transfer */
    }
    BUS.error = 0;
    double start = seconds(b);
    CHECK(sht40_read(0, ADDRESS + 1, &s) == HAL_ENACK); /* nobody there */
    CHECK(seconds(b) - start < 3e-3);
    bench_free(b);
}

int main(void) {
    converts_and_rounds();
    reads_the_sensor();
    asks_for_the_best_precision();
    waits_for_the_slowest_sensor();
    waits_for_a_sensor_that_starts();
    interrupts_a_busy_sensor();
    survives_a_refused_byte();
    finds_every_wrong_bit();
    starts_with_a_bus_that_is_held();
    gives_up_soon();
    return 0;
}
