/* TI TMAG6180-Q1 after SLYS037A.
 *
 * Not in here: the control of its gain, which takes a second for what moves within 2 %, the drift over the years, and
 * the bandwidth of 100 kHz but for the 1.6 us that it is late.
 *
 * The outputs move in steps of a tenth of a degree or of 100 us, each with the value in the middle of its time. */
#include "encoder/magnetic/magnet.h"

#define START (38 * NH_US)
#define TOO_HIGH 5.9 /* V, typical, page 5 */
#define LATE 1.6e-6
#define HALLS_LATE 10e-6
#define SATURATES 20.0 /* mT */
#define SWITCHES 3.0   /* mT, up and down */
#define STEP 0.1       /* degree */
#define SHORTEST (2 * NH_US)
#define NOISE_VOLTS 0.5e-3

typedef struct sensor {
    magnet magnet;
    nh_time ready_at;
    bool x_low, y_low; /* a Hall output is low for a field above its operating point */
    bool drives;
} sensor;

/* What page 5 and 6 have for 3.3 V and for 5 V, or 5.5 V, and between them. */
static double at_supply(double supply, double low, double high) {
    double share = (supply - 3.3) / (5.0 - 3.3);
    return low + (high - low) * (share < 0 ? 0 : share > 1 ? 1 : share);
}

static void drives(nh_part *p, sensor *t, bool on) {
    t->drives = on;
    nh_tune(p, ELEM_CP_CLOSED, on);
    nh_tune(p, ELEM_CN_CLOSED, on);
    nh_tune(p, ELEM_SP_CLOSED, on);
    nh_tune(p, ELEM_SN_CLOSED, on);
    if (!on) {
        nh_drive(p, PIN_Q0, NH_Z);
        nh_drive(p, PIN_Q1, NH_Z);
    }
}

static bool latch(bool low, double field) {
    return field > SWITCHES || (low && field > -SWITCHES);
}

static void show(nh_part *p, sensor *t, double supply, double ahead) {
    double turns = magnet_seen(p, &t->magnet, LATE - ahead, at_supply(supply, 0.4, 0.56));
    /* Between the two outputs of a pair there is twice what one of them swings. */
    double top = supply * at_supply(supply, 0.62, 0.60), wrong = at_supply(supply, 0.056, 0.090);
    double unlike = nh_stimulus(p, STIM_MISMATCH) * at_supply(supply, 0.023, 0.024) / 2;
    double s = top * (1 - unlike) * nh_sin(2 * TURN * turns) + nh_stimulus(p, STIM_SINE) * wrong;
    double c = top * (1 + unlike) * nh_cos(2 * TURN * turns) + nh_stimulus(p, STIM_COSINE) * wrong;
    s += NOISE_VOLTS * magnet_noise(p, &t->magnet);
    c += NOISE_VOLTS * magnet_noise(p, &t->magnet);
    nh_tune(p, ELEM_SIN_HIGH_VOLTS, (supply + s) / 2);
    nh_tune(p, ELEM_SIN_LOW_VOLTS, (supply - s) / 2);
    nh_tune(p, ELEM_COS_HIGH_VOLTS, (supply + c) / 2);
    nh_tune(p, ELEM_COS_LOW_VOLTS, (supply - c) / 2);
    double field = nh_stimulus(p, STIM_FIELD);
    double hall = TURN * (magnet_angle(p, &t->magnet) - magnet_speed(p, &t->magnet) * HALLS_LATE);
    t->x_low = latch(t->x_low, field * nh_cos(hall));
    t->y_low = latch(t->y_low, field * nh_sin(hall));
    nh_drive(p, PIN_Q1, t->x_low ? NH_LOW : NH_HIGH);
    nh_drive(p, PIN_Q0, t->y_low ? NH_LOW : NH_HIGH);
}

static void go_on(nh_part *p, sensor *t) {
    if (nh_now(p) < t->ready_at) {
        nh_wake_at(p, t->ready_at);
        return;
    }
    double supply = nh_volts(p, PIN_VCC), hertz = fabs(magnet_speed(p, &t->magnet));
    nh_time step = MAGNET_LOOK;
    if (hertz * 360 * ((double)step / NH_S) > STEP)
        step = seconds(STEP / 360 / hertz);
    if (step < SHORTEST)
        step = SHORTEST;
    bool on = supply < TOO_HIGH;
    if (on)
        show(p, t, supply, (double)step / NH_S / 2);
    if (on != t->drives)
        drives(p, t, on);
    nh_wake_at(p, nh_now(p) + step);
}

static void power(nh_part *p, void *state, bool on) {
    sensor *t = state;
    if (!on)
        return;
    *t = (sensor){.ready_at = nh_now(p) + START};
    magnet_start(p, &t->magnet);
    drives(p, t, false);
    nh_load(p, PIN_VCC, 6.5e-3);
    nh_wake_at(p, t->ready_at);
}

static void wake(nh_part *p, void *state) {
    sensor *t = state;
    if (nh_now(p) == t->ready_at && nh_stimulus(p, STIM_FIELD) < SATURATES)
        nh_fault(p, "%.0f mT are too little: below 20 mT nobody says what it tells", nh_stimulus(p, STIM_FIELD));
    go_on(p, t);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    sensor *t = state;
    magnet_stimulus(p, &t->magnet, index, value);
    if (index == STIM_FIELD && value < SATURATES)
        nh_fault(p, "%.0f mT are too little: below 20 mT nobody says what it tells", value);
    go_on(p, t);
}

const nh_model tmag6180 = {
    .name = "tmag6180",
    .state_size = sizeof(sensor),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
