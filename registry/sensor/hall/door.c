/* TI DRV5032AJ and the disc magnet that it watches, axis upright like that of the chip. */
#include "drv5032.h"
#include "nh_math.h"

#define PI 3.14159265358979
#define PIECES 180 /* of half the rim: more change nothing beyond a millionth outside of the magnet */

/* mT along the axis of a disc that is magnetised through its height, seen from its middle. The disc is what a ring of
 * current around its rim is; the height is integrated on paper and the rim here. */
static double field_of_disc(double tesla, double radius, double height, double beside, double above) {
    double sum = 0, top = above + height / 2, bottom = above - height / 2;
    for (int i = 0; i < PIECES; i++) {
        double angle = PI * (i + 0.5) / PIECES, x = beside - radius * nh_cos(angle), y = radius * nh_sin(angle);
        double flat = x * x + y * y;
        double along = top / sqrt(flat + top * top) - bottom / sqrt(flat + bottom * bottom);
        sum += radius * (radius - beside * nh_cos(angle)) / flat * along;
    }
    return 1e3 * tesla / (4 * PI) * sum * 2 * PI / PIECES;
}

static void wake(nh_part *p, void *state) {
    static const thresholds AJ = {{4, 7, 9.5}, {3, 5.6, 7.5}};
    hall *h = state;
    double field = field_of_disc(nh_param(p, PARAM_REMANENCE), nh_param(p, PARAM_ACROSS) / 2, nh_param(p, PARAM_HEIGHT),
                                 nh_stimulus(p, STIM_BESIDE), nh_stimulus(p, STIM_ABOVE));
    look(h, &AJ, nh_stimulus(p, STIM_THRESHOLD), field + nh_stimulus(p, STIM_FIELD));
    nh_drive(p, PIN_OUT, h->near ? NH_LOW : NH_Z);
    nh_wake_at(p, nh_now(p) + PERIOD);
}

static void power(nh_part *p, void *state, bool on) {
    hall *h = state;
    h->near = false;
    if (!on)
        return;
    nh_load(p, PIN_VCC, 1.6e-6);
    nh_wake_at(p, nh_now(p) + STARTS);
}

const nh_model door_switch = {.name = "door-switch", .state_size = sizeof(hall), .power = power, .wake = wake};
