/* MAX98357A against its datasheet 19-6779, revision 11, pages 5 to 7 and 16 to 28. The test is the circuit around it.
 */
#include "bench.h"
#include "tone.h"

#include <stdio.h>
#include <string.h>

extern const nh_model max98357a;

enum { PERIODS = 8, STEPS = 384 }; /* of 1 kHz at 48 kHz */

typedef struct {
    double watts, distortion, peak, supply_amps;
} heard;

/* `gain_slot` is a share of the supply. */
static bench *supplied(double volts, double sd_mode, double gain_slot) {
    bench *b = bench_new(&max98357a, 17);
    bench_volts(b, PIN_VDD1, volts);
    bench_volts(b, PIN_SD_MODE, sd_mode);
    bench_volts(b, PIN_GAIN_SLOT, gain_slot * volts);
    bench_power(b, true);
    return b;
}
static double amps(bench *b, double ohms) {
    if (bench_tuned(b, ELEM_ONP_CLOSED) != 1)
        return 0;
    return (bench_tuned(b, ELEM_HALFP_VOLTS) - bench_tuned(b, ELEM_HALFN_VOLTS)) / (ohms + 0.47);
}
static double frame(bench *b, double left, double right, double rate, double ohms) {
    double i = amps(b, ohms);
    uint32_t out[2];
    bench_amps(b, ELEMENT_ONP, i);
    bench_amps(b, ELEMENT_ONN, -i);
    CHECK(!bench_sound(b, PORT_SOUND, (uint32_t)(int32_t)(left * 2147483647), (uint32_t)(int32_t)(right * 2147483647),
                       32, rate, out));
    bench_run(b, bench_now(b) + (nh_time)(1e12 / rate));
    return amps(b, ohms) * ohms;
}
static heard play(bench *b, double ohms, double left, double right) {
    tone t = {0};
    double supply = 0;
    for (int i = -600; i < STEPS; i++) {
        double turns = (double)i * PERIODS / STEPS, s = sin(TURN * turns);
        double out = frame(b, left * s, right * s, 48000, ohms);
        if (i < 0)
            continue;
        tone_add(&t, turns, out);
        supply += bench_load(b, PIN_VDD1) / STEPS;
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return (heard){tone_watts(&t, ohms), tone_peak(&t) > 0 ? tone_distortion(&t) : 0, tone_peak(&t), supply};
}

/* Page 28: input + 2.1 dB + gain, here -20 dBFS into nothing, which is 3 dB more at the peak than in the mean. */
static void gains(void) {
    static const double ROWS[][2] = {{0.25, 15}, {0, 12}, {0.5, 9}, {1, 6}, {0.75, 3}};
    for (int i = 0; i < 5; i++) {
        heard h = play(supplied(5, 3.3, ROWS[i][0]), 1e6, 0.1, 0);
        CHECK_NEAR(20 * log10(h.peak / sqrt(2)), -20 + 2.1 + ROWS[i][1], 0.05);
        CHECK(h.distortion < 0.002);
    }
}

/* Table 5; the voltages are those of table 6 with 100 kohm to ground, at 3.3 V */
static void channels(void) {
    double left = play(supplied(5, 3.3, 0), 1e6, 0.1, 0).peak;
    CHECK(play(supplied(5, 3.3, 0), 1e6, 0, 0.1).peak < 1e-6);
    double small = 3.3 * 100 / 310.2, large = 3.3 * 100 / 734;
    CHECK(play(supplied(5, small, 0), 1e6, 0.1, 0).peak < 1e-6);
    CHECK_NEAR(play(supplied(5, small, 0), 1e6, 0, 0.1).peak, left, 1e-3);
    CHECK_NEAR(play(supplied(5, large, 0), 1e6, 0.1, 0).peak, left / 2, 1e-3);
    CHECK_NEAR(play(supplied(5, large, 0), 1e6, 0.1, 0.1).peak, left, 1e-3);
    CHECK(play(supplied(5, 0.05, 0), 1e6, 0.1, 0.1).peak == 0);
}

/* Page 5, at a gain of 12 dB */
static void as_loud_as_the_table(void) {
    static const struct {
        double ohms, volts, distortion, watts;
    } ROWS[] = {{4, 5, 0.10, 3.2}, {8, 5, 0.10, 1.8}, {8, 3.7, 0.10, 0.93},
                {4, 5, 0.01, 2.5}, {8, 5, 0.01, 1.4}, {8, 3.7, 0.01, 0.77}};
    for (int i = 0; i < 6; i++) {
        double low = 0.05, high = 1;
        for (int k = 0; k < 11; k++) {
            double middle = (low + high) / 2;
            heard h = play(supplied(ROWS[i].volts, 3.3, 0), ROWS[i].ohms, middle, 0);
            *(h.distortion < ROWS[i].distortion ? &low : &high) = middle;
        }
        heard h = play(supplied(ROWS[i].volts, 3.3, 0), ROWS[i].ohms, low, 0);
        double efficiency = h.watts / (ROWS[i].volts * h.supply_amps);
        printf("%g ohm %g V %g: %.3f W, table %.3f; %.1f %%\n", ROWS[i].ohms, ROWS[i].volts, ROWS[i].distortion,
               h.watts, ROWS[i].watts, 100 * efficiency);
        CHECK_NEAR(h.watts, ROWS[i].watts, 0.1 * ROWS[i].watts);
        if (i == 1)
            CHECK_NEAR(efficiency, 0.92, 0.015);
    }
}

/* Page 16: these and no others */
static void rates(void) {
    static const double GOOD[] = {8000, 16000, 32000, 44100, 48000, 88200, 96000}, BAD[] = {11025, 12000, 22050, 24000};
    for (int i = 0; i < 11; i++) {
        bench *b = supplied(5, 3.3, 0);
        double rate = i < 7 ? GOOD[i] : BAD[i - 7];
        for (int k = 0; k < 1000; k++)
            frame(b, 0.1, 0, rate, 8);
        CHECK(bench_faults(b) == (i < 7 ? 0 : 1));
        CHECK(bench_tuned(b, ELEM_ONP_CLOSED) == 1 || i >= 7);
        bench_free(b);
    }
}

static void starts_and_rests(void) {
    bench *b = supplied(5, 3.3, 0);
    bench_run(b, 5 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VDD1), 340e-6, 1e-9);
    nh_time from = bench_now(b);
    while (bench_tuned(b, ELEM_ONP_CLOSED) != 1)
        frame(b, 0, 0, 48000, 8);
    CHECK_NEAR((double)(bench_now(b) - from) / NH_MS, 7, 0.05);
    CHECK_NEAR(bench_load(b, PIN_VDD1), 2.75e-3, 1e-6);
    /* What does not change is taken away: a time constant of 1 / (2 pi 3.7 Hz) is 43 ms. */
    CHECK(frame(b, 0.1, 0, 48000, 1e6) > 0.6);
    for (int i = 0; i < 48000 * 43 / 1000; i++)
        frame(b, 0.1, 0, 48000, 1e6);
    CHECK_NEAR(frame(b, 0.1, 0, 48000, 1e6), 0.1 * 1.801 * 3.981 / 2.718, 5e-3);
    /* The clock stops, and then it is told to sleep. */
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_tuned(b, ELEM_ONP_CLOSED) == 0 && bench_tuned(b, ELEM_ONN_CLOSED) == 0);
    CHECK_NEAR(bench_load(b, PIN_VDD1), 340e-6, 1e-9);
    bench_volts(b, PIN_SD_MODE, 0);
    bench_run(b, bench_now(b) + 2 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VDD1), 0.6e-6, 1e-9);
    bench_free(b);
}

/* Page 28: off for 100 us, again and again. What it tries in between is over after a microsecond. */
static void bears_a_short(void) {
    bench *b = supplied(5, 3.3, 0);
    int on = 0, tries = 0;
    bool was = false;
    uint32_t out[2];
    for (int i = 0; i < 1000; i++) {
        double i_out = amps(b, 0.01);
        bench_amps(b, ELEMENT_ONP, i_out);
        bench_amps(b, ELEMENT_ONN, -i_out);
        uint32_t loud = i % 2 ? 0x73333333 : 0x8ccccccd;
        CHECK(!bench_sound(b, PORT_SOUND, loud, 0, 32, 48000, out));
        for (nh_time end = bench_now(b) + 20833 * NH_NS; bench_now(b) < end;) {
            i_out = amps(b, 0.01);
            bench_amps(b, ELEMENT_ONP, i_out);
            bench_amps(b, ELEMENT_ONN, -i_out);
            bench_run(b, bench_now(b) + NH_US / 2);
            bool is = bench_tuned(b, ELEM_ONP_CLOSED) == 1;
            on += i >= 500 && is;
            tries += i >= 500 && is && !was;
            was = is;
        }
    }
    /* In 10.4 ms */
    CHECK(tries >= 60 && tries <= 105);
    CHECK(on <= 3 * tries);
    CHECK(bench_faults(b) == 0 && strstr(bench_log(b), "more than 2.8 A"));
    bench_free(b);
}

int main(void) {
    gains();
    channels();
    as_loud_as_the_table();
    rates();
    starts_and_rests();
    bears_a_short();
    return 0;
}
