/* A light that moves a switch across an isolation. The part has the pins A, K, S1 and S2, a resistor `light` in front
 * of its light and a switch `contact`
 * with a resistor `lead` behind it from S1 to S2, over which its current shows, and the params
 *
 *   light-on light-off    amperes at which the slowest piece has surely moved, and at which every one has surely gone
 * back light-reverse         volts that the light bears backwards on-time off-time      the longest from light to
 * moved, and from dark to back rests-closed          1 if it is closed without light bears                 volts across
 * the open switch carries carries-less  amperes that it carries for good up to 25 C, and by how much less with each
 * degree more carries-once          amperes for a moment
 */
#include "nh_model.h"
#include <math.h>

/* The light is looked at so often. */
#define LOOK (20 * NH_US)
/* Looks over which the current that lasts is the mean: 20 ms. */
#define LASTS 1000

typedef struct photorelay {
    bool lit, moved; /* whether there is light, whether the switch has followed */
    bool told;
    nh_time since;
    double heats; /* mean of the square of the current */
} photorelay;

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * (double)NH_S);
}

static void put(nh_part *p, photorelay *s, bool moved) {
    s->moved = moved;
    nh_tune(p, ELEM_CONTACT_CLOSED, moved != (nh_param(p, PARAM_RESTS_CLOSED) > 0));
}

static void judge(nh_part *p, photorelay *s) {
    double back = nh_volts(p, PIN_K) - nh_volts(p, PIN_A), across = fabs(nh_volts(p, PIN_S1) - nh_volts(p, PIN_S2));
    double amps = fabs(nh_amps(p, ELEMENT_LEAD));
    s->heats += (amps * amps - s->heats) / LASTS;
    double may = nh_param(p, PARAM_CARRIES) - nh_param(p, PARAM_CARRIES_LESS) * fmax(nh_ambient(p) - 25, 0.0);
    if (s->told)
        return;
    s->told = true;
    if (back > nh_param(p, PARAM_LIGHT_REVERSE))
        nh_fault(p, "%.1f V backwards at the light, it bears %.3g V", back, nh_param(p, PARAM_LIGHT_REVERSE));
    else if (across > nh_param(p, PARAM_BEARS))
        nh_fault(p, "%.1f V across the switch, it bears %.3g V", across, nh_param(p, PARAM_BEARS));
    else if (amps > nh_param(p, PARAM_CARRIES_ONCE))
        nh_fault(p, "%.2f A through the switch, it bears %.3g A for a moment", amps, nh_param(p, PARAM_CARRIES_ONCE));
    else if (s->heats > may * may)
        nh_fault(p, "%.2f A through the switch for good, at %.0f C it carries %.3g A", sqrt(s->heats), nh_ambient(p),
                 may);
    else
        s->told = false;
}

static void wake(nh_part *p, void *state) {
    photorelay *s = state;
    double light = nh_amps(p, ELEMENT_LIGHT);
    /* Before the switch moves: afterwards its new resistance would stand beside the old voltage. */
    judge(p, s);
    /* Between both currents nobody knows; it stays as it was. */
    bool lit = s->lit ? light > nh_param(p, PARAM_LIGHT_OFF) : light >= nh_param(p, PARAM_LIGHT_ON);
    if (lit != s->lit) {
        s->lit = lit;
        s->since = nh_now(p);
    }
    if (s->moved != s->lit && nh_now(p) - s->since >= ticks(nh_param(p, s->lit ? PARAM_ON_TIME : PARAM_OFF_TIME)))
        put(p, s, s->lit);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    put(p, state, false);
    nh_wake_at(p, nh_now(p) + LOOK);
}

const nh_model photorelay_model = {
    .name = "photorelay",
    .state_size = sizeof(photorelay),
    .power = power,
    .wake = wake,
};
