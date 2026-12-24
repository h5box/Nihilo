/* 74HC165: eight inputs read over three wires. While PL is low the register follows D0 to D7;
 * after that every rising edge of the clock moves it on by one, D7 comes first. CP and CE are the
 * two inputs of an OR gate: whichever is high stops the other, and CE that rises while CP is low is
 * a clock, too.
 *
 * Left out: what the changes inside take from the supply, and set-up and hold times. */
#include "hc_time.h"

#define Q7_TRUE PIN_Q7
#define Q7_COMPLEMENT PIN_Q7_ /* `Q7#` */

static const int inputs[8] = {PIN_D0, PIN_D1, PIN_D2, PIN_D3, PIN_D4, PIN_D5, PIN_D6, PIN_D7};

/* After power-up the register holds anything. */
#define AFTER_POWER_UP 0xA5

typedef struct shift_register {
    nh_time rose, due; /* NH_NEVER: not yet, nothing on its way */
    uint8_t bits;
    bool clock, shown, coming, told;
} shift_register;

static uint8_t outside(nh_part *p) {
    uint8_t bits = 0;
    for (int i = 0; i < 8; i++)
        bits |= (uint8_t)(nh_level(p, inputs[i]) << i);
    return bits;
}

static void show(nh_part *p, const shift_register *s) {
    nh_drive(p, Q7_TRUE, s->shown ? NH_HIGH : NH_LOW);
    nh_drive(p, Q7_COMPLEMENT, s->shown ? NH_LOW : NH_HIGH);
}

static void power(nh_part *p, void *state, bool on) {
    shift_register *s = state;
    if (!on)
        return;
    s->rose = s->due = NH_NEVER;
    s->clock = nh_level(p, PIN_CP) || nh_level(p, PIN_CE);
    s->bits = nh_level(p, PIN_PL) ? AFTER_POWER_UP : outside(p);
    s->shown = s->coming = s->bits >> 7;
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET));
    show(p, s);
}

static void wake(nh_part *p, void *state) {
    shift_register *s = state;
    s->due = NH_NEVER;
    s->shown = s->coming;
    show(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    shift_register *s = state;
    bool rises = false, load = !nh_level(p, PIN_PL);
    (void)high;
    if (pin == PIN_CP || pin == PIN_CE) {
        bool clock = nh_level(p, PIN_CP) || nh_level(p, PIN_CE);
        rises = clock && !s->clock;
        s->clock = clock;
    }
    if (rises) {
        if (s->rose != NH_NEVER)
            hc_check_clock(p, "the clock", nh_now(p) - s->rose, &s->told);
        s->rose = nh_now(p);
    }
    if (load)
        s->bits = outside(p);
    else if (rises)
        s->bits = (uint8_t)(s->bits << 1 | nh_level(p, PIN_DS));
    bool now = s->bits >> 7;
    if (now == s->coming)
        return;
    s->coming = now;
    s->due = now == s->shown ? NH_NEVER
                             : nh_now(p) + (pin == PIN_PL   ? hc_time(p, PARAM_LOAD_4V5, PARAM_LOAD_2V)
                                            : pin == PIN_D7 ? hc_time(p, PARAM_FOLLOW_4V5, PARAM_FOLLOW_2V)
                                                            : hc_time(p, PARAM_SHIFT_4V5, PARAM_SHIFT_2V));
    nh_wake_at(p, s->due);
}

const nh_model shift_in = {
    .name = "shift_in",
    .state_size = sizeof(shift_register),
    .power = power,
    .wake = wake,
    .edge = edge,
};
