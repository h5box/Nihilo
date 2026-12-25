/* 4-wire cooling fan bench model: tracks PWM duty and emits 2 pulses/rev open-drain on TACH. */
#include "nh_model.h"

#include <math.h>

#define MAX_RPM 6000.0
#define TICK (100 * NH_US)

typedef struct {
    nh_time last_rise;
    nh_time last_fall;
    double duty;
    bool tach_low;
    nh_time tach_next;
    nh_time check_next;
} fan_state;

static void plan(nh_part *p, const fan_state *s) {
    nh_time next = s->check_next;
    if (s->tach_next < next)
        next = s->tach_next;
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *st, bool on) {
    fan_state *s = st;
    (void)on;
    *s = (fan_state){
        .tach_next = NH_NEVER,
        .check_next = nh_now(p) + TICK,
    };
    nh_drive(p, PIN_TACH, NH_Z);
    plan(p, s);
}

static void edge(nh_part *p, void *st, int pin, bool high) {
    fan_state *s = st;
    if (pin != PIN_PWM)
        return;
    nh_time now = nh_now(p);
    if (high) {
        if (s->last_rise > 0 && s->last_fall > s->last_rise && now > s->last_rise) {
            double d = (double)(s->last_fall - s->last_rise) / (double)(now - s->last_rise);
            if (d >= 0.0 && d <= 1.0)
                s->duty = d;
        }
        s->last_rise = now;
    } else {
        s->last_fall = now;
    }
}

static void wake(nh_part *p, void *st) {
    fan_state *s = st;
    nh_time now = nh_now(p);
    if (now >= s->check_next) {
        s->check_next = now + TICK;
        /* Handle DC 0% or 100% PWM cleanly if no edges seen recently. */
        if (now - s->last_rise > 500 * NH_US && now - s->last_fall > 500 * NH_US)
            s->duty = nh_level(p, PIN_PWM) ? 1.0 : 0.0;
        bool stalled = nh_stimulus(p, STIM_STALLED) >= 0.5;
        double rpm = stalled ? 0.0 : (MAX_RPM * s->duty);
        if (rpm < 200.0) {
            s->tach_low = false;
            s->tach_next = NH_NEVER;
            nh_drive(p, PIN_TACH, NH_Z);
        } else if (s->tach_next == NH_NEVER) {
            nh_time half_pulse = (nh_time)llround((15.0 / rpm) * (double)NH_S);
            s->tach_low = true;
            nh_drive(p, PIN_TACH, NH_LOW);
            s->tach_next = now + half_pulse;
        }
    }
    if (now >= s->tach_next) {
        bool stalled = nh_stimulus(p, STIM_STALLED) >= 0.5;
        double rpm = stalled ? 0.0 : (MAX_RPM * s->duty);
        if (rpm < 200.0) {
            s->tach_low = false;
            s->tach_next = NH_NEVER;
            nh_drive(p, PIN_TACH, NH_Z);
        } else {
            nh_time half_pulse = (nh_time)llround((15.0 / rpm) * (double)NH_S);
            s->tach_low = !s->tach_low;
            nh_drive(p, PIN_TACH, s->tach_low ? NH_LOW : NH_Z);
            s->tach_next = now + half_pulse;
        }
    }
    plan(p, s);
}

const nh_model bench_fan = {
    .name = "bench_fan",
    .state_size = sizeof(fan_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
