/* ICS-43434 against its datasheet DS-000069, revision 1.2, pages 4 to 6, 12 and 15. */
#include "bench.h"
#include "tone.h"

extern const nh_model ics43434;

static bench *supplied(bool right, double level, double hertz) {
    bench *b = bench_new(&ics43434, 6);
    bench_wire(b, PIN_LR, right ? NH_HIGH : NH_LOW);
    bench_stimulus(b, STIM_LEVEL, level);
    bench_stimulus(b, STIM_HERTZ, hertz);
    bench_stimulus(b, STIM_ERROR, 0);
    bench_power(b, true);
    return b;
}
static unsigned frame(bench *b, double rate, int bits, uint32_t out[2]) {
    unsigned puts = bench_sound(b, PORT_SOUND, 0, 0, bits, rate, out);
    bench_run(b, bench_now(b) + (nh_time)(1e12 / rate));
    return puts;
}
/* What a tone has at its peak, dB below the highest number, and what else there is, dB below a tone of full scale */
static double level(bench *b, double hertz, double *rest) {
    tone t = {0};
    uint32_t out[2];
    for (int i = -600; i < 4800; i++) {
        unsigned puts = frame(b, 48000, 32, out);
        if (i < 0)
            continue;
        CHECK(puts == NH_LEFT && (out[0] & 0xff) == 0);
        tone_add(&t, i * hertz / 48000, (int32_t)out[0] / 2147483648.0);
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    if (rest)
        *rest = 20 * log10(tone_distortion(&t) * tone_peak(&t));
    return 20 * log10(tone_peak(&t));
}

int main(void) {
    double noise;
    CHECK_NEAR(level(supplied(false, 94, 1000), 1000, NULL), -26, 0.01);
    CHECK_NEAR(level(supplied(false, 54, 400), 400, &noise), -66, 0.05);
    CHECK_NEAR(noise, -90, 0.5);
    CHECK_NEAR(level(supplied(false, 120, 1000), 1000, NULL), 0, 0.01);
    bench *b = supplied(false, 94, 1000);
    bench_stimulus(b, STIM_ERROR, -1);
    CHECK_NEAR(level(b, 1000, NULL), -27, 0.01);

    /* 32768 clocks until it says something, 10.7 ms at 48 kHz; the other channel; what it draws */
    uint32_t out[2];
    b = supplied(true, 94, 1000);
    CHECK_NEAR(bench_load(b, PIN_VDD), 12e-6, 1e-9);
    while (!frame(b, 48000, 32, out)) {
    }
    CHECK_NEAR((double)bench_now(b) / NH_MS, 10.7, 0.05);
    CHECK(frame(b, 48000, 32, out) == NH_RIGHT);
    CHECK_NEAR(bench_load(b, PIN_VDD), 490e-6, 1e-9);
    bench_run(b, bench_now(b) + NH_MS); /* no clock */
    CHECK_NEAR(bench_load(b, PIN_VDD), 12e-6, 1e-9);
    CHECK(!frame(b, 16000, 32, out));
    CHECK_NEAR(bench_load(b, PIN_VDD), 230e-6, 1e-9);
    CHECK(bench_faults(b) == 0);
    CHECK(!frame(b, 2000, 32, out) && bench_faults(b) == 0);
    /* Neither 16 bits nor a rate between its two modes */
    frame(b, 48000, 16, out);
    CHECK(bench_faults(b) == 1);
    frame(b, 48000, 32, out);
    frame(b, 20000, 32, out);
    CHECK(bench_faults(b) == 2);
    bench_free(b);
    return 0;
}
