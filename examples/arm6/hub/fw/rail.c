#include "rail.h"

enum {
    /* So far the voltage behind the switch has to fall. A transistor that died with a short leaves it at the supply, or
     * one diode lower where only the first of the two did. */
    FALLS_MV = 3000,
    /* Less is no supply: the converters stand still. */
    SUPPLY_MV = 9000,
    /* Joints at rest empty their capacitors by 3 V within 0.1 s. Longer than an arm needs that still falls and feeds
     * them. */
    STUCK_TICKS = 1500,
    /* 8 ms take the capacitors. */
    UP_TICKS = 50,
    BLIND_TICKS = 100,
};

static void enter(rail *r, rail_state state) {
    r->state = state;
    r->since = 0;
    r->fell = false;
}

static bool is_up(const rail_sight *see) {
    return see->out_mv > see->in_mv - FALLS_MV;
}

bool rail_tick(rail *r, const rail_sight *see) {
    r->since++;
    switch (r->state) {
    case RAIL_BLIND:
    case RAIL_STUCK:
    case RAIL_OPEN:
        if (!see->known) {
            if (r->state != RAIL_BLIND && r->since >= BLIND_TICKS)
                enter(r, RAIL_BLIND);
            break;
        }
        if (r->state == RAIL_BLIND)
            enter(r, RAIL_OPEN);
        if (see->in_mv < SUPPLY_MV)
            r->since = 0;
        else if (!is_up(see))
            r->fell = true;
        if (r->fell) {
            if (r->state == RAIL_STUCK)
                enter(r, RAIL_OPEN);
            else if (see->chain && see->in_mv >= SUPPLY_MV)
                enter(r, RAIL_CLOSING);
        } else if (r->state == RAIL_OPEN && r->since >= STUCK_TICKS) {
            enter(r, RAIL_STUCK);
        }
        break;
    case RAIL_CLOSING:
    case RAIL_CLOSED:
        if (!see->chain)
            enter(r, RAIL_OPEN);
        else if (see->tripped)
            enter(r, RAIL_SHORTED);
        else if (r->state == RAIL_CLOSING && r->since >= UP_TICKS)
            /* It holds the voltage down without the 8 A that open the switch: a short all the same. */
            enter(r, see->known && !is_up(see) ? RAIL_SHORTED : RAIL_CLOSED);
        break;
    case RAIL_SHORTED:
        break;
    }
    return r->state == RAIL_CLOSING || r->state == RAIL_CLOSED;
}

bool rail_is_up(const rail *r) {
    return r->state == RAIL_CLOSED;
}

void rail_clear(rail *r) {
    if (r->state == RAIL_SHORTED)
        enter(r, RAIL_OPEN);
}
