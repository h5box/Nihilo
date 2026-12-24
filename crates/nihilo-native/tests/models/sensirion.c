/* The sensors of Sensirion against their datasheets: the examples that these work out, the
 * tables of times and currents. The sensor is chosen with -D or a #define above. */
#include "sensirion.h"

/* The words that the datasheets write their checksums beside. */
static void knows_the_checksums(void) {
    static const unsigned ROWS[][2] = {{0xbeef, 0x92}, {0xa133, 0x1c}, {0x648b, 0xc7}, {0x8000, 0xa2},
                                       {0x6666, 0x93}, {0x01f4, 0x33}, {0x6667, 0xa2}, {0x5eb9, 0x3c},
                                       {0x07e6, 0x48}, {0xf896, 0x31}, {0x0440, 0x3f}};
    for (int i = 0; i < 11; i++)
        CHECK(crc_of(ROWS[i][0]) == ROWS[i][1]);
}

#if defined(SHT30) || defined(SHTC3)
static void set_air(bench *b, double celsius, double percent) {
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_HUMIDITY, percent / 100);
}
#endif

#ifdef SHT30
extern const nh_model sht30;
static bench *supplied(double slowness) {
    bench *b = bench_new(&sht30, 9);
    bench_wire(b, PIN_ADDR, NH_LOW);
    bench_volts(b, PIN_VDD, 3.3);
    set_air(b, 25, 50);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, slowness);
    bench_power(b, true);
    return b;
}
static bench *ready(void) {
    bench *b = supplied(0);
    wait_ms(b, 0.6);
    return b;
}

/* Table 4: 0.5 ms, at most 1 ms after the supply; table 19: bits 15 and 4 at the start. */
static void starts(void) {
    for (int slow = 0; slow < 2; slow++) {
        bench *b = supplied(slow);
        unsigned status;
        wait_ms(b, slow ? 0.9 : 0.4);
        CHECK(!tell(b, 0xf32d));
        wait_ms(b, 0.2);
        CHECK(tell(b, 0xf32d) && hear(b, &status, 1) && status == 0x8010);
        CHECK_NEAR(bench_load(b, PIN_VDD), 0.2e-6, 1e-9);
        wait_ms(b, 2);
        CHECK(tell(b, 0x3041));
        CHECK(!tell(b, 0xf32d)); /* 1 ms between commands */
        wait_ms(b, 1.1);
        CHECK(tell(b, 0xf32d) && hear(b, &status, 1) && status == 0);
        bench_free(b);
    }
}

/* Table 4: 12.5/15, 4.5/6 and 2.5/4 ms. */
static void measures_once(void) {
    static const unsigned COMMAND[] = {0x2400, 0x240b, 0x2416};
    static const double MS[2][3] = {{12.5, 4.5, 2.5}, {15, 6, 4}};
    for (int slow = 0; slow < 2; slow++)
        for (int i = 0; i < 3; i++) {
            bench *b = supplied(slow);
            unsigned v[2];
            wait_ms(b, 1.1);
            CHECK(tell(b, COMMAND[i]));
            CHECK_NEAR(bench_load(b, PIN_VDD), 600e-6, 1e-9);
            CHECK_NEAR(answers_after(b, v, 2, 20), MS[slow][i], 0.4);
            CHECK_NEAR(-45 + 175.0 * v[0] / 65535, 25, 0.002);
            CHECK_NEAR(100.0 * v[1] / 65535, 50, 0.001);
            CHECK(!hear(b, v, 2)); /* once */
            CHECK(bench_faults(b) == 0);
            bench_free(b);
        }
}

static void measures_in_periods(void) {
    static const unsigned COMMAND[] = {0x2032, 0x2126, 0x222b, 0x2334, 0x2721, 0x2b32};
    static const double MS[] = {2000, 1000, 500, 250, 100, 250};
    for (int i = 0; i < 6; i++) {
        bench *b = ready();
        unsigned v[2];
        CHECK(tell(b, COMMAND[i]));
        for (int n = 0; n < 3; n++) {
            wait_ms(b, n ? MS[i] - 5 : 20);
            CHECK(tell(b, 0xe000) && hear(b, v, 2));
            wait_ms(b, 2);
            CHECK(tell(b, 0xe000) && !hear(b, v, 2)); /* nothing new */
            wait_ms(b, 3 - 1);
        }
        CHECK_NEAR(bench_load(b, PIN_VDD), 45e-6, 1e-9);
        CHECK(tell(b, 0x3093));
        CHECK_NEAR(bench_load(b, PIN_VDD), 0.2e-6, 1e-9);
        bench_free(b);
    }
}

static void resets(void) {
    for (int how = 0; how < 3; how++) {
        bench *b = ready();
        unsigned v[2];
        CHECK(tell(b, 0x3041));
        wait_ms(b, 1.1);
        CHECK(tell(b, 0x306d));
        CHECK_NEAR(bench_load(b, PIN_VDD), 3.3e-3, 1e-5);
        wait_ms(b, 1.1);
        CHECK(tell(b, 0xf32d) && hear(b, v, 1) && v[0] == 0x2000);
        wait_ms(b, 1.1);
        if (how == 0) {
            CHECK(tell(b, 0x30a2));
        } else if (how == 1) {
            CHECK(bench_i2c_general(b, PORT_I2C, 0x06));
        } else {
            bench_wire(b, PIN_NRESET, NH_LOW);
            wait_ms(b, 5);
            CHECK(!tell(b, 0xf32d));
            bench_wire(b, PIN_NRESET, NH_HIGH);
        }
        CHECK(!tell(b, 0xf32d));
        wait_ms(b, 1.1);
        CHECK(tell(b, 0xf32d) && hear(b, v, 1) && v[0] == 0x8010);
        bench_free(b);
    }
}

static void refuses_what_is_wrong(void) {
    bench *b = ready();
    unsigned v;
    CHECK(!tell(b, 0x1234));
    CHECK(tell(b, 0xf32d) && hear(b, &v, 1) && v == 0x8012);
    wait_ms(b, 1.1);
    CHECK(bench_faults(b) == 0 && tell(b, 0x2c06) && bench_faults(b) == 1);
    bench_free(b);
    b = bench_new(&sht30, 9);
    bench_wire(b, PIN_ADDR, NH_HIGH);
    bench_power(b, true);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

int main(void) {
    knows_the_checksums();
    starts();
    measures_once();
    measures_in_periods();
    resets();
    refuses_what_is_wrong();
    return 0;
}
#endif

#ifdef SHTC3
extern const nh_model shtc3;
static bench *supplied(double slowness) {
    bench *b = bench_new(&shtc3, 5);
    bench_volts(b, PIN_VDD, 3.3);
    set_air(b, 23.7, 63);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, slowness);
    bench_power(b, true);
    return b;
}

/* Table 5: 0.18 ms, at most 0.24; table 13: 10.8 or 12.1 ms, and 0.7 or 0.8. */
static void takes_the_times_of_the_sheet(void) {
    static const unsigned COMMAND[] = {0x7866, 0x58e0, 0x609c, 0x401a};
    static const double MS[2][2] = {{10.8, 0.7}, {12.1, 0.8}};
    for (int slow = 0; slow < 2; slow++) {
        bench *b = supplied(slow);
        unsigned v[2];
        wait_ms(b, slow ? 0.2 : 0.14);
        CHECK(!tell(b, 0xefc8));
        wait_ms(b, 0.05);
        CHECK(tell(b, 0xefc8) && hear(b, v, 1) && (v[0] & 0x083f) == 0x0807);
        CHECK_NEAR(bench_load(b, PIN_VDD), 45e-6, 1e-9);
        for (int i = 0; i < 4; i++) {
            CHECK(tell(b, COMMAND[i]));
            CHECK_NEAR(bench_load(b, PIN_VDD), i < 2 ? 430e-6 : 270e-6, 1e-9);
            CHECK(!tell(b, 0xefc8)); /* busy */
            CHECK_NEAR(answers_after(b, v, 2, 20), MS[slow][i / 2], 0.3);
            /* Its example: 0xa133 is 63 %, 0x648b is 23.7 C, both rounded. */
            CHECK_NEAR(v[i % 2], 0x648b, 19);
            CHECK_NEAR(v[1 - i % 2], 0xa133, 328);
            CHECK(!hear(b, v, 2));
        }
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* "When the sensor is in sleep mode, it requires the wakeup command". */
static void sleeps(void) {
    bench *b = supplied(0);
    unsigned v[2];
    wait_ms(b, 0.3);
    CHECK(tell(b, 0xb098));
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.3e-6, 1e-9);
    CHECK(!tell(b, 0x7866) && !tell(b, 0x805d) && tell(b, 0x3517));
    CHECK(!tell(b, 0x7866));
    wait_ms(b, 0.25);
    CHECK(tell(b, 0x7866));
    wait_ms(b, 13);
    CHECK(hear(b, v, 2) && tell(b, 0x805d) && !tell(b, 0xefc8));
    wait_ms(b, 0.25);
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06) && !tell(b, 0xefc8));
    wait_ms(b, 0.25);
    CHECK(bench_faults(b) == 0 && !tell(b, 0x1234) && tell(b, 0x7ca2) && bench_faults(b) == 1);
    bench_free(b);
}

int main(void) {
    knows_the_checksums();
    takes_the_times_of_the_sheet();
    sleeps();
    return 0;
}
#endif

#ifdef SGP40
extern const nh_model sgp40;
static const unsigned AIR[] = {0x8000, 0x6666};
static bench *supplied(double slowness, double ppm) {
    bench *b = bench_new(&sgp40, 7);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_VOC, ppm);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, slowness);
    bench_power(b, true);
    wait_ms(b, 0.7);
    return b;
}
static unsigned settled(bench *b) {
    unsigned v = 0;
    for (int i = 0; i < 60; i++) {
        CHECK(tell_words(b, 0x260f, AIR, 2));
        wait_ms(b, 31);
        CHECK(hear(b, &v, 1));
        wait_ms(b, 969);
    }
    return v;
}

/* Table 8: 25/30, 300/320, 0.1/1 ms; table 4: 34 uA, 2.6 mA at 3.3 V, 3.5 mA at 1.8 V. */
static void takes_the_times_and_currents_of_the_sheet(void) {
    for (int slow = 0; slow < 2; slow++) {
        bench *b = supplied(slow, 1);
        unsigned v[3];
        CHECK_NEAR(bench_load(b, PIN_VDD) + bench_load(b, PIN_VDDH), 34e-6, 1e-9);
        CHECK(tell(b, 0x280e));
        CHECK_NEAR(answers_after(b, v, 1, 400), slow ? 320 : 300, 0.4);
        CHECK(v[0] >> 8 == 0xd4);
        CHECK(tell(b, 0x3682));
        CHECK_NEAR(answers_after(b, v, 3, 2), slow ? 1 : 0.1, 0.4);
        CHECK(tell_words(b, 0x260f, AIR, 2));
        CHECK_NEAR(bench_load(b, PIN_VDDH), 2.6e-3 * 1.2, 1e-6);
        CHECK_NEAR(answers_after(b, v, 1, 40), slow ? 30 : 25, 0.4);
        CHECK_NEAR(bench_load(b, PIN_VDDH), 2.6e-3, 1e-6);
        CHECK(tell(b, 0x3615));
        CHECK(bench_load(b, PIN_VDDH) == 0);
        wait_ms(b, 1.1);
        bench_volts(b, PIN_VDD, 1.8);
        CHECK(tell_words(b, 0x260f, AIR, 2));
        wait_ms(b, 31);
        CHECK_NEAR(bench_load(b, PIN_VDDH), 3.5e-3, 1e-6);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* Table 1: 870 ticks fewer from 5 to 10 ppm, and 63 % of a change within 10 s. */
static void feels_the_air(void) {
    bench *b = supplied(0, 5);
    unsigned five = settled(b), v;
    bench_stimulus(b, STIM_VOC, 10);
    wait_ms(b, 10000);
    CHECK(tell_words(b, 0x260f, AIR, 2));
    wait_ms(b, 31);
    CHECK(hear(b, &v, 1) && five - v > 0.63 * 870);
    CHECK_NEAR(five - settled(b), 870, 2);
    bench_free(b);
}

static void refuses_what_is_wrong(void) {
    bench *b = supplied(0, 1);
    static const uint8_t bad[] = {0x26, 0x0f, 0x80, 0x00, 0xa3, 0x66, 0x66, 0x93};
    unsigned v;
    CHECK(bench_i2c_write(b, PORT_I2C, bad, 8, true) < 8);
    CHECK(tell(b, 0x260f)); /* taken, and nothing comes of it */
    wait_ms(b, 31);
    CHECK(!hear(b, &v, 1) && !tell(b, 0x1234));
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06) && !tell(b, 0x3615));
    bench_free(b);
}

int main(void) {
    knows_the_checksums();
    takes_the_times_and_currents_of_the_sheet();
    feels_the_air();
    refuses_what_is_wrong();
    return 0;
}
#endif

#ifdef SCD40
extern const nh_model scd40;
static bench *supplied(void) {
    bench *b = bench_new(&scd40, 21);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_CO2, 500);
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    bench_stimulus(b, STIM_HUMIDITY, 0.37);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_power(b, true);
    return b;
}
static unsigned ask(bench *b, unsigned command) {
    unsigned v = 0;
    CHECK(tell(b, command));
    CHECK(!hear(b, &v, 1)); /* 1 ms */
    wait_ms(b, 1);
    CHECK(hear(b, &v, 1));
    return v;
}

/* Section 3.6.2 works out 500 ppm, 25 C and 37 %. */
static void sends_the_words_of_the_example(void) {
    bench *b = supplied();
    unsigned v[3];
    wait_ms(b, 29);
    CHECK(!tell(b, 0x202f));
    wait_ms(b, 1.1);
    CHECK(ask(b, 0x202f) >> 12 == 0 && tell(b, 0x3682));
    wait_ms(b, 1);
    CHECK(hear(b, v, 3) && tell(b, 0x21b1));
    wait_ms(b, 4990);
    CHECK((ask(b, 0xe4b8) & 0x7ff) == 0);
    CHECK(tell(b, 0xec05));
    wait_ms(b, 1);
    CHECK(!hear(b, v, 3));
    wait_ms(b, 10);
    CHECK((ask(b, 0xe4b8) & 0x7ff) != 0 && tell(b, 0xec05));
    wait_ms(b, 1);
    CHECK(hear(b, v, 3));
    CHECK(v[0] == 0x01f4);
    CHECK_NEAR(v[1], 0x6667, 1);
    CHECK_NEAR(v[2], 0x5eb9, 1);
    CHECK((ask(b, 0xe4b8) & 0x7ff) == 0);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Table 4: 15 mA on average with a value in 5 s, 3.2 mA with one in 30 s, 175 mA at most. */
static void draws_what_the_sheet_says(void) {
    static const unsigned COMMAND[] = {0x21b1, 0x21ac};
    static const double PERIOD[] = {5000, 30000}, AMPS[] = {15e-3, 3.2e-3};
    for (int i = 0; i < 2; i++) {
        bench *b = supplied();
        wait_ms(b, 31);
        CHECK(tell(b, COMMAND[i]));
        double charge = 0, most = 0;
        for (double ms = 0; ms < PERIOD[i]; ms++) {
            double amps = bench_load(b, PIN_VDD) + bench_load(b, PIN_VDDH);
            charge += amps / PERIOD[i];
            most = amps > most ? amps : most;
            wait_ms(b, 1);
        }
        CHECK_NEAR(charge, AMPS[i], AMPS[i] * 0.01);
        CHECK_NEAR(most, 175e-3, 1e-6);
        bench_free(b);
    }
}

/* 63 % of a change after 60 s. */
static void follows_the_air(void) {
    bench *b = supplied();
    unsigned v[3];
    wait_ms(b, 31);
    CHECK(tell(b, 0x21b1));
    bench_stimulus(b, STIM_CO2, 1500);
    wait_ms(b, 60001);
    CHECK(tell(b, 0xec05));
    wait_ms(b, 1);
    CHECK(hear(b, v, 3));
    CHECK_NEAR(v[0], 500 + 1000 * 0.632, 3);
    bench_free(b);
}

static void keeps_its_settings(void) {
    bench *b = supplied();
    unsigned five = 0x07e6, meters = 1950, hecto = 0x03db;
    wait_ms(b, 31);
    CHECK(ask(b, 0x2318) == 0x05da); /* 4 C */
    CHECK(ask(b, 0x2313) == 1 && ask(b, 0x233f) == 400 && ask(b, 0x2322) == 0 && ask(b, 0xe000) == 1013);
    CHECK(tell_words(b, 0x241d, &five, 1) && !tell(b, 0x2318));
    wait_ms(b, 1);
    CHECK(ask(b, 0x2318) == five && tell(b, 0x3615));
    wait_ms(b, 790);
    CHECK(!tell(b, 0x2318));
    wait_ms(b, 10);
    CHECK(tell_words(b, 0x2427, &meters, 1));
    wait_ms(b, 1);
    CHECK(ask(b, 0x2322) == meters && tell(b, 0x3646));
    wait_ms(b, 30);
    CHECK(ask(b, 0x2318) == five && ask(b, 0x2322) == 0);
    /* While it measures it takes the pressure, and no other setting. */
    CHECK(tell(b, 0x21b1) && tell_words(b, 0xe000, &hecto, 1));
    wait_ms(b, 1);
    CHECK(ask(b, 0xe000) == hecto && !tell(b, 0x2318) && !tell(b, 0x21b1) && tell(b, 0x3f86));
    wait_ms(b, 499);
    CHECK(!tell(b, 0x2318));
    wait_ms(b, 1);
    CHECK(ask(b, 0x2318) == five && tell(b, 0x3632));
    wait_ms(b, 1200);
    CHECK(ask(b, 0x2318) == 0x05da);
    CHECK(!tell(b, 0x219d)); /* single shots are for the SCD41 */
    CHECK(tell(b, 0x3639));
    wait_ms(b, 10000);
    CHECK(hear(b, &five, 1) && five == 0 && bench_faults(b) == 0);
    unsigned ppm = 480;
    CHECK(tell_words(b, 0x362f, &ppm, 1) && bench_faults(b) == 1);
    bench_free(b);
}

int main(void) {
    knows_the_checksums();
    sends_the_words_of_the_example();
    draws_what_the_sheet_says();
    follows_the_air();
    keeps_its_settings();
    return 0;
}
#endif
