/* The drivers of Sensirion's sensors with the models on the other side of the bus. */
#include "sensirion.h"

#include "bus.h"

#if defined(SHT30)
#include "sht30_drv.h"
enum { ADDRESS = 0x44, FULL = 65535, LONGEST_MS = 17, PINS = 9, CALL_BYTES = 10 };
#define MODEL sht30
typedef sht30_sample sample;
static int read_it(sample *out) {
    return sht30_read(0, ADDRESS, out);
}
#elif defined(SHTC3)
#include "shtc3_drv.h"
enum { ADDRESS = 0x70, FULL = 65536, LONGEST_MS = 17, PINS = 5, CALL_BYTES = 16 };
#define MODEL shtc3
typedef shtc3_sample sample;
static int read_it(sample *out) {
    return shtc3_read(0, ADDRESS, out);
}
#elif defined(SGP40)
#include "sgp40_drv.h"
enum { ADDRESS = 0x59, LONGEST_MS = 33, PINS = 7, CALL_BYTES = 13 };
#define MODEL sgp40
#else
#include "scd40_drv.h"
enum { ADDRESS = 0x62, FULL = 65535, PINS = 21 };
#define MODEL scd40
typedef scd40_sample sample;
#endif

extern const nh_model MODEL;

static bench *connected(double celsius, double percent) {
    bench *b = bench_new(&MODEL, PINS);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_DEVIATION, 0);
#ifdef SGP40
    (void)celsius, (void)percent;
    bench_stimulus(b, STIM_VOC, 0.5);
#else
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_HUMIDITY, percent / 100);
#endif
#ifdef SCD40
    bench_stimulus(b, STIM_CO2, 800);
#else
    bench_stimulus(b, STIM_SLOWNESS, 1);
#endif
    bench_power(b, true);
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}

#if defined(SHT30) || defined(SHTC3)
static void read_well(double celsius, double percent) {
    sample s;
    CHECK(read_it(&s) == HAL_OK);
    CHECK_NEAR(s.centi_celsius, celsius * 100, 1);
    CHECK_NEAR(s.centi_percent, percent * 100, 1);
}

/* Every word that can come, against the formulas of the sheet. */
static void converts_and_rounds(void) {
    bench *b = connected(25, 50);
    wait_ms(b, 10);
    for (unsigned raw = 0; raw < 65536; raw++) {
        uint8_t bytes[6];
        sample s;
        compose(bytes, (unsigned[]){raw, 65535 - raw}, 2);
        BUS.answer = bytes;
        CHECK(read_it(&s) == HAL_OK);
        CHECK_NEAR(s.centi_celsius, (-45 + 175.0 * raw / FULL) * 100, 0.5); /* a half goes up */
        CHECK_NEAR(s.centi_percent, 100.0 * (65535 - raw) / FULL * 100, 0.5);
    }
    bench_free(b);
}

static void reads_the_air(void) {
    static const double ROWS[][2] = {{25, 50}, {-40, 0}, {125, 100}, {-9.99, 33.33}, {59.4, 87.6}};
    for (int hurry = 0; hurry < 3; hurry++)
        for (int i = 0; i < 5; i++) {
            bench *b = connected(ROWS[i][0], ROWS[i][1]);
            wait_ms(b, 2);
            BUS.hurry = hurry ? 0.99e-3 : 0;
            BUS.fast = hurry == 2 ? 0.05 : 0;
            double start = (double)bench_now(b) / NH_MS;
            read_well(ROWS[i][0], ROWS[i][1]);
            CHECK((double)bench_now(b) / NH_MS - start < LONGEST_MS + 1);
            for (int n = 0; n < 3; n++)
                read_well(ROWS[i][0], ROWS[i][1]);
            CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
            CHECK(bench_load(b, PIN_VDD) < 0.4e-6); /* asleep */
            bench_free(b);
        }
}

static void waits_for_a_sensor_that_starts(void) {
    for (int us = 0; us < 1200; us += 50) {
        bench *b = connected(25, 50);
        wait_ms(b, us * 1e-3);
        read_well(25, 50);
        bench_free(b);
    }
}

static void survives_a_refused_byte(void) {
    int errors = 0;
    for (long byte = 0; byte < CALL_BYTES; byte++) {
        bench *b = connected(25, 50);
        sample s = {7, 7};
        wait_ms(b, 2);
        BUS.refused = byte;
        int e = read_it(&s);
        CHECK(e == HAL_OK ? s.centi_celsius == 2500 : e == HAL_ENACK && s.centi_celsius == 7);
        errors += e != HAL_OK;
        BUS.refused = -1;
        wait_ms(b, 20);
        read_well(25, 50);
        bench_free(b);
    }
    CHECK(errors > 0);
}

static void goes_on_after_a_reset(void) {
    for (volatile long byte = 0; byte < CALL_BYTES; byte++) {
        bench *volatile b = connected(25, 50);
        sample s;
        wait_ms(b, 2);
        BUS.reset_at = byte;
        if (!setjmp(BUS.reset))
            (void)read_it(&s);
        BUS.reset_at = -1;
        BUS.error = HAL_ETIMEOUT;
        BUS.errors = 1;
        read_well(25, 50);
        bench_free(b);
    }
}

static void finds_a_wrong_bit(void) {
    uint8_t bytes[6];
    for (int bit = 0; bit < 48; bit++) {
        bench *b = connected(25, 50);
        sample s = {7, 7};
        wait_ms(b, 2);
        compose(bytes, (unsigned[]){0x6666, 0x8000}, 2);
        bytes[bit / 8] ^= (uint8_t)(1 << bit % 8);
        BUS.answer = bytes;
        CHECK(read_it(&s) == HAL_EDATA && s.centi_celsius == 7 && s.centi_percent == 7);
        bench_free(b);
    }
}

int main(void) {
    converts_and_rounds();
    reads_the_air();
    waits_for_a_sensor_that_starts();
    survives_a_refused_byte();
    goes_on_after_a_reset();
    finds_a_wrong_bit();
    return 0;
}
#endif

#ifdef SGP40
static int read_it(uint16_t *ticks) {
    return sgp40_read(0, ADDRESS, SGP40_CENTI_CELSIUS, SGP40_CENTI_PERCENT, ticks);
}

static void reads_the_air(void) {
    for (int hurry = 0; hurry < 3; hurry++) {
        bench *b = connected(0, 0);
        uint16_t v[2] = {0, 0};
        BUS.hurry = hurry ? 0.99e-3 : 0;
        BUS.fast = hurry == 2 ? 0.05 : 0; /* the oscillator of a small processor */
        for (int i = 0; i < 2; i++) {
            CHECK(read_it(&v[i]) == HAL_OK);
            wait_ms(b, 900);
        }
        CHECK(v[0] < v[1] - 1000 && v[1] == 30000);
        CHECK(bench_load(b, PIN_VDDH) > 2e-3 && sgp40_off(0, ADDRESS) == HAL_OK && bench_load(b, PIN_VDDH) == 0);
        CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
        bench_free(b);
    }
}

/* Section 4.3: RH * 65535 / 100 and (T + 45) * 65535 / 175; the model checks the words, so
 * any air may be told, also one that is out of range. */
static void tells_any_air(void) {
    bench *b = connected(0, 0);
    uint16_t v;
    wait_ms(b, 1);
    for (int i = -9000; i <= 32767; i += 997)
        CHECK(sgp40_read(0, ADDRESS, (int16_t)i, (uint16_t)(i + 9000), &v) == HAL_OK);
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void bears_what_goes_wrong(void) {
    uint8_t bytes[3];
    for (volatile long byte = 0; byte < CALL_BYTES; byte++) {
        bench *volatile b = connected(0, 0);
        uint16_t v = 7;
        wait_ms(b, 1);
        BUS.refused = byte;
        int e = read_it(&v);
        CHECK(e == HAL_OK || (e == HAL_ENACK && v == 7));
        BUS.refused = -1;
        BUS.reset_at = BUS.bytes + byte;
        if (!setjmp(BUS.reset))
            (void)read_it(&v);
        BUS.reset_at = -1;
        BUS.error = HAL_ETIMEOUT;
        BUS.errors = 1;
        CHECK(read_it(&v) == HAL_OK);
        compose(bytes, (unsigned[]){0x6666}, 1);
        bytes[1] ^= 1;
        BUS.answer = bytes;
        v = 7;
        CHECK(read_it(&v) == HAL_EDATA && v == 7);
        bench_free(b);
    }
}

int main(void) {
    reads_the_air();
    tells_any_air();
    bears_what_goes_wrong();
    return 0;
}
#endif

#ifdef SCD40
static void read_well(bench *b, double celsius, double percent) {
    sample s;
    int e = HAL_EDATA;
    for (int i = 0; i < 60 && (e = scd40_read(0, ADDRESS, &s)) == SCD40_WAIT; i++)
        wait_ms(b, 100);
    CHECK(e == HAL_OK && s.ppm == 800);
    CHECK_NEAR(s.centi_celsius, celsius * 100, 1);
    CHECK_NEAR(s.centi_percent, percent * 100, 1);
}

static void reads_the_air(void) {
    static const double ROWS[][2] = {{25, 37}, {-10, 0}, {60, 100}};
    for (int hurry = 0; hurry < 3; hurry++)
        for (int i = 0; i < 3; i++) {
            bench *b = connected(ROWS[i][0], ROWS[i][1]);
            BUS.hurry = hurry ? 0.99e-3 : 0;
            BUS.fast = hurry == 2 ? 0.05 : 0; /* the oscillator of a small processor */
            CHECK(scd40_start(0, ADDRESS) == HAL_OK);
            for (int n = 0; n < 3; n++)
                read_well(b, ROWS[i][0], ROWS[i][1]);
            CHECK(bench_faults(b) == 0 && bench_log(b)[0] == 0);
            bench_free(b);
        }
}

/* The processor was reset at any byte, and starts the sensor again. */
static void goes_on_after_a_reset(void) {
    for (volatile long byte = 0; byte < 30; byte++) {
        bench *volatile b = connected(25, 37);
        sample s;
        wait_ms(b, 31);
        BUS.reset_at = byte;
        if (!setjmp(BUS.reset)) {
            CHECK(scd40_start(0, ADDRESS) == HAL_OK);
            wait_ms(b, 5000);
            while (BUS.bytes <= byte)
                CHECK(scd40_read(0, ADDRESS, &s) >= 0);
        }
        BUS.reset_at = -1;
        BUS.error = HAL_ETIMEOUT;
        BUS.errors = 1;
        CHECK(scd40_start(0, ADDRESS) == HAL_OK);
        read_well(b, 25, 37);
        bench_free(b);
    }
}

static void bears_what_goes_wrong(void) {
    uint8_t bytes[9];
    int errors = 0;
    for (long byte = 0; byte < 22; byte++) {
        bench *b = connected(25, 37);
        sample s = {7, 7, 7};
        CHECK(scd40_start(0, ADDRESS) == HAL_OK);
        wait_ms(b, 5000);
        BUS.refused = BUS.bytes + byte;
        int e = scd40_read(0, ADDRESS, &s);
        CHECK(e == HAL_OK ? s.ppm == 800 : e == HAL_ENACK && s.ppm == 7);
        errors += e != HAL_OK;
        BUS.refused = -1;
        read_well(b, 25, 37);
        compose(bytes, (unsigned[]){0x8006, 0x6666, 0x8000}, 3);
        bytes[byte % 3] ^= 0x10;
        BUS.answer = bytes;
        s.ppm = 7;
        CHECK(scd40_read(0, ADDRESS, &s) == HAL_EDATA && s.ppm == 7);
        bench_free(b);
    }
    CHECK(errors > 0);
}

int main(void) {
    reads_the_air();
    goes_on_after_a_reset();
    bears_what_goes_wrong();
    return 0;
}
#endif
