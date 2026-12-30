/* Everlight ALS-PT19-315C, DLS-0000039, revision 8: a current in proportion to the light (figure 1 and the table of
 * page 4), which changes with the warmth (figure 5). The transistor of the package multiplies it by GAIN and adds what
 * figure 4 says of the supply. */
#include "nh_model.h"

#define AMPS_PER_LUX 0.15e-6 /* at 5 V, white light */
/* What the `npn` of the package makes of a current into its base at 5 V. */
#define GAIN (300 * (1 + 4.6 / 38))

typedef struct point {
    double x, y;
} point;

/* degrees, share of the current at 25 */
static const point WARMTH[] = {{-40, 0.725}, {-25, 0.80}, {0, 0.905}, {25, 1}, {60, 1.10}, {85, 1.18}};

static double warmth(double at) {
    int last = (int)(sizeof WARMTH / sizeof *WARMTH) - 1, i = 1;
    while (i < last && at > WARMTH[i].x) {
        i++;
    }
    point a = WARMTH[i - 1], b = WARMTH[i];
    return a.y + (b.y - a.y) * (at - a.x) / (b.x - a.x);
}

static void shine(nh_part *p) {
    double light = nh_stimulus(p, STIM_LIGHT) * nh_stimulus(p, STIM_LAMP) * nh_stimulus(p, STIM_GAIN);
    nh_tune(p, ELEM_PHOTO_AMPS, light * AMPS_PER_LUX * warmth(nh_stimulus(p, STIM_TEMPERATURE)) / GAIN);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        shine(p);
    }
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    shine(p);
}

const nh_model als_pt19_model = {.name = "als_pt19", .power = power, .stimulus = stimulus};
