/* The AHT20 and its driver against the manual of July 2024. */
#include "aht20_drv.h"
#include "bus.h"

extern const nh_model aht20;

enum { ADDRESS = 0x38 };
static const uint8_t MEASURE[] = {0xac, 0x33, 0x00};

static bench *connected(double celsius, double percent, double slowness) {
    bench *b = bench_new(&aht20, 6);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_HUMIDITY, percent / 100);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, slowness);
    bench_power(b, true);
    bus_new(b, PORT_I2C, ADDRESS);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
/* The manual's own code for the checksum works bit by bit; this divides the whole message. */
static uint8_t crc_of(const uint8_t *b) {
    unsigned long long message = 0;
    for (int i = 0; i < 6; i++)
        message = message << 8 | b[i];
    message = (message ^ 0xffull << 40) << 8;
    for (int bit = 55; bit >= 8; bit--)
        if (message >> bit & 1)
            message ^= 0x131ull << (bit - 8);
    return (uint8_t)message;
}
static void compose(uint8_t *b, unsigned rh, unsigned t) {
    b[0] = 0x18;
    b[1] = (uint8_t)(rh >> 12), b[2] = (uint8_t)(rh >> 4), b[3] = (uint8_t)(rh << 4 | t >> 16);
    b[4] = (uint8_t)(t >> 8), b[5] = (uint8_t)t, b[6] = crc_of(b);
}
static void read_well(double celsius, double percent) {
    aht20_sample s;
    CHECK(aht20_read(0, ADDRESS, &s) == HAL_OK);
    CHECK_NEAR(s.centi_celsius, celsius * 100, 1);
    CHECK_NEAR(s.centi_percent, percent * 100, 1);
}

/* It works out -12.5 C, which it sends as 0x2ffab. */
static void measures_as_the_manual_says(void) {
    bench *b = connected(-12.5, 100, 1);
    uint8_t v[8];
    CHECK(bench_i2c_write(b, PORT_I2C, MEASURE, 3, true) < 1); /* 5 ms after the supply */
    wait_ms(b, 5.1);
    CHECK(bench_i2c_write(b, PORT_I2C, MEASURE, 3, true) == 3);
    CHECK_NEAR(bench_load(b, PIN_VDD), 570e-6, 1e-9);
    wait_ms(b, 79);
    CHECK(bench_i2c_read(b, PORT_I2C, v, 7) == 7 && v[0] == 0x98 && v[4] == 0); /* busy, nothing yet */
    CHECK(crc_of(v) == v[6]);
    bench_i2c_write(b, PORT_I2C, v, 0, true);
    wait_ms(b, 1);
    CHECK(bench_i2c_read(b, PORT_I2C, v, 8) == 8 && v[0] == 0x18 && crc_of(v) == v[6] && v[7] == 0xff);
    CHECK_NEAR((v[3] & 15) << 16 | v[4] << 8 | v[5], 0x2ffab, 100); /* -12.5 is rounded */
    CHECK((v[1] << 12 | v[2] << 4 | v[3] >> 4) == 0xfffff);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.2e-6, 1e-9);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void refuses_other_commands(void) {
    static const uint8_t other[] = {0xac, 0x34, 0x00};
    bench *b = connected(25, 50, 0);
    wait_ms(b, 6);
    CHECK(bench_i2c_write(b, PORT_I2C, other, 3, true) == 1 && bench_load(b, PIN_VDD) < 1e-6);
    bench_free(b);
}

static void converts_and_rounds(void) {
    bench *b = connected(25, 50, 0);
    for (unsigned raw = 0; raw < 1u << 20; raw += 37) {
        uint8_t bytes[7];
        aht20_sample s;
        compose(bytes, raw, 0xfffff - raw);
        BUS.answer = bytes;
        CHECK(aht20_read(0, ADDRESS, &s) == HAL_OK);
        /* It is cut once on the way, by less than a thousandth. */
        CHECK_NEAR(s.centi_percent, raw * 1e4 / 1048576, 0.501);
        CHECK_NEAR(s.centi_celsius, (0xfffff - raw) * 2e4 / 1048576 - 5000, 0.501);
    }
    bench_free(b);
}

static void reads_the_air(void) {
    static const double ROWS[][2] = {{25, 50}, {-40, 0}, {120, 99.9}, {-9.99, 33.33}, {59.4, 87.6}};
    for (int hurry = 0; hurry < 3; hurry++)
        for (int i = 0; i < 5; i++) {
            bench *b = connected(ROWS[i][0], ROWS[i][1], 1);
            BUS.hurry = hurry ? 0.99e-3 : 0;
            BUS.fast = hurry == 2 ? 0.05 : 0;
            for (int n = 0; n < 3; n++)
                read_well(ROWS[i][0], ROWS[i][1]);
            CHECK(bench_faults(b) == 0);
            bench_free(b);
        }
}

static void bears_what_goes_wrong(void) {
    volatile int errors = 0;
    for (volatile long byte = 0; byte < 6; byte++) {
        bench *volatile b = connected(25, 50, 1);
        aht20_sample s = {7, 7};
        wait_ms(b, 6);
        BUS.refused = byte;
        int e = aht20_read(0, ADDRESS, &s);
        CHECK(e == HAL_OK ? s.centi_celsius == 2500 : e == HAL_ENACK && s.centi_celsius == 7);
        errors += e != HAL_OK;
        BUS.refused = -1;
        BUS.reset_at = BUS.bytes + byte;
        if (!setjmp(BUS.reset))
            (void)aht20_read(0, ADDRESS, &s);
        BUS.reset_at = -1;
        BUS.error = HAL_ETIMEOUT;
        BUS.errors = 1;
        read_well(25, 50);
        bench_free(b);
    }
    CHECK(errors > 0);
    bench *b = connected(25, 50, 0);
    for (int bit = 0; bit < 58; bit++) {
        uint8_t bytes[7];
        aht20_sample s = {7, 7};
        compose(bytes, 0x80000, 0x60000);
        if (bit < 56) {
            bytes[bit / 8] ^= (uint8_t)(1 << bit % 8);
        } else { /* busy, or not calibrated, with a right checksum */
            bytes[0] = bit == 56 ? 0x98 : 0x10;
            bytes[6] = crc_of(bytes);
        }
        BUS.answer = bytes;
        CHECK(aht20_read(0, ADDRESS, &s) == HAL_EDATA && s.centi_celsius == 7 && s.centi_percent == 7);
    }
    bench_free(b);
}

int main(void) {
    measures_as_the_manual_says();
    refuses_other_commands();
    converts_and_rounds();
    reads_the_air();
    bears_what_goes_wrong();
    return 0;
}
