/* 74HC595: eight outputs from three wires. A bit goes in with every rising edge of SHCP, and all
 * eight reach the outputs together when STCP rises. The last one comes out at Q7S for the next chip.
 *
 * After power-up both registers hold anything. Here it is a pattern that is hard to overlook, so
 * that a device that relies on zeros is found out; OE or MR and STCP have to keep the outputs quiet.
 *
 * Left out: what the changes inside take from the supply, and set-up and hold times except that of
 * STCP: if both clocks rise together, the outputs get what was there before. */
#include "hc_time.h"

#define AFTER_POWER_UP 0xA5

static const int outputs[8] = {PIN_Q0, PIN_Q1, PIN_Q2, PIN_Q3, PIN_Q4, PIN_Q5, PIN_Q6, PIN_Q7};

typedef struct shift_register {
    nh_time shift_rose, store_rose;                  /* NH_NEVER: not yet */
    nh_time serial_due, parallel_due, enable_due;    /* NH_NEVER: nothing is on its way */
    uint8_t bits, before, stored;                    /* `before` the last edge of SHCP */
    uint8_t shown;                                   /* at the outputs, if they are on */
    bool on, coming_on, serial, coming_serial, told; /* `serial` is the level of Q7S */
} shift_register;

static void show(nh_part *p, const shift_register *s) {
    for (int i = 0; i < 8; i++)
        nh_drive(p, outputs[i], !s->on ? NH_Z : s->shown >> i & 1 ? NH_HIGH : NH_LOW);
}

static void ask(nh_part *p, const shift_register *s) {
    nh_time next = s->serial_due < s->parallel_due ? s->serial_due : s->parallel_due;
    nh_wake_at(p, next < s->enable_due ? next : s->enable_due);
}

static void power(nh_part *p, void *state, bool on) {
    shift_register *s = state;
    if (!on)
        return;
    s->shift_rose = s->store_rose = s->serial_due = s->parallel_due = s->enable_due = NH_NEVER;
    s->bits = s->before = nh_level(p, PIN_MR) ? AFTER_POWER_UP : 0;
    s->stored = s->shown = AFTER_POWER_UP;
    s->on = s->coming_on = !nh_level(p, PIN_OE);
    s->serial = s->coming_serial = s->bits >> 7;
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET));
    nh_drive(p, PIN_Q7S, s->serial ? NH_HIGH : NH_LOW);
    show(p, s);
}

static void wake(nh_part *p, void *state) {
    shift_register *s = state;
    nh_time now = nh_now(p);
    if (s->serial_due <= now) {
        s->serial_due = NH_NEVER;
        s->serial = s->coming_serial;
        nh_drive(p, PIN_Q7S, s->serial ? NH_HIGH : NH_LOW);
    }
    if (s->parallel_due <= now || s->enable_due <= now) {
        if (s->parallel_due <= now) {
            s->parallel_due = NH_NEVER;
            s->shown = s->stored;
        }
        if (s->enable_due <= now) {
            s->enable_due = NH_NEVER;
            s->on = s->coming_on;
        }
        show(p, s);
    }
    ask(p, s);
}

static void set_serial(nh_part *p, shift_register *s, nh_time delay) {
    bool now = s->bits >> 7;
    if (now == s->coming_serial)
        return;
    s->coming_serial = now;
    s->serial_due = nh_now(p) + delay;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    shift_register *s = state;
    nh_time now = nh_now(p);
    if (pin == PIN_SHCP && high) {
        if (s->shift_rose != NH_NEVER)
            hc_check_clock(p, "SHCP", now - s->shift_rose, &s->told);
        s->shift_rose = now;
        s->before = s->bits;
        if (nh_level(p, PIN_MR)) {
            s->bits = (uint8_t)(s->bits << 1 | nh_level(p, PIN_DS));
            set_serial(p, s, hc_time(p, PARAM_SERIAL_4V5, PARAM_SERIAL_2V));
        }
    } else if (pin == PIN_STCP && high) {
        if (s->store_rose != NH_NEVER)
            hc_check_clock(p, "STCP", now - s->store_rose, &s->told);
        s->store_rose = now;
        s->stored = s->shift_rose == now ? s->before : s->bits;
        s->parallel_due = now + hc_time(p, PARAM_PARALLEL_4V5, PARAM_PARALLEL_2V);
    } else if (pin == PIN_MR && !high) {
        s->bits = s->before = 0;
        set_serial(p, s, hc_time(p, PARAM_CLEAR_4V5, PARAM_CLEAR_2V));
    } else if (pin == PIN_OE) {
        s->coming_on = !high;
        s->enable_due = s->coming_on == s->on ? NH_NEVER
                        : high                ? now + hc_time(p, PARAM_OFF_4V5, PARAM_OFF_2V)
                                              : now + hc_time(p, PARAM_ON_4V5, PARAM_ON_2V);
    }
    ask(p, s);
}

const nh_model shift_out = {
    .name = "shift_out",
    .state_size = sizeof(shift_register),
    .power = power,
    .wake = wake,
    .edge = edge,
};
