/* SHT40 against the SHT4x datasheet, version 7.3: commands and times of tables 5
 * and 8, checksum of table 7, conversion of section 4.6. */
#include "bench.h"

#include <math.h>
#include <string.h>

extern const nh_model sht40;

enum { FD = 0xfd, F6 = 0xf6, E0 = 0xe0, SERIAL = 0x89, RESET = 0x94 };

static bench *supplied(double celsius, double percent) {
    bench *b = bench_new(&sht40, 4);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_HUMIDITY, percent / 100);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_NOISE, 0);
    bench_stimulus(b, STIM_SLOWNESS, 0);
    bench_power(b, true);
    return b;
}
static bench *ready(double celsius, double percent) {
    bench *b = supplied(celsius, percent);
    bench_run(b, NH_MS);
    return b;
}

static void wait_us(bench *b, double us) {
    bench_run(b, bench_now(b) + (nh_time)(us * NH_US));
}
static bool command(bench *b, int code) {
    uint8_t byte = (uint8_t)code;
    return bench_i2c_write(b, PORT_I2C, &byte, 1, true) == 1;
}

/* CRC-8 as in table 7, bit by bit over the whole word. */
static uint8_t crc(const uint8_t *word) {
    unsigned message = (unsigned)(word[0] << 8 | word[1]) ^ 0xff00;
    for (int i = 0; i < 16; i++)
        message = message & 0x8000 ? (message << 1 ^ 0x3100) & 0xffff : message << 1 & 0xffff;
    return (uint8_t)(message >> 8);
}

typedef struct sample {
    unsigned t, rh;
    double celsius, percent;
} sample;

static sample fetch(bench *b) {
    uint8_t a[6];
    CHECK(bench_i2c_read(b, PORT_I2C, a, 6) == 6);
    CHECK(crc(a) == a[2] && crc(a + 3) == a[5]);
    sample s = {(unsigned)(a[0] << 8 | a[1]), (unsigned)(a[3] << 8 | a[4]), 0, 0};
    s.celsius = -45 + 175.0 * s.t / 65535;
    s.percent = -6 + 125.0 * s.rh / 65535;
    return s;
}
static sample measure(bench *b, int code) {
    CHECK(command(b, code));
    wait_us(b, 10000);
    return fetch(b);
}
static bool answers(bench *b) {
    uint8_t byte;
    return bench_i2c_read(b, PORT_I2C, &byte, 1) == 1;
}

static void sends_the_bytes_of_the_facts(void) {
    static const struct {
        double celsius, percent;
        uint8_t bytes[6];
    } vectors[] = {{25, 50, {0x66, 0x66, 0x93, 0x72, 0xb0, 0xdc}},
                   {0, 0, {0x41, 0xd4, 0x3c, 0x0c, 0x4a, 0xd3}},
                   {-10, 100, {0x33, 0x33, 0x88, 0xd9, 0x16, 0x63}},
                   {60, 80, {0x99, 0x99, 0xbe, 0xb0, 0x20, 0x96}}};
    for (int i = 0; i < 4; i++) {
        bench *b = ready(vectors[i].celsius, vectors[i].percent);
        uint8_t got[6];
        CHECK(command(b, FD));
        wait_us(b, 10000);
        CHECK(bench_i2c_read(b, PORT_I2C, got, 6) == 6);
        CHECK(memcmp(got, vectors[i].bytes, 6) == 0);
        CHECK(bench_log(b)[0] == 0);
        bench_free(b);
    }
    /* Sensirion's example: the checksum of BE EF is 92. */
    static const uint8_t beef[] = {0xbe, 0xef};
    CHECK(crc(beef) == 0x92);
    bench *b = ready(-45 + 175.0 * 0xbeef / 65535, 50);
    uint8_t got[3];
    CHECK(command(b, FD));
    wait_us(b, 10000);
    CHECK(bench_i2c_read(b, PORT_I2C, got, 3) == 3);
    CHECK(got[0] == 0xbe && got[1] == 0xef && got[2] == 0x92);
    bench_free(b);
}

/* A read header gets no answer until the time of table 5 is over. */
static void takes_its_time(int code, double typical_us, double longest_us) {
    for (int slow = 0; slow < 2; slow++) {
        bench *b = ready(25, 50);
        double us = slow ? longest_us : typical_us;
        bench_stimulus(b, STIM_SLOWNESS, slow);
        CHECK(command(b, code));
        wait_us(b, us - 1);
        CHECK(!answers(b) && !answers(b)); /* asking does not disturb it */
        wait_us(b, 2);
        fetch(b);
        CHECK(bench_log(b)[0] == 0);
        bench_free(b);
    }
}

static void starts_after_its_power_up_time(void) {
    for (int slow = 0; slow < 2; slow++) {
        bench *b = supplied(25, 50);
        bench_power(b, false);
        bench_stimulus(b, STIM_SLOWNESS, slow);
        bench_power(b, true);
        nh_time start = bench_now(b);
        bench_run(b, start + (slow ? 999 : 299) * NH_US);
        CHECK(!command(b, FD));
        CHECK(strstr(bench_log(b), slow ? "ready after 1000 us" : "ready after 300 us") != NULL);
        bench_run(b, start + (slow ? 1001 : 301) * NH_US);
        CHECK(command(b, FD));
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

static void gives_a_result_only_once(void) {
    bench *b = ready(25, 50);
    CHECK(!answers(b)); /* nothing measured yet */
    CHECK(strstr(bench_log(b), "read without a result") != NULL);
    measure(b, FD);
    CHECK(!answers(b));
    /* Two bytes are enough to use it up. */
    uint8_t a[8];
    CHECK(command(b, FD));
    wait_us(b, 10000);
    CHECK(bench_i2c_read(b, PORT_I2C, a, 2) == 2);
    CHECK(!answers(b));
    /* Nothing drives the bus after the sixth byte. */
    CHECK(command(b, FD));
    wait_us(b, 10000);
    CHECK(bench_i2c_read(b, PORT_I2C, a, 8) == 8);
    CHECK(a[5] != 0xff && a[6] == 0xff && a[7] == 0xff);
    CHECK(bench_faults(b) == 0);
    /* A new command replaces a result nobody has fetched. */
    CHECK(command(b, FD));
    wait_us(b, 10000);
    CHECK(command(b, E0));
    CHECK(!answers(b));
    bench_free(b);
}

static void knows_eleven_commands(void) {
    static const char known[] = "\xfd\xf6\xe0\x89\x94\x39\x32\x2f\x24\x1e\x15";
    int accepted = 0;
    for (int code = 0; code < 256; code++) {
        bench *b = ready(25, 50);
        bool is_known = code && strchr(known, (char)code) != NULL;
        CHECK(command(b, code) == is_known);
        CHECK(bench_faults(b) == !is_known);
        accepted += is_known;
        bench_free(b);
    }
    CHECK(accepted == 11);
}

static void takes_one_byte(void) {
    static const uint8_t two[] = {FD, 0x00, 0x01};
    bench *b = ready(25, 50);
    CHECK(bench_i2c_write(b, PORT_I2C, two, 3, true) == 1);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "one byte long") != NULL);
    wait_us(b, 10000);
    fetch(b); /* the first one counted */
    bench_free(b);
}

static void refuses_commands_while_it_is_busy(void) {
    bench *b = ready(25, 50);
    CHECK(command(b, FD));
    wait_us(b, 3000);
    CHECK(!command(b, E0));
    CHECK(strstr(bench_log(b), "command 0xe0 while it is busy") != NULL && bench_faults(b) == 0);
    wait_us(b, 3899); /* the first command goes on */
    CHECK(!answers(b));
    wait_us(b, 2);
    fetch(b);
    bench_free(b);
}

static void a_soft_reset_stops_everything(void) {
    bench *b = ready(25, 50);
    CHECK(command(b, FD));
    wait_us(b, 3000);
    CHECK(command(b, RESET));
    CHECK(!command(b, FD)); /* up to 1 ms */
    wait_us(b, 999);
    CHECK(!command(b, FD));
    wait_us(b, 2);
    CHECK(!answers(b)); /* no result */
    CHECK(measure(b, FD).t == 26214);
    /* The heater, too. */
    CHECK(command(b, 0x39));
    wait_us(b, 100);
    CHECK_NEAR(bench_load(b, PIN_VDD), 60e-3, 1e-6);
    CHECK(command(b, RESET));
    CHECK(bench_load(b, PIN_VDD) < 1e-4);
    wait_us(b, 1100);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.08e-6, 1e-12);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void has_a_serial_number(void) {
    bench *b = ready(25, 50);
    CHECK(command(b, SERIAL));
    wait_us(b, 10000);
    sample first = fetch(b);
    CHECK(command(b, SERIAL));
    wait_us(b, 10000);
    sample second = fetch(b);
    CHECK(first.t == second.t && first.rh == second.rh && first.t + first.rh > 0);
    bench_free(b);
}

/* Table 4, typical values. */
static void draws_current(void) {
    bench *b = supplied(25, 50);
    CHECK_NEAR(bench_load(b, PIN_VDD), 50e-6, 1e-9);
    wait_us(b, 400);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.08e-6, 1e-12);
    double charge = 0;
    static const int codes[] = {FD, F6, E0};
    for (int i = 0; i < 3; i++) {
        CHECK(command(b, codes[i]));
        CHECK_NEAR(bench_load(b, PIN_VDD), 320e-6, 1e-9);
        wait_us(b, 10000);
        CHECK_NEAR(bench_load(b, PIN_VDD), 0.08e-6, 1e-12);
    }
    /* One measurement a second takes 2.2 uA on average, says the datasheet. */
    CHECK(command(b, FD));
    for (int i = 0; i < 10000; i++) {
        charge += bench_load(b, PIN_VDD) * 100e-6;
        wait_us(b, 100);
    }
    CHECK_NEAR(charge, 2.2e-6, 0.15e-6);
    bench_free(b);
}

/* Power, current and length of the six pulses, and what they do to the chip. */
static void heats(void) {
    static const struct {
        int code;
        double seconds, watts, amps;
    } pulses[] = {{0x39, 1, 0.200, 60e-3},   {0x32, 0.1, 0.200, 60e-3}, {0x2f, 1, 0.110, 33e-3},
                  {0x24, 0.1, 0.110, 33e-3}, {0x1e, 1, 0.020, 6e-3},    {0x15, 0.1, 0.020, 6e-3}};
    for (int i = 0; i < 6; i++) {
        double us = pulses[i].seconds * 1e6;
        bench *b = ready(25, 50);
        CHECK(command(b, pulses[i].code));
        CHECK_NEAR(bench_load(b, PIN_VDD), pulses[i].amps, 1e-6);
        wait_us(b, us - 1);
        CHECK_NEAR(bench_load(b, PIN_VDD), pulses[i].amps, 1e-6);
        wait_us(b, 2);
        CHECK_NEAR(bench_load(b, PIN_VDD), pulses[i].amps + 320e-6, 1e-6); /* measures with the heater on */
        wait_us(b, 6897);
        CHECK(!answers(b));
        wait_us(b, 3);
        CHECK_NEAR(bench_load(b, PIN_VDD), 0.08e-6, 1e-12);
        sample hot = fetch(b);
        /* 357 K/W, reached with a time constant of 2 s; the same vapour. */
        double rise = pulses[i].watts * 357 * (1 - exp(-(pulses[i].seconds + 0.0069) / 2));
        double t1 = 25, t2 = 25 + rise;
        double percent = 50 * exp(17.62 * 243.21 * (t1 - t2) / ((243.21 + t1) * (243.21 + t2)));
        CHECK_NEAR(hot.celsius, t2, 0.002);
        CHECK_NEAR(hot.percent, percent, 0.002);
        /* And back to where it was. */
        double later = bench_now(b) * 1e-12;
        wait_us(b, 2e6 - 6900);
        sample warm = measure(b, FD);
        CHECK_NEAR(warm.celsius, 25 + rise * exp(-(bench_now(b) * 1e-12 - 0.0031 - later) / 2), 0.05);
        wait_us(b, 60e6);
        CHECK(measure(b, FD).t == 26214);
        CHECK(bench_log(b)[0] == 0);
        bench_free(b);
    }
}

/* The heater is a resistor: at 1.65 V a quarter of the power. */
static void heats_less_at_a_lower_supply(void) {
    bench *b = ready(25, 50);
    bench_volts(b, PIN_VDD, 1.65);
    CHECK(command(b, 0x39));
    CHECK_NEAR(bench_load(b, PIN_VDD), 30e-3, 1e-6);
    wait_us(b, 1.007e6);
    CHECK_NEAR(fetch(b).celsius, 25 + 0.05 * 357 * (1 - exp(-1.0069 / 2)), 0.01);
    bench_free(b);
}

/* It starts somewhere between 0.6 and 1.08 V, and is specified from there on. */
static void notes_a_supply_below_the_specified_one(void) {
    for (int low = 0; low < 2; low++) {
        bench *b = ready(25, 50);
        bench_volts(b, PIN_VDD, low ? 1.07 : 1.08);
        for (int i = 0; i < 2; i++)
            CHECK_NEAR(measure(b, FD).celsius, 25, 0.002);
        CHECK((strstr(bench_log(b), "supply of 1.07 V, specified from 1.08 V on") != NULL) == low);
        CHECK((bench_log(b)[0] != 0) == low);
        CHECK(strlen(bench_log(b)) < 100 && bench_faults(b) == 0); /* once */
        bench_free(b);
    }
}

static void the_heater_has_limits(void) {
    bench *b = ready(64.9, 50);
    CHECK(command(b, 0x39));
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    b = ready(65, 50);
    CHECK(command(b, 0x15));
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "heater switched on at 65.0 C") != NULL);
    bench_free(b);
    /* Pulse after pulse the chip goes from 64 C to 64 + 71 C. */
    b = ready(64, 50);
    int pulses = 0;
    while (bench_faults(b) == 0 && pulses < 20) {
        CHECK(command(b, 0x39));
        wait_us(b, 1.007e6);
        pulses++;
    }
    CHECK(pulses == 4); /* 64 + 71.4 * (1 - e^(-n / 2)) first exceeds 125 with n = 4 */
    CHECK(strstr(bench_log(b), "the heater has brought the chip to 126 C") != NULL);
    bench_free(b);
}

static void notes_a_heater_that_is_on_too_much(void) {
    bench *b = ready(20, 50);
    for (int i = 0; i < 20; i++) { /* a tenth of the time */
        CHECK(command(b, 0x1e));
        wait_us(b, 11e6);
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
    b = ready(20, 50);
    for (int i = 0; i < 5; i++) { /* a few in a row to get it hot are meant to be */
        CHECK(command(b, 0x1e));
        wait_us(b, 1.007e6);
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
    b = ready(20, 50);
    for (int i = 0; i < 20; i++) {
        CHECK(command(b, 0x1e));
        wait_us(b, 5e6);
    }
    CHECK(strstr(bench_log(b), "made for a tenth of the time") != NULL && bench_faults(b) == 0);
    bench_free(b);
}

/* Tables 1 and 2: three standard deviations are the repeatability. */
static void scatters(int code, double celsius, double percent) {
    enum { N = 4000 };
    double t = 0, tt = 0, h = 0, hh = 0;
    bench *b = ready(25, 50);
    bench_stimulus(b, STIM_NOISE, 1);
    for (int i = 0; i < N; i++) {
        sample s = measure(b, code);
        CHECK_NEAR(s.celsius, 25, celsius + 0.0014);
        CHECK_NEAR(s.percent, 50, percent + 0.001);
        t += s.celsius - 25, tt += (s.celsius - 25) * (s.celsius - 25);
        h += s.percent - 50, hh += (s.percent - 50) * (s.percent - 50);
    }
    CHECK_NEAR(t / N, 0, celsius / 3 * 0.06);
    CHECK_NEAR(h / N, 0, percent / 3 * 0.06);
    CHECK_NEAR(sqrt(tt / N), celsius / 3, celsius / 3 * 0.05);
    CHECK_NEAR(sqrt(hh / N), percent / 3, percent / 3 * 0.05);
    bench_free(b);
}

static void is_as_far_off_as_it_is_told(void) {
    bench *b = ready(25, 50);
    bench_stimulus(b, STIM_DEVIATION, 1);
    sample s = measure(b, FD);
    CHECK_NEAR(s.celsius, 25.2, 0.0014);
    CHECK_NEAR(s.percent, 51.8, 0.001);
    bench_stimulus(b, STIM_DEVIATION, -1);
    s = measure(b, FD);
    CHECK_NEAR(s.celsius, 24.8, 0.0014);
    CHECK_NEAR(s.percent, 48.2, 0.001);
    /* Below 0 and above 100 % on the wire, as the datasheet warns. */
    bench_stimulus(b, STIM_HUMIDITY, 0);
    CHECK_NEAR(measure(b, FD).percent, -1.8, 0.001);
    bench_stimulus(b, STIM_HUMIDITY, 1);
    bench_stimulus(b, STIM_DEVIATION, 1);
    CHECK_NEAR(measure(b, FD).percent, 101.8, 0.001);
    bench_free(b);
}

/* The value at the end of the measurement, within 16 bits of 175 C. */
static void follows_the_knob_at_once(void) {
    bench *b = ready(25, 50);
    for (double celsius = -40; celsius <= 125; celsius += 0.37) {
        bench_stimulus(b, STIM_TEMPERATURE, 25);
        CHECK(command(b, FD));
        wait_us(b, 3000);
        bench_stimulus(b, STIM_TEMPERATURE, celsius);
        wait_us(b, 7000);
        CHECK_NEAR(fetch(b).celsius, celsius, 175.0 / 65535 / 2 + 1e-9);
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void forgets_when_it_loses_its_supply(void) {
    bench *b = ready(25, 50);
    CHECK(command(b, FD));
    wait_us(b, 10000);
    bench_power(b, false);
    CHECK(bench_load(b, PIN_VDD) == 0);
    bench_power(b, true);
    wait_us(b, 400);
    CHECK(!answers(b));
    bench_free(b);
}

/* Section 4.8: 6 to address 0 aborts everything, as a soft reset does. */
static void a_call_to_all_resets_it(void) {
    bench *b = ready(25, 50);
    CHECK(command(b, 0x39));
    wait_us(b, 500000);
    CHECK(!bench_i2c_general(b, PORT_I2C, 0x04));
    CHECK(bench_load(b, PIN_VDD) > 0.05);
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06));
    CHECK(bench_load(b, PIN_VDD) < 0.001);
    wait_us(b, 999);
    CHECK(!command(b, FD) && !bench_i2c_general(b, PORT_I2C, 0x06));
    wait_us(b, 2);
    CHECK(!answers(b));
    measure(b, FD);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Table 4: 20 V/ms at most between 1.08 V and 3.6 V. */
static void notes_a_supply_that_comes_too_fast(void) {
    for (int fast = 0; fast < 2; fast++) {
        bench *b = bench_new(&sht40, 4);
        bench_volts(b, PIN_VDD, 1.0);
        bench_power(b, true);
        nh_time start = bench_now(b);
        for (int us = 1; us <= 100; us++) {
            double volts = 1.0 + (fast ? 21e-3 : 19e-3) * us;
            bench_volts(b, PIN_VDD, volts);
            bench_run(b, start + us * NH_US);
        }
        CHECK((strstr(bench_log(b), "the supply comes at 21 V/ms") != NULL) == fast);
        bench_run(b, start + 299 * NH_US);
        CHECK(!command(b, FD));
        bench_run(b, start + 1001 * NH_US);
        CHECK(command(b, FD) && bench_faults(b) == 0);
        bench_free(b);
    }
}

int main(void) {
    sends_the_bytes_of_the_facts();
    takes_its_time(FD, 6900, 8300);
    takes_its_time(F6, 3700, 4500);
    takes_its_time(E0, 1300, 1600);
    takes_its_time(0x39, 1006900, 1108300);
    takes_its_time(0x15, 106900, 118300);
    starts_after_its_power_up_time();
    gives_a_result_only_once();
    knows_eleven_commands();
    takes_one_byte();
    refuses_commands_while_it_is_busy();
    a_soft_reset_stops_everything();
    has_a_serial_number();
    draws_current();
    heats();
    heats_less_at_a_lower_supply();
    notes_a_supply_below_the_specified_one();
    the_heater_has_limits();
    notes_a_heater_that_is_on_too_much();
    scatters(FD, 0.04, 0.08);
    scatters(F6, 0.07, 0.15);
    scatters(E0, 0.10, 0.25);
    is_as_far_off_as_it_is_told();
    follows_the_knob_at_once();
    forgets_when_it_loses_its_supply();
    a_call_to_all_resets_it();
    notes_a_supply_that_comes_too_fast();
    return 0;
}
