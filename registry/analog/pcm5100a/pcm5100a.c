/* TI PCM5100A after its datasheet ZHCSA60C, with SCK at ground: two voltages around the ground, set anew by each
 * frame.
 *
 * Left out: noise and distortion, the filters and their delay, the emphasis, a clock at SCK and left-justified data,
 * which it reports. How long it takes to start after its sixteen frames is not in the sheet, and so it takes no time.
 */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define FULL_SCALE 2.9698 /* V, the peak of 2.1 V rms */
#define LOCKS 16          /* frames, page 25 */
#define STEPS 104         /* of 1 dB until it is silent, page 16 */
#define GONE NH_S         /* without a clock until the pump stops, page 33 */

typedef struct dac {
    int frames;    /* since the clock came */
    int down;      /* steps below full loudness */
    double out[2]; /* V */
    bool runs, told;
} dac;

static void output(nh_part *p, dac *d, double left, double right) {
    if (left != d->out[0])
        nh_tune(p, ELEM_LEFT_VOLTS, left);
    if (right != d->out[1])
        nh_tune(p, ELEM_RIGHT_VOLTS, right);
    d->out[0] = left;
    d->out[1] = right;
}

/* Page 9, without a tone at the inputs, and with one */
static void draws(nh_part *p, double digital, double analog) {
    nh_load(p, PIN_DVDD, digital);
    nh_load(p, PIN_AVDD, analog / 2);
    nh_load(p, PIN_CPVDD, analog / 2);
}

static void standby(nh_part *p, dac *d, bool pump) {
    output(p, d, 0, 0);
    d->frames = 0;
    d->down = STEPS;
    if (!pump)
        nh_tune(p, ELEM_PUMP_VOLTS, 0);
    d->runs = pump;
    draws(p, 0.5e-3, 0.2e-3);
}

static bool within(double hertz, double low, double high) {
    return hertz >= 0.96 * low && hertz <= 1.04 * high;
}
/* Table 11, and the bands of page 24 */
static bool understands(double hertz, int bits) {
    bool usual = within(hertz, 32e3, 48e3) || within(hertz, 88.2e3, 96e3) || within(hertz, 176.4e3, 192e3) ||
                 within(hertz, 384e3, 384e3);
    return (bits == 32 && within(hertz, 16e3, 16e3)) || ((bits == 16 || bits == 32) && usual);
}

static unsigned sound(nh_part *p, void *state, int port, const nh_msg *in, uint32_t out[2]) {
    dac *d = state;
    (void)port, (void)out;
    double seconds = 2.0 * in->bits * in->bit_ps * 1e-12;
    bool good = understands(1 / seconds, in->bits), format = !nh_level(p, PIN_FMT) && !nh_level(p, PIN_SCK);
    nh_wake_at(p, nh_now(p) + 4 * (nh_time)(seconds * 1e12));
    if (!good && !d->told)
        nh_fault(
            p,
            "%.0f frames a second of twice %d bits: with SCK at ground it wants twice 16 or 32 bits and one of the "
            "usual rates from 32 to 384 kHz, or 16 kHz with 32 bits",
            1 / seconds, in->bits);
    if (!format && !d->told)
        nh_fault(p, "a clock at SCK and left-justified data (FMT high) are not modelled");
    d->told = !good || !format;
    if (d->told) {
        standby(p, d, true);
        return 0;
    }
    if (d->frames < LOCKS && ++d->frames == LOCKS) {
        nh_tune(p, ELEM_PUMP_VOLTS, -nh_volts(p, PIN_CPVDD));
        d->runs = true;
    }
    if (d->frames < LOCKS)
        return 0;
    d->down += nh_level(p, PIN_XSMT) ? (d->down > 0 ? -1 : 0) : (d->down < STEPS ? 1 : 0);
    double share = d->down < STEPS ? nh_pow(10, -d->down / 20.0) / 2147483648.0 : 0;
    share *= FULL_SCALE * (1 + nh_stimulus(p, STIM_ERROR) / 100);
    int32_t left = (int32_t)nh_sample(in, 0), right = (int32_t)nh_sample(in, 1);
    output(p, d, share * left, share * right);
    draws(p, left || right ? 8e-3 : 7e-3, left || right ? 22e-3 : 11e-3);
    return 0;
}

static void power(nh_part *p, void *state, bool on) {
    nh_tune(p, ELEM_CORE_VOLTS, on ? 1.8 : 0);
    if (on)
        standby(p, state, false);
}

/* No frame for four, page 15; and then for a second */
static void wake(nh_part *p, void *state) {
    dac *d = state;
    bool first = d->frames > 0;
    standby(p, d, first && d->runs);
    if (first)
        nh_wake_at(p, nh_now(p) + GONE);
}

const nh_model pcm5100a = {
    .name = "pcm5100a",
    .state_size = sizeof(dac),
    .power = power,
    .wake = wake,
    .sound = sound,
};
