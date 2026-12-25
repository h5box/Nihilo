/* TDK InvenSense ICS-43434 after its datasheet DS-000069, revision 1.2: a tone and the noise floor, as numbers of
 * 24 bits.
 *
 * Left out: distortion below the level at which it clips, its filters and their delay of two frames. The noise is
 * white; its strength is that of page 4. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define TURN 6.283185307179586
#define FULL 8388607.0      /* the highest number */
#define SENSITIVITY (-26.0) /* dB FS at 94 dB SPL */
#define NOISE_DB (-90.0)    /* dB FS, rms; full scale is a tone, whose rms is 3 dB below its peak */
#define FIRST 512           /* frames, 32768 clocks */

typedef struct ear {
    uint32_t dice;
    int frames; /* since the clock came */
    bool told;
    double turns;
} ear;

static void sleeps(nh_part *p, ear *e) {
    e->frames = 0;
    nh_load(p, PIN_VDD, 12e-6);
}

/* Between -1 and 1 */
static double throw(ear * e) {
    e->dice ^= e->dice << 13;
    e->dice ^= e->dice >> 17;
    e->dice ^= e->dice << 5;
    return (double)e->dice / 2147483648.0 - 1;
}

static uint32_t hears(nh_part *p, ear *e, double seconds) {
    double loud = nh_pow(10, (SENSITIVITY + nh_stimulus(p, STIM_LEVEL) - 94 + nh_stimulus(p, STIM_ERROR)) / 20);
    e->turns += nh_stimulus(p, STIM_HERTZ) * seconds;
    e->turns -= floor(e->turns);
    /* The sum of two throws has a variance of 2/3, a tone of 1/2. */
    double noise = nh_pow(10, NOISE_DB / 20) * sqrt(0.75) * (throw(e) + throw(e));
    double value = FULL * (loud * nh_sin(TURN * e->turns) + noise);
    value = value > FULL ? FULL : value < -FULL - 1 ? -FULL - 1 : value;
    return (uint32_t)(int32_t)lround(value) << 8;
}

static unsigned sound(nh_part *p, void *state, int port, const nh_msg *in, uint32_t out[2]) {
    ear *e = state;
    (void)port;
    double seconds = 2.0 * in->bits * in->bit_ps * 1e-12, hertz = 1 / seconds;
    nh_wake_at(p, nh_now(p) + 2 * (nh_time)(seconds * 1e12));
    if (hertz < 3125) {
        sleeps(p, e);
        return 0;
    }
    bool low = hertz >= 6249 && hertz <= 18750, high = hertz >= 23000 && hertz <= 51600;
    bool good = in->bits == 32 && (low || high);
    if (!good && !e->told)
        nh_fault(p, "%.0f frames a second of %d clocks: it wants 64 clocks, and 6250 to 18750 or 23000 to 51600 frames",
                 hertz, 2 * in->bits);
    e->told = !good;
    if (!e->frames)
        nh_load(p, PIN_VDD, high ? 490e-6 : 230e-6);
    e->frames += e->frames < FIRST;
    if (!good || e->frames < FIRST)
        return 0;
    out[0] = out[1] = hears(p, e, seconds);
    return nh_level(p, PIN_LR) ? NH_RIGHT : NH_LEFT;
}

static void power(nh_part *p, void *state, bool on) {
    ear *e = state;
    if (on) {
        e->dice = 0x2545f491;
        sleeps(p, e);
    }
}

static void wake(nh_part *p, void *state) {
    sleeps(p, state);
}

const nh_model ics43434 = {
    .name = "ics43434",
    .state_size = sizeof(ear),
    .power = power,
    .wake = wake,
    .sound = sound,
};
