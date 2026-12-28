/* pmsm.c - a motor with permanent magnets and three windings in star.
 *
 * The windings are circuit elements: an inductor into a source that is the voltage induced by the
 * magnets, with the resistance of the copper. Here the magnets turn. While anything flows or turns the
 * voltage and the torque are renewed every STEP, much faster than the electrical angle changes, and
 * hold in between. While the current hardly changes and the magnets turn slowly that is as good for longer.
 *
 * Positive angles take the field from u over v to w: with the rotor at 0 the magnets lie along u.
 *
 * Heat goes from each winding into the iron and from there into the air. What the motor needs to
 * turn without a load is friction on its shaft; all of it heats the iron.
 *
 * A run lasts seconds, and iron needs minutes. So a scenario may say how warm the iron is, and with it the windings; it
 * goes on from there.
 *
 * A resistor beside each inductor stands for the iron, which cannot follow a fast change.
 *
 * Left out: inductance that differs along and across the magnets, teeth that saturate one by one,
 * heat from the iron beside the inductors. */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

#define TURN 6.283185307179586
#define COPPER 0.00393 /* per K, at 20 to 25 C */
#define STEP (10 * NH_US)
#define LONG_STEP (50 * NH_US)
#define LITTLE_TURN 0.01   /* rad, electrical: the voltage is off by half of that at most, as a share */
#define LITTLE_CHANGE 5e-3 /* of the current from one look to the next, as a share */
#define REST (50 * NH_US)  /* nothing turns and the currents stay */

typedef struct pmsm {
    double warm[3], iron; /* K above the iron; the iron above the air */
    double joules[3];     /* since the last look at the heat */
    double rubbed;
    nh_time looked, stepped;
    double angle;  /* at `stepped` */
    double flowed; /* A, one step before */
    double told;   /* C, of the thermistor */
    bool hot;
} pmsm;

static const int WINDING[3] = {ELEMENT_EU, ELEMENT_EV, ELEMENT_EW};
static const int INDUCED[3] = {ELEM_EU_VOLTS, ELEM_EV_VOLTS, ELEM_EW_VOLTS};
static const int OHMS[3] = {ELEM_EU_OHMS, ELEM_EV_OHMS, ELEM_EW_OHMS};

static double celsius(nh_part *p, const pmsm *m, int phase) {
    return nh_ambient(p) + m->iron + m->warm[phase];
}

/* A hundred times a second is often for something that takes seconds. */
static void heat(nh_part *p, pmsm *m) {
    double seconds = fmax((double)(nh_now(p) - m->looked) / NH_S, 1e-12);
    m->looked = nh_now(p);
    double winding = nh_param(p, PARAM_WINDING_K_W), fast = nh_param(p, PARAM_WINDING_S);
    double k_w = nh_param(p, PARAM_K_W), slow = k_w * nh_param(p, PARAM_J_K);
    double watts = m->rubbed / seconds, hottest = -INFINITY;
    for (int k = 0; k < 3; k++) {
        double w = m->joules[k] / seconds;
        /* A phase alone has a third of the way out. */
        m->warm[k] += (3 * winding * w - m->warm[k]) * (1 - nh_exp(-seconds / fast));
        m->joules[k] = 0;
        watts += w;
    }
    m->rubbed = 0;
    m->iron += (watts * k_w - m->iron) * (1 - nh_exp(-seconds / slow));
    for (int k = 0; k < 3; k++) {
        double c = celsius(p, m, k);
        hottest = fmax(hottest, c);
        nh_tune(p, OHMS[k], nh_param(p, PARAM_OHMS) * (1 + COPPER * (c - 25)));
    }
    double most = nh_param(p, PARAM_MOST);
    if (hottest > most && !m->hot) {
        m->hot = true;
        nh_fault(p, "a winding is at %.0f C, above the %.0f C that its maker allows", hottest, most);
    }
    double iron = nh_ambient(p) + m->iron;
    if (fabs(iron - m->told) > 0.05) {
        m->told = iron;
        nh_tune(p, ELEM_NTC_OHMS,
                nh_param(p, PARAM_NTC_OHMS) * nh_exp(nh_param(p, PARAM_NTC_BETA) * (1 / (iron + 273.15) - 1 / 298.15)));
    }
}

/* Above some current the iron is full, and more of it gives less than before. */
static double full(nh_part *p, double amps) {
    double from = nh_param(p, PARAM_LINEAR_AMPS), kt = nh_param(p, PARAM_KT);
    if (!(from > 0) || amps <= from)
        return 1;
    double torque = from * kt + nh_param(p, PARAM_SOFT_NM) * nh_log2(1 + (amps - from) * nh_param(p, PARAM_SOFT_PER_A));
    return torque / (amps * kt);
}

static void wake(nh_part *p, void *state) {
    pmsm *m = state;
    double seconds = (double)(nh_now(p) - m->stepped) / NH_S;
    m->stepped = nh_now(p);
    double angle = nh_angle(p, PIN_SHAFT), speed = nh_speed(p, PIN_SHAFT);
    double poles = nh_param(p, PARAM_POLES), kt = nh_param(p, PARAM_KT), flux = kt / 1.5; /* poles times Vs */

    double torque = 0, amps[3], along = 0, across = 0;
    for (int k = 0; k < 3; k++) {
        amps[k] = nh_amps(p, WINDING[k]);
        torque -= flux * amps[k] * nh_sin(poles * angle - k * TURN / 3);
        along += amps[k] * nh_cos(k * TURN / 3) * 2 / 3;
        across += amps[k] * nh_sin(k * TURN / 3) * 2 / 3;
        double ohms = nh_param(p, PARAM_OHMS) * (1 + COPPER * (celsius(p, m, k) - 25));
        m->joules[k] += amps[k] * amps[k] * ohms * seconds;
    }
    double flows = nh_hypot(along, across);
    torque *= full(p, flows);
    torque += nh_param(p, PARAM_COGGING) * nh_sin(nh_param(p, PARAM_COGS) * angle);
    nh_torque(p, PIN_SHAFT, torque);
    m->rubbed += (nh_param(p, PARAM_DRAG) + nh_param(p, PARAM_DRAG_SPEED) * fabs(speed)) * fabs(angle - m->angle);
    m->angle = angle;
    if (nh_now(p) - m->looked >= 10 * NH_MS)
        heat(p, m);

    bool rests = speed == 0 && fabs(flows - m->flowed) < 1e-3 * (flows + 1);
    double before = m->flowed;
    m->flowed = flows;
    bool steady = fabs(flows - before) < LITTLE_CHANGE * flows && poles * fabs(speed) * LONG_STEP / NH_S < LITTLE_TURN;
    nh_time next = rests ? REST : steady ? LONG_STEP : STEP;
    /* In the middle of the time for which it holds. */
    double middle = poles * (angle + speed * (double)next / NH_S / 2);
    for (int k = 0; k < 3; k++)
        nh_tune(p, INDUCED[k], -flux * speed * nh_sin(middle - k * TURN / 3));
    nh_wake_at(p, nh_now(p) + next);
}

static void power(nh_part *p, void *state, bool on) {
    pmsm *m = state;
    if (!on)
        return;
    m->told = -1000;
    nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRAG), nh_param(p, PARAM_DRAG_SPEED));
    m->angle = nh_angle(p, PIN_SHAFT);
    nh_wake_at(p, nh_now(p) + 1);
}

/* What it has warmed up by before anybody looked. */
static void stimulus(nh_part *p, void *state, int index, double value) {
    pmsm *m = state;
    (void)index;
    m->iron = value;
    for (int k = 0; k < 3; k++)
        m->warm[k] = 0;
    heat(p, m);
}

const nh_model pmsm_model = {
    .name = "pmsm",
    .state_size = sizeof(pmsm),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
