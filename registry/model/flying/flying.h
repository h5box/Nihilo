/* flying.h - for chips with a charge pump: whether there is a capacitor between the two pins it swings.
 *
 * Without that capacitor, or with its ends joined, a pump lifts nothing. When the chip comes on, the model lifts one
 * of the two pins by a volt and looks at the other, which 2.2 kohm hold at ground: a capacitor takes it along and
 * lets it fall again, nothing leaves it where it was, and a piece of wire holds it up. The part has for that
 *
 *     supply lift CPH GND volts 0V ohms 10ohm
 *     resistor hold CPL GND ohms 2.2kohm
 *
 * and its model
 *
 *     flying_begin(p, &s->flying, ELEM_LIFT_VOLTS)                       when it comes on
 *     next = earlier(next, flying_look(p, &s->flying, ELEM_LIFT_VOLTS, PIN_CPL, "CPH and CPL"))
 *                                                                        whenever the model runs
 *     if (s->flying.good) ..                                             may the pump work?
 *     flying_end(p, &s->flying, ELEM_LIFT_VOLTS)                         when it goes off
 *
 * 3 nF to 3 uF count as a capacitor. Left out: how much the pump gives with a small one, and one that fails after
 * the look. What a real pump swings, tens of volts at some hundred kilohertz, does not show at the two pins. */
#ifndef FLYING_H
#define FLYING_H

#include "nh_model.h"

#define FLYING_LIFT 1.0 /* V */
#define FLYING_TAKEN (4 * NH_US)
#define FLYING_FALLEN (200 * NH_US)
#define FLYING_LEAST 0.5 /* of the lift; 3 nF leave that after 4 us */
#define FLYING_MOST 0.97 /* and 3 uF that after 200 us; a wire leaves 0.995 */

typedef struct flying {
    enum { FLYING_IDLE, FLYING_LIFTED, FLYING_TOOK, FLYING_DONE } at;
    nh_time next;
    bool good;
} flying;

static inline void flying_begin(nh_part *p, flying *f, int lift) {
    *f = (flying){.at = FLYING_LIFTED, .next = nh_now(p) + FLYING_TAKEN};
    nh_tune(p, lift, FLYING_LIFT);
}

/* It goes to sleep. */
static inline void flying_end(nh_part *p, flying *f, int lift) {
    *f = (flying){.at = FLYING_IDLE};
    nh_tune(p, lift, 0);
}

static inline nh_time flying_look(nh_part *p, flying *f, int lift, int other, const char *pins) {
    if (f->at == FLYING_IDLE || f->at == FLYING_DONE)
        return NH_NEVER;
    if (nh_now(p) < f->next)
        return f->next;
    double share = nh_volts(p, other) / FLYING_LIFT;
    if (f->at == FLYING_LIFTED && share >= FLYING_LEAST) {
        f->at = FLYING_TOOK;
        f->next += FLYING_FALLEN - FLYING_TAKEN;
        return f->next;
    }
    f->good = f->at == FLYING_TOOK && share <= FLYING_MOST;
    if (!f->good)
        nh_fault(p, "%s %s: its charge pump lifts nothing",
                 f->at == FLYING_TOOK ? "a wire joins" : "no capacitor lies between", pins);
    f->at = FLYING_DONE;
    nh_tune(p, lift, 0);
    return NH_NEVER;
}

#endif
