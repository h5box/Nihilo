/* TI DRV5032AJ and the disc magnet on the door. The chip looks at the field 20 times a second and
 * holds its output between the looks. */
#include "nh_model.h"

#define PI 3.14159265358979
/* Br V / (4 pi) of a disc of 10 x 3 mm with 1.17 T, in mT mm3 */
#define DISC (1170.0 * PI * 25.0 * 3.0 / (4 * PI))
#define DISC_RADIUS 5.0 /* mm */
/* 1.6 uA at 3 V and 2.3 uA at 5 V, both typical; 3.5 uA at most at 3 V */
#define AMPS_AT_3V 1.6e-6
#define AMPS_PER_VOLT 0.35e-6

typedef struct {
    bool closed;
} state;

static double root(double x) {
    double r = x > 1 ? x : 1;
    for (int i = 0; i < 40; i++)
        r = (r + x / r) / 2;
    return r;
}

/* mT upwards through the chip of a dipole that lies `rho` beside and `z` above or below it, mm */
static double dipole(double rho, double z) {
    double r2 = rho * rho + z * z;
    return DISC / (r2 * root(r2)) * (1 - 3 * z * z / r2);
}

static double field(nh_part *p) {
    double rho = nh_param(p, PARAM_INSET) * 1e3 + nh_stimulus(p, STIM_GAP) * 1e3 + DISC_RADIUS;
    double lift = nh_stimulus(p, STIM_LIFT) * 1e3;
    double image = 2 * nh_param(p, PARAM_HEIGHT) * 1e3 + lift;
    double b = dipole(rho, lift) + nh_stimulus(p, STIM_IRON) * dipole(rho, image);
    return b < 0 ? -b : b; /* it answers to either pole */
}

/* lowest, typical and highest of the datasheet */
static double between(double low, double typical, double high, double t) {
    return t < 0 ? typical + (typical - low) * t : typical + (high - typical) * t;
}

static void look(nh_part *p, void *opaque) {
    state *s = opaque;
    double t = nh_stimulus(p, STIM_THRESHOLD);
    double b = field(p);
    if (s->closed ? b < between(3.0, 5.6, 7.5, t) : b > between(4.0, 7.0, 9.5, t))
        s->closed = !s->closed;
    nh_drive(p, PIN_OUT, s->closed ? NH_LOW : NH_Z);
    nh_load(p, PIN_VCC, AMPS_AT_3V + AMPS_PER_VOLT * (nh_volts(p, PIN_VCC) - 3));
    nh_wake_at(p, nh_now(p) + (nh_time)(nh_stimulus(p, STIM_SAMPLING) * (double)NH_S));
}

static void power(nh_part *p, void *opaque, bool on) {
    (void)opaque;
    if (on)
        nh_wake_at(p, nh_now(p) + 55 * NH_US); /* power-on time, typical */
}

const nh_model door_magnet = {
    .name = "door-magnet",
    .state_size = sizeof(state),
    .power = power,
    .wake = look,
};
