/* Maxim MAX98357A after its datasheet 19-6779, revision 11: a bridge whose outputs are the mean of their pulses, set
 * anew by each frame.
 *
 * Left out: the pulses with their disturbance, noise, the digital low-pass filter, the ramp from silence at
 * the start, and TDM. The sheet does not say, and these are estimates: that it switches off at 150 C and comes back at
 * 135, that the chip follows its losses within 0.1 s, and that switching costs 2 % of what it delivers; with that it
 * has the 92 % of page 5. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define FULL_SCALE 1.8010 /* V, the peak of 2.1 dBV */
#define BLOCKED 3.7       /* Hz, page 16 */
#define TURN 6.283185307179586
#define STARTS (7 * NH_MS)
#define TRIPS 2.8
#define AGAIN (100 * NH_US)
#define NOTICES NH_US /* an estimate: how long after it switches on it looks at the current */
#define SWITCHING 1.02
#define UNHEARD 1e-3 /* V */
#define THETA 48.0
#define TOO_HOT 150.0
#define COOL_ENOUGH 135.0
#define OHMS 0.235   /* of an output */
#define WARMS_IN 0.1 /* s */
#define LOOKS (1 * NH_MS)

typedef struct bridge {
    double mid, half; /* V, as the outputs have them */
    double constant;  /* the mean of the samples, which it takes away */
    double warmer;    /* K, than the air */
    nh_time felt, begun, rests;
    nh_time silent; /* when the next frame is missing */
    bool runs, closed, hot, told, tries;
} bridge;

static double celsius(nh_part *p, bridge *c, double watts) {
    double gone = (double)(nh_now(p) - c->felt) / (double)NH_S, end = watts * THETA;
    c->warmer = end + (c->warmer - end) * nh_exp(-gone / WARMS_IN);
    c->felt = nh_now(p);
    return nh_ambient(p) + c->warmer;
}

static void bridge_on(nh_part *p, bridge *c, bool on) {
    if (c->closed == on)
        return;
    c->closed = on;
    nh_tune(p, ELEM_ONP_CLOSED, on);
    nh_tune(p, ELEM_ONN_CLOSED, on);
}

/* Table 5: the share of the left and of the right channel. False: off */
static bool channels(nh_part *p, double *left, double *right) {
    double v = nh_volts(p, PIN_SD_MODE);
    *left = v > 1.4 ? 1 : v > 0.77 ? 0 : 0.5;
    *right = 1 - *left;
    return v > 0.16;
}

/* Table 8, by the ranges of page 7 */
static double gain(nh_part *p, double vdd) {
    double v = nh_volts(p, PIN_GAIN_SLOT) / fmax(vdd, 0.1);
    double db = v > 0.875 ? 6 : v > 0.625 ? 3 : v > 0.375 ? 9 : v > 0.125 ? 15 : 12;
    return nh_pow(10, db / 20);
}

static bool understands(double hertz) {
    return (hertz >= 7600 && hertz <= 8400) || (hertz >= 15200 && hertz <= 16800) ||
           (hertz >= 30400 && hertz <= 50400) || (hertz >= 83800 && hertz <= 100800);
}

static void rest(nh_part *p, bridge *c) {
    double left, right;
    c->runs = false;
    bridge_on(p, c, false);
    nh_load(p, PIN_VDD1, channels(p, &left, &right) ? 340e-6 : 0.6e-6);
    nh_wake_at(p, nh_now(p) + LOOKS);
}

static bool too_much(nh_part *p, bridge *c) {
    if (fabs(nh_amps(p, ELEMENT_ONP)) <= TRIPS && fabs(nh_amps(p, ELEMENT_ONN)) <= TRIPS)
        return false;
    if (c->rests + NH_MS < nh_now(p))
        nh_note(p, "more than %.1f A at an output: it switches off for a while", TRIPS);
    c->rests = nh_now(p) + AGAIN;
    return true;
}

static unsigned sound(nh_part *p, void *state, int port, const nh_msg *in, uint32_t out[2]) {
    bridge *c = state;
    (void)port, (void)out;
    double left, right, seconds = 2.0 * in->bits * in->bit_ps * 1e-12, vdd = nh_volts(p, PIN_VDD1);
    if (!channels(p, &left, &right)) {
        rest(p, c);
        return 0;
    }
    bool good = understands(1 / seconds) && (in->bits == 16 || in->bits == 24 || in->bits == 32);
    if (!good && !c->told)
        nh_fault(p,
                 "%.0f frames a second of twice %d bits: it understands 8, 16, 32, 44.1, 48, 88.2 and 96 kHz with 16, "
                 "24 or 32",
                 1 / seconds, in->bits);
    c->told = !good;
    if (!good) {
        rest(p, c);
        return 0;
    }
    if (!c->runs) {
        c->runs = true;
        c->begun = nh_now(p);
        c->constant = 0;
        celsius(p, c, 0);
    }
    c->silent = nh_now(p) + 2 * (nh_time)(seconds * 1e12);
    nh_wake_at(p, c->silent);

    double sample = (left * (int32_t)nh_sample(in, 0) + right * (int32_t)nh_sample(in, 1)) / 2147483648.0;
    c->constant += (sample - c->constant) * TURN * BLOCKED * seconds;
    double mid = vdd / 2, half = (sample - c->constant) * FULL_SCALE * gain(p, vdd) / 2;
    half = half > mid ? mid : half < -mid ? -mid : half;

    double ip = nh_amps(p, ELEMENT_ONP), im = nh_amps(p, ELEMENT_ONN);
    double given = (c->mid + c->half) * ip + (c->mid - c->half) * im;
    double lost = OHMS * (ip * ip + im * im) + (SWITCHING - 1) * fmax(given, 0) + 2.75e-3 * vdd;
    double hot = celsius(p, c, lost);
    if (hot > TOO_HOT && !c->hot)
        nh_note(p, "the chip is hotter than %.0f C: it switches off until it has cooled", TOO_HOT);
    c->hot = hot > (c->hot ? COOL_ENOUGH : TOO_HOT);
    too_much(p, c);
    bool was = c->closed;
    bridge_on(p, c, !c->hot && nh_now(p) >= c->rests && nh_now(p) - c->begun >= STARTS);
    c->tries = c->closed && !was;
    if (c->tries)
        nh_wake_at(p, nh_now(p) + NOTICES);
    if (fabs(mid - c->mid) + fabs(half - c->half) > UNHEARD) {
        nh_tune(p, ELEM_HALFP_VOLTS, mid + half);
        nh_tune(p, ELEM_HALFN_VOLTS, mid - half);
        c->mid = mid;
        c->half = half;
    }
    /* From the supply comes the current of an output as long as its pulse is high. */
    double amps = c->closed && vdd > 0 ? given / vdd * SWITCHING : 0;
    nh_load(p, PIN_VDD1, 2.75e-3 + fmax(amps, 0));
    return 0;
}

static void power(nh_part *p, void *state, bool on) {
    if (on) {
        celsius(p, state, 0);
        rest(p, state);
    }
}

static void wake(nh_part *p, void *state) {
    bridge *c = state;
    if (c->tries && nh_now(p) < c->silent) {
        c->tries = false;
        if (too_much(p, c))
            bridge_on(p, c, false);
        nh_wake_at(p, c->silent);
        return;
    }
    /* No frame has come for two, or nothing was going on. */
    rest(p, c);
}

const nh_model max98357a = {
    .name = "max98357a",
    .state_size = sizeof(bridge),
    .power = power,
    .wake = wake,
    .sound = sound,
};
