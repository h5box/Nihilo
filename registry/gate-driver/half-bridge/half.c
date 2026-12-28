/* Outputs that charge and discharge gates. The two switches of each output are elements of the
 * part's circuit; this closes them when the inputs, the delays and the supplies say so.
 *
 * A pulse that is shorter than the delay it has to pass does not reach the output. Without a supply
 * an output is held low as firmly as with one. */
enum { LEGS_COUNT = sizeof LEGS / sizeof *LEGS };
#define NEXT_LOOK (50 * NH_US)

typedef struct output {
    bool asked, is, weak; /* weak: turned off for want of supply, until the next pulse */
    nh_time due, fell;
} output;

typedef struct drivers {
    output of[LEGS_COUNT][SIDES];
    bool powered, told;
    double dead;
} drivers;

static nh_time ns(double value) {
    return (nh_time)(value * (double)NH_NS);
}

static void put(nh_part *p, const leg *l, int side, bool high) {
    nh_tune(p, l->up[side], high);
    nh_tune(p, l->down[side], !high);
}

static void ask(nh_part *p, const leg *l, bool to[SIDES]) {
#ifdef SINGLE
    bool in = nh_level(p, l->in[0]), on = nh_level(p, l->in[1]);
    to[0] = in && on;
    to[1] = !in && on;
#else
    to[0] = nh_level(p, l->in[0]);
    to[1] = nh_level(p, l->in[1]);
#ifdef INVERTS
    to[1] ^= nh_level(p, INVERTS);
#endif
#ifdef LOWER_TURNED
    to[1] ^= LOWER_TURNED;
#endif
#ifdef ENABLES
    static const int PINS[SIDES] = {ENABLES};
    to[0] = to[0] && nh_level(p, PINS[0]);
    to[1] = to[1] && nh_level(p, PINS[1]);
#endif
    if (TIMING.locks && to[0] && to[1])
        to[0] = to[1] = false;
#endif
}

static void go_on(nh_part *p, drivers *s) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (!s->powered)
        return;
#ifdef DEAD
    s->dead = DEAD(p, &s->told);
#endif
    for (int i = 0; i < LEGS_COUNT; i++) {
        const leg *l = &LEGS[i];
        output *of = s->of[i];
        bool to[SIDES];
        ask(p, l, to);
        for (int side = 0; side < SIDES; side++) {
            output *o = &of[side];
            if (o->asked != to[side]) {
                o->asked = to[side];
                o->weak = false;
                o->due = now + ns(o->asked ? TIMING.on[side] : TIMING.off[side]);
            }
        }
        /* What goes low does so first: the other one waits for it. */
        for (int side = 0; side < SIDES; side++) {
            output *o = &of[side];
            if (o->is && !o->asked && now >= o->due) {
                o->is = false;
                o->fell = now;
                put(p, l, side, false);
            }
        }
        double floating = l->boot == GROUNDED ? 0 : nh_volts(p, l->boot) - nh_volts(p, l->source);
        if (TIMING.most > 0 && floating > TIMING.most * 1.02 && !s->told) {
            s->told = true;
            nh_fault(p, "%.1f V between the pins of a floating supply destroy it: it bears %.1f V", floating,
                     TIMING.most);
        }
        for (int side = 0; side < SIDES; side++) {
            output *o = &of[side], *other = &of[!side];
            if (!o->is && o->asked && !o->weak) {
                nh_time from = o->due;
                if (s->dead > 0 && other->is)
                    from = other->due > from ? other->due : from;
                if (s->dead > 0 && other->fell && other->fell + ns(s->dead) > from)
                    from = other->fell + ns(s->dead);
                if (now < from || (s->dead > 0 && other->is)) {
                    next = from < next ? from : next;
                } else if (side == 0 && floating < TIMING.boot_on) {
                    o->weak = true;
                } else {
                    o->is = true;
                    put(p, l, side, true);
                }
            } else if (o->is && !o->asked) {
                next = o->due < next ? o->due : next;
            }
            if (side == 0 && o->is && l->boot != GROUNDED) {
                if (floating < TIMING.boot_off) {
                    o->is = false;
                    o->weak = true;
                    o->fell = now;
                    put(p, l, side, false);
                } else if (now + NEXT_LOOK < next) {
                    next = now + NEXT_LOOK;
                }
            }
        }
    }
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    drivers *s = state;
    *s = (drivers){.powered = on, .dead = TIMING.dead};
    for (int i = 0; i < LEGS_COUNT; i++)
        for (int side = 0; side < SIDES; side++)
            put(p, &LEGS[i], side, false);
    if (!on)
        return;
    nh_load(p, SUPPLY, STANDBY);
#ifdef ENABLES
    static const int PINS[SIDES] = {ENABLES};
    nh_pull(p, PINS[0], NH_HIGH);
    nh_pull(p, PINS[1], NH_HIGH);
#endif
#ifdef LOWER_TURNED
    if (LOWER_TURNED)
        for (int i = 0; i < LEGS_COUNT; i++)
            nh_pull(p, LEGS[i].in[1], NH_HIGH);
#endif
#ifdef INVERTS
    if (nh_level(p, INVERTS))
        for (int i = 0; i < LEGS_COUNT; i++)
            nh_pull(p, LEGS[i].in[1], NH_HIGH);
#endif
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model half_model = {
    .name = "gate-driver", .state_size = sizeof(drivers), .power = power, .wake = wake, .edge = edge};
