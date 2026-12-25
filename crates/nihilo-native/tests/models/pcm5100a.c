/* PCM5100A against its datasheet ZHCSA60C, pages 6 to 10, 15, 16, 24, 25 and 33. */
#include "bench.h"
#include "tone.h"

extern const nh_model pcm5100a;

static bench *supplied(bool awake) {
    bench *b = bench_new(&pcm5100a, 20);
    bench_volts(b, PIN_CPVDD, 3.3);
    bench_wire(b, PIN_FMT, NH_LOW);
    bench_wire(b, PIN_SCK, NH_LOW);
    bench_wire(b, PIN_XSMT, awake ? NH_HIGH : NH_LOW);
    bench_stimulus(b, STIM_ERROR, 0);
    bench_power(b, true);
    return b;
}
static void frame(bench *b, double left, double right, double rate, int bits) {
    uint32_t out[2];
    CHECK(!bench_sound(b, PORT_SOUND, (uint32_t)(int32_t)(left * 2147483647), (uint32_t)(int32_t)(right * 2147483647),
                       bits, rate, out));
    bench_run(b, bench_now(b) + (nh_time)(1e12 / rate));
}
/* 0 V until the model says something else, as in the package */
static double left(const bench *b) {
    double volts = bench_tuned(b, ELEM_LEFT_VOLTS);
    return isnan(volts) ? 0 : volts;
}

/* 2.1 V rms around the ground, and the other channel on its own */
static void as_loud_as_the_table(void) {
    bench *b = supplied(true);
    tone one = {0}, two = {0};
    for (int i = -480; i < 480; i++) {
        double turns = i / 48.0;
        frame(b, sin(TURN * turns), 0.1 * sin(TURN * 2 * turns), 48000, 32);
        if (i < 0)
            continue;
        tone_add(&one, turns, left(b));
        tone_add(&two, 2 * turns, bench_tuned(b, ELEM_RIGHT_VOLTS));
    }
    CHECK_NEAR(tone_peak(&one) / sqrt(2), 2.1, 1e-3);
    CHECK_NEAR(tone_peak(&two) / sqrt(2), 0.21, 1e-4);
    CHECK_NEAR(one.sum / one.n, 0, 1e-6);
    CHECK_NEAR(bench_tuned(b, ELEM_PUMP_VOLTS), -3.3, 1e-9);
    CHECK_NEAR(bench_load(b, PIN_DVDD), 8e-3, 1e-9);
    CHECK_NEAR(bench_load(b, PIN_AVDD) + bench_load(b, PIN_CPVDD), 22e-3, 1e-9);
    bench_stimulus(b, STIM_ERROR, -6);
    frame(b, 1, 0, 48000, 32);
    CHECK_NEAR(left(b), 0.94 * 2.1 * sqrt(2), 1e-3);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Sixteen frames until it runs, 104 of 1 dB each from silence to all, and as many back */
static void fades(void) {
    bench *b = supplied(true);
    double full = 2.1 * sqrt(2);
    for (int i = 0; i < 15; i++)
        frame(b, 1, 0, 48000, 32);
    CHECK(bench_tuned(b, ELEM_PUMP_VOLTS) == 0 && left(b) == 0);
    for (int i = 0; i < 1 + 63; i++)
        frame(b, 1, 0, 48000, 32);
    CHECK_NEAR(20 * log10(left(b) / full), -40, 0.01);
    for (int i = 0; i < 40; i++)
        frame(b, 1, 0, 48000, 32);
    CHECK_NEAR(left(b), full, 1e-3);
    bench_wire(b, PIN_XSMT, NH_LOW);
    for (int i = 0; i < 103; i++)
        frame(b, 1, 0, 48000, 32);
    CHECK(left(b) > 0 && left(b) < 1e-4);
    frame(b, 1, 0, 48000, 32);
    CHECK(left(b) == 0);
    bench_free(b);
}

/* Without a clock: silent after four frames, and after a second without its pump */
static void rests(void) {
    bench *b = supplied(true);
    for (int i = 0; i < 200; i++)
        frame(b, 1, 0, 48000, 32);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(left(b) == 0);
    CHECK_NEAR(bench_load(b, PIN_DVDD), 0.5e-3, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_PUMP_VOLTS), -3.3, 1e-9);
    bench_run(b, bench_now(b) + NH_S);
    CHECK(bench_tuned(b, ELEM_PUMP_VOLTS) == 0);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Table 11 */
static void rates(void) {
    static const struct {
        double rate;
        int bits;
        bool good;
    } ROWS[] = {{8000, 16, false},  {8000, 32, false},  {16000, 16, false}, {16000, 32, true},  {32000, 16, true},
                {44100, 16, true},  {44100, 32, true},  {48000, 32, true},  {48000, 24, false}, {96000, 16, true},
                {192000, 32, true}, {384000, 32, true}, {22050, 32, false}, {64000, 32, false}};
    for (int i = 0; i < 14; i++) {
        bench *b = supplied(true);
        for (int k = 0; k < 200; k++)
            frame(b, 0.5, 0, ROWS[i].rate, ROWS[i].bits);
        CHECK(bench_faults(b) == (ROWS[i].good ? 0 : 1));
        CHECK((left(b) > 1) == ROWS[i].good);
        bench_free(b);
    }
    bench *b = supplied(true);
    bench_wire(b, PIN_FMT, NH_HIGH);
    frame(b, 0, 0, 48000, 32);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

int main(void) {
    as_loud_as_the_table();
    fades();
    rests();
    rates();
    return 0;
}
