/* RV-3028-C7 against its application manual rev. 1.1; pages stand at the checks. */
#include "bench.h"

extern const nh_model rv3028;

#define PUT(b, ...)                                                                                                    \
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){__VA_ARGS__}, sizeof((const uint8_t[]){__VA_ARGS__}),         \
                          true) == (int)sizeof((const uint8_t[]){__VA_ARGS__}))

static void get(bench *b, uint8_t at, uint8_t *in, int n) {
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, n) == n);
}
static uint8_t one(bench *b, uint8_t at) {
    uint8_t v;
    get(b, at, &v, 1);
    return v;
}
static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static bench *powered(void) {
    bench *b = bench_new(&rv3028, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3.3);
    bench_volts(b, PIN_VBACKUP, 3);
    bench_volts(b, PIN_EVI, 0);
    bench_wire(b, PIN_EVI, NH_LOW);
    bench_pull_up(b, PIN_INT);
    bench_power(b, true);
    later(b, 210 * NH_MS);
    return b;
}

static void evi(bench *b, bool high) {
    bench_volts(b, PIN_EVI, high ? 3 : 0);
    bench_wire(b, PIN_EVI, high ? NH_HIGH : NH_LOW);
}

/* Pages 41, 42 and 100. */
static void at_first(void) {
    bench *b = bench_new(&rv3028, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3.3);
    bench_power(b, true);
    later(b, 100 * NH_MS);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0}, 1, true) < 1);
    later(b, 50 * NH_MS);
    CHECK(one(b, 0x0e) == 0x81);
    later(b, 60 * NH_MS);
    static const uint8_t expected[0x20] = {0, 0, 0, 0, 1, 1, 0, 0x80, 0x80, 0x80, 0, 0, 0, 0, 0x01};
    uint8_t in[0x20];
    get(b, 0, in, 0x20);
    for (int i = 0; i < 0x20; i++)
        CHECK(in[i] == expected[i]);
    CHECK(one(b, 0x35) == 0xc0 && one(b, 0x36) == 0 && one(b, 0x37) == 0x10);
    CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), 32768, 0);
    later(b, NH_S);
    CHECK(one(b, 0x0e) == 0x11 && one(b, 0) == 1 && one(b, 0x1b) == 1);
    /* 45 nA, and 1 uA for the wave at 3 V; page 97 counts 10 pF x V x Hz. */
    PUT(b, 0x35, 0x40);
    CHECK_NEAR(bench_load(b, PIN_VDD), 45e-9, 1e-12);
    CHECK(bench_drives(b, PIN_CLKOUT) == NH_LOW);
    /* At one count of the offset, 0.9537 ppm, a 1 Hz wave is that much faster. */
    PUT(b, 0x36, 0x40);
    PUT(b, 0x35, 0x83);
    CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), 64 * (1 + 128 * 0.9537e-6), 1e-5);
    bench_free(b);
}

static void after(bench *b, const uint8_t from[7], const uint8_t to[7]) {
    uint8_t out[8] = {0}, in[7];
    for (int i = 0; i < 7; i++)
        out[i + 1] = from[i];
    CHECK(bench_i2c_write(b, PORT_I2C, out, 8, true) == 8);
    later(b, 1010 * NH_MS);
    get(b, 0, in, 7);
    for (int i = 0; i < 7; i++)
        CHECK(in[i] == to[i]);
}
#define DATE(...) ((const uint8_t[7]){__VA_ARGS__})

static void calendar(void) {
    bench *b = powered();
    after(b, DATE(0x59, 0x59, 0x23, 6, 0x28, 0x02, 0x28), DATE(0, 0, 0, 0, 0x29, 0x02, 0x28));
    after(b, DATE(0x59, 0x59, 0x23, 1, 0x28, 0x02, 0x27), DATE(0, 0, 0, 2, 0x01, 0x03, 0x27));
    after(b, DATE(0x59, 0x59, 0x23, 1, 0x31, 0x12, 0x99), DATE(0, 0, 0, 2, 0x01, 0x01, 0x00));
    /* Changing to twelve hours changes the hour that stands there: 23 is 11 PM. */
    PUT(b, 0x00, 0x00, 0x00, 0x23);
    PUT(b, 0x10, 0x02);
    CHECK(one(b, 2) == 0x31);
    after(b, DATE(0x59, 0x59, 0x31, 1, 0x05, 0x06, 0x27), DATE(0, 0, 0x12, 2, 0x06, 0x06, 0x27));
    after(b, DATE(0x59, 0x59, 0x11, 1, 0x05, 0x06, 0x27), DATE(0, 0, 0x32, 1, 0x05, 0x06, 0x27));
    /* The second counter knows nothing of that and carries through its bytes. */
    PUT(b, 0x10, 0x01);
    PUT(b, 0x1b, 0xff, 0xff, 0xff, 0x01);
    later(b, 1010 * NH_MS);
    uint8_t in[4];
    get(b, 0x1b, in, 4);
    CHECK(in[0] == 0 && in[1] == 0 && in[2] == 0 && in[3] == 2);
    bench_free(b);
}

/* Pages 61 to 69. */
static void alarm_and_timer(void) {
    bench *b = powered();
    PUT(b, 0x07, 0x09, 0x07, 0x80);
    PUT(b, 0x10, 0x08);
    after(b, DATE(0x59, 0x08, 0x07, 1, 0x05, 0x06, 0x27), DATE(0, 0x09, 0x07, 1, 0x05, 0x06, 0x27));
    CHECK(one(b, 0x0e) & 0x04 && !bench_level(b, PIN_INT));
    PUT(b, 0x0e, 0xfb);
    CHECK(bench_level(b, PIN_INT) && !(one(b, 0x0e) & 0x04));
    /* 100 counts of 4096 Hz: INT 122 us long, again and again. */
    PUT(b, 0x0a, 100, 0);
    PUT(b, 0x10, 0x10);
    PUT(b, 0x0f, 0x84);
    CHECK(one(b, 0x0c) > 90 && one(b, 0x0a) == 100);
    const bench_edge *edges;
    int before = bench_edges(b, &edges);
    later(b, 100 * NH_MS);
    int n = bench_edges(b, &edges), falls = 0;
    nh_time fall = 0;
    for (int i = before; i < n; i++) {
        if (edges[i].pin != PIN_INT)
            continue;
        if (!edges[i].high) {
            if (falls++)
                CHECK_NEAR((double)(edges[i].at - fall), 100.0 / 4096 * NH_S, NH_US);
            fall = edges[i].at;
        } else {
            CHECK_NEAR((double)(edges[i].at - fall), 122.0 * NH_US, NH_US);
        }
    }
    CHECK(falls == 4);
    /* Once: the enable bit goes away. */
    PUT(b, 0x0f, 0x04);
    later(b, 50 * NH_MS);
    CHECK(one(b, 0x0f) == 0 && one(b, 0x0e) & 0x08);
    bench_free(b);
}

/* Pages 54 to 57: what stands in RAM is gone at the next reading, and what is in the EEPROM stays. */
static void memory(void) {
    bench *b = powered();
    PUT(b, 0x0f, 0x08);
    PUT(b, 0x25, 0x05, 0xa7);
    PUT(b, 0x27, 0x21);
    CHECK(!(one(b, 0x0e) & 0x80)); /* 00h did not come first */
    PUT(b, 0x27, 0x00);
    PUT(b, 0x27, 0x21);
    CHECK(one(b, 0x0e) & 0x80);
    later(b, 17 * NH_MS);
    CHECK(!(one(b, 0x0e) & 0x80));
    PUT(b, 0x35, 0x85);
    PUT(b, 0x27, 0x00);
    PUT(b, 0x27, 0x11);
    later(b, 64 * NH_MS);
    PUT(b, 0x35, 0x81);
    PUT(b, 0x0f, 0x00);
    /* All supplies away. */
    bench_volts(b, PIN_VDD, 0);
    later(b, 10 * NH_MS);
    bench_volts(b, PIN_VDD, 3.3);
    later(b, 220 * NH_MS);
    CHECK(one(b, 0x0e) & 0x01 && one(b, 0x35) == 0x85);
    PUT(b, 0x0f, 0x08);
    PUT(b, 0x25, 0x05);
    PUT(b, 0x27, 0x00);
    PUT(b, 0x27, 0x22);
    later(b, 2 * NH_MS);
    CHECK(one(b, 0x26) == 0xa7);
    /* The password (pages 87 to 89) keeps the time from being written, and is never read. */
    PUT(b, 0x31, 1, 2, 3, 4);
    PUT(b, 0x30, 255);
    PUT(b, 0x01, 0x33);
    CHECK(one(b, 0x01) == 0 && one(b, 0x31) == 0);
    PUT(b, 0x21, 1, 2, 3, 4);
    PUT(b, 0x01, 0x33);
    CHECK(one(b, 0x01) == 0x33);
    CHECK(bench_faults(b) == 0);
    /* While the switch to VBACKUP is on, the EEPROM is out of reach. */
    PUT(b, 0x37, 0x1c);
    PUT(b, 0x27, 0x00);
    PUT(b, 0x27, 0x22);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

/* Pages 45 to 48 and 74 to 80. */
static void on_the_cell(void) {
    bench *b = powered();
    PUT(b, 0x0e, 0x00);
    PUT(b, 0x13, 0x05); /* a stamp when it changes over */
    PUT(b, 0x10, 0x80);
    PUT(b, 0x37, 0x5c); /* level, with an interrupt */
    after(b, DATE(0x10, 0x20, 0x07, 1, 0x05, 0x06, 0x27), DATE(0x11, 0x20, 0x07, 1, 0x05, 0x06, 0x27));
    bench_volts(b, PIN_VDD, 0);
    later(b, 2 * NH_MS);
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){0}, 1, true) < 1);
    CHECK(bench_drives(b, PIN_INT) == NH_LOW && bench_drives(b, PIN_CLKOUT) == NH_LOW);
    CHECK_NEAR(bench_load(b, PIN_VBACKUP), 115e-9, 1e-12);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0, 0);
    later(b, 10 * NH_S);
    bench_volts(b, PIN_VDD, 3.3);
    later(b, 2 * NH_MS);
    uint8_t in[7];
    CHECK(one(b, 0) == 0x21);
    CHECK(one(b, 0x0e) & 0x20 && one(b, 0x0e) & 0x02);
    get(b, 0x14, in, 7);
    CHECK(in[0] == 1 && in[1] == 0x11 && in[2] == 0x20 && in[3] == 0x07 && in[4] == 5 && in[5] == 6 && in[6] == 0x27);
    CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), 32768, 0);
    /* The other mode, while VDD is lower than the cell. */
    PUT(b, 0x0e, 0x00);
    PUT(b, 0x37, 0x54);
    bench_volts(b, PIN_VDD, 2.9);
    later(b, 2 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VBACKUP), 95e-9, 1e-12);
    bench_volts(b, PIN_VDD, 3.3);
    later(b, 2 * NH_MS);
    /* The charger and its resistors. */
    PUT(b, 0x37, 0x31);
    CHECK_NEAR(bench_tuned(b, ELEM_CHARGER_CLOSED), 1, 0);
    CHECK_NEAR(bench_tuned(b, ELEM_CHARGER_RON), 5500, 0);
    bench_free(b);
}

/* Pages 70 to 72. */
static void events(void) {
    bench *b = powered();
    PUT(b, 0x0e, 0x00);
    PUT(b, 0x13, 0x44); /* rising edges, the first one is kept */
    PUT(b, 0x10, 0x84);
    evi(b, true);
    CHECK(!bench_level(b, PIN_INT) && one(b, 0x0e) & 0x02);
    evi(b, false);
    later(b, 1010 * NH_MS);
    evi(b, true);
    uint8_t in[2];
    get(b, 0x14, in, 2);
    CHECK(in[0] == 2 && in[1] == 0);
    evi(b, false);
    PUT(b, 0x0e, 0x00);
    CHECK(bench_level(b, PIN_INT));
    /* Filtered with 15.6 ms: 10 ms are nothing, 40 ms are an event. */
    PUT(b, 0x13, 0x64);
    evi(b, true);
    later(b, 10 * NH_MS);
    evi(b, false);
    later(b, 40 * NH_MS);
    CHECK(!(one(b, 0x0e) & 0x02));
    evi(b, true);
    later(b, 40 * NH_MS);
    CHECK(one(b, 0x0e) & 0x02);
    bench_free(b);
}

/* Pages 49 to 51: an interrupt starts the wave. */
static void woken(void) {
    bench *b = powered();
    PUT(b, 0x35, 0x44);
    PUT(b, 0x0e, 0x00);
    PUT(b, 0x12, 0x01);
    PUT(b, 0x10, 0x60);
    CHECK(bench_drives(b, PIN_CLKOUT) == NH_LOW);
    later(b, NH_S);
    CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), 32, 1e-9);
    PUT(b, 0x10, 0x00);
    PUT(b, 0x0e, 0x00);
    CHECK(bench_drives(b, PIN_CLKOUT) == NH_LOW);
    bench_free(b);
}

int main(void) {
    at_first();
    calendar();
    alarm_and_timer();
    memory();
    on_the_cell();
    events();
    woken();
    return 0;
}
