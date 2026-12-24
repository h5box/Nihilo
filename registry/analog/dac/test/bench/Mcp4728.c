/* MCP4728 against DS22187E: figures 5-7 to 5-15, tables 4-2 and 4-5. */
#include "bench.h"

extern const nh_model mcp4728;

static bench *b;
static const int SOURCES[4] = {ELEM_AMPLIFIERA_VOLTS, ELEM_AMPLIFIERB_VOLTS, ELEM_AMPLIFIERC_VOLTS,
                               ELEM_AMPLIFIERD_VOLTS};

static bool gives(const double *expected) {
    bool all = true;
    for (int i = 0; i < 4; i++) {
        double off = bench_tuned(b, SOURCES[i]) - expected[i];
        all &= off < 1e-6 && off > -1e-6;
    }
    return all;
}

static void writes(const uint8_t *bytes, int n) {
    CHECK(bench_i2c_write(b, PORT_I2C, bytes, n, true) == n);
}

static void reads(int channel, const uint8_t *expected) {
    uint8_t in[24];
    CHECK(bench_i2c_read(b, PORT_I2C, in, 24) == 24);
    for (int i = 0; i < 6; i++)
        CHECK(in[6 * channel + i] == expected[i]);
}

static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}

int main(void) {
    b = bench_new(&mcp4728, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_wire(b, PIN_LDAC, NH_HIGH);
    bench_power(b, true);
    later(NH_MS);
    /* The internal reference and code 0. */
    CHECK((gives((double[]){0, 0, 0, 0})));
    reads(3, (uint8_t[]){0xf0, 0x80, 0x00, 0xf0, 0x80, 0x00});
    CHECK_NEAR(bench_load(b, PIN_VDD), 800e-6, 1e-9);
    /* Fast: A and B, which show with LDAC. The reference stays the one inside. */
    writes((uint8_t[]){0x08, 0x00, 0x04, 0x00}, 4);
    CHECK((gives((double[]){0, 0, 0, 0})));
    bench_wire(b, PIN_LDAC, NH_LOW);
    later(NH_US);
    CHECK((gives((double[]){1.024, 0.512, 0, 0})));
    bench_wire(b, PIN_LDAC, NH_HIGH);
    later(NH_US);
    /* Two of any, with their own references: C with a gain of 2, D of the supply; UDAC says when. */
    writes((uint8_t[]){0x44, 0x98, 0x00, 0x47, 0x08, 0x00}, 6);
    CHECK((gives((double[]){1.024, 0.512, 2.048, 0})));
    CHECK(bench_i2c_general(b, PORT_I2C, 0x08));
    CHECK((gives((double[]){1.024, 0.512, 2.048, 2.5})));
    /* Bits for all: A and B get the supply, C loses its gain. */
    writes((uint8_t[]){0x82}, 1);
    CHECK((gives((double[]){2.5, 1.25, 2.048, 2.5})));
    writes((uint8_t[]){0xc0}, 1);
    CHECK((gives((double[]){2.5, 1.25, 1.024, 2.5})));
    /* B off with 1 kohm, C with 500 kohm. */
    writes((uint8_t[]){0xa1, 0xc0}, 2);
    CHECK(bench_tuned(b, ELEM_AMPLIFIERB_VOLTS) == 0 && bench_tuned(b, ELEM_AMPLIFIERC_VOLTS) == 0);
    CHECK_NEAR(bench_tuned(b, ELEM_GROUNDB_OHMS), 1e3, 1);
    CHECK_NEAR(bench_tuned(b, ELEM_GROUNDC_OHMS), 500e3, 1);
    CHECK_NEAR(bench_load(b, PIN_VDD), 400e-6, 1e-9);
    /* C and D in a row, with the EEPROM: RDY is low, and commands are lost. */
    writes((uint8_t[]){0x54, 0x01, 0x00, 0x92, 0x00}, 5);
    CHECK(bench_drives(b, PIN_RDY) == NH_LOW);
    writes((uint8_t[]){0x0f, 0xff}, 2);
    CHECK((gives((double[]){2.5, 0, 0.3125, 0.512})));
    reads(2, (uint8_t[]){0x60, 0x01, 0x00, 0x60, 0x01, 0x00});
    later(26 * NH_MS);
    CHECK(bench_drives(b, PIN_RDY) == NH_Z);
    /* One with the EEPROM. */
    writes((uint8_t[]){0x5a, 0x80, 0x10}, 3);
    later(26 * NH_MS);
    /* A reset brings back what is kept. */
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06));
    CHECK((gives((double[]){0, 0.008, 0.3125, 0.512})));
    /* 4.096 V are not to be had from 3 V. */
    writes((uint8_t[]){0x40, 0x9f, 0xff}, 3);
    bench_volts(b, PIN_VDD, 3);
    later(NH_MS);
    CHECK_NEAR(bench_tuned(b, ELEM_AMPLIFIERA_VOLTS), 3, 1e-6);
    /* A new address takes what cannot be done here. */
    CHECK(bench_i2c_write(b, PORT_I2C, (uint8_t[]){0x61, 0x66, 0x67}, 3, true) < 3);
    bench_free(b);
    return 0;
}
