/* A fan with its electronics inside.
 *
 * Its speed goes to a target: to the nominal one at the nominal voltage and in proportion to the voltage, and with a
 * pin PWM on a straight line from the speed of the document at no duty to that at full duty. The power that the air
 * takes goes with the third power of the speed, so its current is that of the document times the cube of the speed over
 * the voltage. While it gets up to speed, and while something holds it, it takes the most that the document allows.
 *
 * Pins: PLUS, MINUS and perhaps TACH and PWM. TACH pulls down for half of each of `pulses` in a turn. */
#include "nh_model.h"

#define STEP (10 * NH_MS)
#define NEAR 0.95         /* of its target: until then it speeds up */
#define SILENT_RPM 60.0   /* below which TACH tells nothing */
#define FADES (1 * NH_MS) /* a level that stays so long is one, and no pulse */

typedef struct fan {
    double rpm, duty;
    nh_time step, tach;     /* what comes next */
    nh_time rose, was_high; /* of the last pulse at PWM */
    bool low;               /* TACH */
} fan;

static double nominal(nh_part *p, const fan *f) {
    double volts = nh_volts(p, PIN_PLUS) / nh_param(p, PARAM_NOMINAL), full = nh_param(p, PARAM_RPM);
    double least = nh_param(p, PARAM_RPM_LEAST);
    return volts * (least + (full - least) * f->duty);
}

static void ask(nh_part *p, const fan *f) {
    nh_wake_at(p, f->step < f->tach ? f->step : f->tach);
}

static void turn(nh_part *p, fan *f) {
    double held = nh_stimulus(p, STIM_HELD) > 0.5, target = held ? 0 : nominal(p, f);
    double dt = (double)STEP * 1e-12, lag = nh_param(p, PARAM_LAG);
    f->rpm = held ? 0 : f->rpm + (target - f->rpm) * dt / (lag + dt);
    double share = f->rpm / nh_param(p, PARAM_RPM), volts = nh_volts(p, PIN_PLUS) / nh_param(p, PARAM_NOMINAL);
    double amps = nh_param(p, PARAM_AMPS) * share * share * share / (volts > 0.1 ? volts : 0.1);
    double most = nh_param(p, PARAM_AMPS_MOST);
    nh_load(p, PIN_PLUS, held || f->rpm < NEAR * target || amps > most ? most : amps);
}

#if defined PIN_TACH
static void tell(nh_part *p, fan *f) {
    if (f->rpm < SILENT_RPM) {
        /* Where it stands, a pole may lie before the sensor or not: here none does. */
        f->low = false;
        nh_drive(p, PIN_TACH, NH_Z);
        f->tach = nh_now(p) + STEP;
        return;
    }
    f->low = !f->low;
    nh_drive(p, PIN_TACH, f->low ? NH_LOW : NH_Z);
    f->tach = nh_now(p) + (nh_time)(60e12 / (2 * nh_param(p, PARAM_PULSES) * f->rpm) + 0.5);
}
#endif

static void power(nh_part *p, void *state, bool on) {
    fan *f = state;
    if (!on)
        return;
    *f = (fan){.duty = 1, .step = nh_now(p), .tach = NH_NEVER, .rose = NH_NEVER, .was_high = NH_NEVER};
#if defined PIN_PWM
    f->duty = nh_level(p, PIN_PWM);
#endif
#if defined PIN_TACH
    f->tach = nh_now(p) + STEP;
#endif
    ask(p, f);
}

static void wake(nh_part *p, void *state) {
    fan *f = state;
    nh_time now = nh_now(p);
    if (now >= f->step) {
#if defined PIN_PWM
        /* A level that stays. */
        if (f->rose != NH_NEVER && now - f->rose > FADES)
            f->duty = nh_level(p, PIN_PWM);
#endif
        turn(p, f);
        f->step = now + STEP;
    }
#if defined PIN_TACH
    if (now >= f->tach)
        tell(p, f);
#endif
    ask(p, f);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
#if defined PIN_PWM
    fan *f = state;
    nh_time now = nh_now(p);
    if (pin != PIN_PWM)
        return;
    if (!high) {
        if (f->rose != NH_NEVER)
            f->was_high = now - f->rose;
        else
            f->duty = 0;
        return;
    }
    if (f->rose != NH_NEVER && f->was_high != NH_NEVER && now > f->rose)
        f->duty = (double)f->was_high / (double)(now - f->rose);
    f->rose = now;
#else
    (void)p, (void)state, (void)pin, (void)high;
#endif
}

#if defined PIN_PWM
static bool pwm(nh_part *p, void *state, int pin, const nh_pulses *pulses) {
    fan *f = state;
    (void)pin;
    f->rose = f->was_high = NH_NEVER;
    f->duty = pulses->hertz > 0 ? pulses->duty : nh_level(p, PIN_PWM);
    return true;
}
#endif

const nh_model fan_model = {
    .name = "fan",
    .state_size = sizeof(fan),
    .power = power,
    .wake = wake,
    .edge = edge,
#if defined PIN_PWM
    .pwm = pwm,
#endif
};
