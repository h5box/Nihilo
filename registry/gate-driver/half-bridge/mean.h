/* The mean of the pulses of one half bridge, see nh_half_bridge(). half.c says when an output is to go up or down, and
 * this follows it: once some periods were alike it takes both gates low in the middle of a pulse, and tells the circuit
 * the widths from then on. As soon as the pulses are not those of the mean any more, both outputs are again what half.c
 * wants of them. */

/* So many periods alike make a leg one whose mean says all. */
#define ALIKE 3
/* What two times may differ and be the same. */
#define SAME (2 * NH_NS)
/* How long the mean is not tried again after it has ended, and how long at most if it ends again and again. */
#define MEAN_PAUSE NH_MS
#define LONGEST_PAUSE (50 * NH_MS)
/* How often the gates are looked at while they empty themselves, and with how much through the driver they are empty,
 * A. */
#define EMPTIES (20 * NH_NS)
#define EMPTY_AMPS 1e-3
/* So long before the middle of the lower one firmware begins to measure, an estimate: what is made up for is over by
 * then. */
#define BEFORE_LOW (2 * NH_US)
/* V: supplies of the gates that move by less are the same. */
#define GATE_STEP 0.05
/* A: and what the gates take. */
#define FEED_STEP 1e-4

typedef struct mean {
    nh_time rose, fell, low_rose, low_fell; /* the last edges of both outputs as they are wanted */
    nh_time gaps[2];                        /* between them: before the upper one goes up, and after it has gone down */
    nh_time apart, low_apart;               /* the last two times it rose, the last two middles of the lower one */
    nh_time low_middle, seen_middle;        /* the last ones as they were seen */
    nh_time middle, period;                 /* of a pulse whose halves are alike; from one to the next */
    uint8_t steady;                         /* so many periods were alike */
    bool turn;                              /* which middle the period is taken from next */
    bool pausing;                           /* both gates empty themselves, because the mean is to begin */
    bool runs;                              /* the circuit takes the mean over a period */
    nh_time next;                           /* it begins, or a new period does */
    nh_time not_before;                     /* it is not tried again */
    nh_time started, pause;
    /* Since when the period counts, the integral up to `summed` of the width told, in ps^2, that width, and the one of
     * the next period. */
    nh_time began, summed, shown, width;
    double given;
    double had; /* ps for which the upper one was wanted since then */
    /* ps that the coil has not had of the upper one, or had too much, when a mean ended in the middle of a period. The
     * edges make up for it: both of one gap come later by as much of it as there is room for. */
    double owes;
    nh_time lag;         /* of the gap that has begun */
    nh_time due[SIDES];  /* when an output changes that has been wanted to since, or 0 */
    bool high_on, risen; /* the upper one is wanted, and has begun to be since the period began */
    nh_half how;
    double amps[SIDES]; /* what is drawn for the gates */
} mean;

static nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}

static bool is_alike(nh_time a, nh_time b) {
    return (a < b ? b - a : a - b) <= SAME;
}

static double floating_volts(nh_part *p, const leg *l) {
    return nh_volts(p, l->boot) - nh_volts(p, l->source);
}

static bool is_empty(nh_part *p, const leg *l, int side) {
    return fabs(nh_amps(p, l->holds[side])) < EMPTY_AMPS;
}

/* Tells the circuit of pulses of this width. It begins only if the circuit takes the mean. */
static bool tell(nh_part *p, const leg *l, mean *m, nh_time width) {
    nh_time both = m->gaps[0] + m->gaps[1];
    if (width == 0 || width + both >= m->period)
        return false;
    double period = (double)m->period;
    nh_half how = {.hertz = 1e12 / period, .on = {(double)width / period}};
    how.on[1] = 1 - how.on[0] - (double)both / period;
    how.volts[0] = floating_volts(p, l);
    how.volts[1] = nh_volts(p, SUPPLY);
    for (int side = 0; side < SIDES; side++) {
        double off = how.volts[side] - m->how.volts[side];
        if (m->runs && off < GATE_STEP && off > -GATE_STEP)
            how.volts[side] = m->how.volts[side];
        how.up_ohms[side] = nh_given(p, l->up_ohms[side]);
        how.down_ohms[side] = nh_given(p, l->down_ohms[side]);
    }
    if (!nh_half_bridge(p, l->out[0], l->out[1], &how))
        return false;
    m->how = how;
    return true;
}

/* What the gates take with every pulse comes out of the supply of each. */
static void feed(nh_part *p, const leg *l, mean *m) {
    nh_half_now now = {0};
    if (m->runs)
        nh_half_bridge_now(p, l->out[0], &now);
    double upper = m->runs ? now.coulombs[0] * m->how.hertz : 0, lower = m->runs ? now.coulombs[1] * m->how.hertz : 0;
    if (!m->runs || fabs(upper - m->amps[0]) > FEED_STEP) {
        m->amps[0] = upper;
        nh_lean(p, l->takes, upper);
    }
    if (!m->runs || fabs(lower - m->amps[1]) > FEED_STEP)
        m->amps[1] = lower;
}

static void sum_up(mean *m, nh_time now) {
    m->given += (double)m->shown * (double)(now - m->summed);
    m->had += m->high_on ? (double)(now - m->summed) : 0;
    m->summed = now;
}

/* From now on every edge counts again. Both gates are low, as they are in between. */
static void end_mean(nh_part *p, const leg *l, mean *m) {
    m->next = NH_NEVER;
    m->pausing = false;
    if (!m->runs)
        return;
    m->runs = false;
    m->steady = 0;
    nh_half_bridge(p, l->out[0], l->out[1], &(nh_half){0});
    feed(p, l, m);
}

static void break_off(nh_part *p, const leg *l, mean *m) {
    nh_time now = nh_now(p);
    sum_up(m, now);
    m->owes = m->had - m->given / (double)m->period;
    end_mean(p, l, m);
    /* Widths that jump about are not worth a mean. */
    m->pause = m->pause && now - m->started < 10 * m->pause ? 2 * m->pause : MEAN_PAUSE;
    m->pause = sooner(m->pause, LONGEST_PAUSE);
    m->not_before = now + m->pause;
}

/* From the middle of the lower one on, or from where the mean begins. */
static void count_anew(mean *m, nh_time now, nh_time width) {
    m->began = m->summed = now;
    m->given = m->had = 0;
    m->risen = false;
    m->shown = width;
}

/* What the ripple adds is zero in the middle of the lower one; a new period begins just before. */
static nh_time look_before_low(const mean *m) {
    return m->middle + m->period / 2 - m->period / 100;
}

/* An edge says how wide the pulse of this period is when part of the period is over, and the width before stood for
 * that part. The rest of the period makes up for it: in the middle of the lower one the coil has had its volts for as
 * long as from the pulse itself. */
static bool tell_late(nh_part *p, const leg *l, mean *m, nh_time width) {
    nh_time now = nh_now(p), end = look_before_low(m), late = width;
    sum_up(m, now);
    double owed = (double)width * (double)(now - m->began) - m->given;
    if (owed != 0 && end > now) {
        double all = (double)width + owed / (double)(end - now);
        late = all > 0 ? (nh_time)all : 0;
    }
    m->shown = late;
    return tell(p, l, m, late);
}

/* An output is to go up or down. A timer takes new widths in the middle of the lower one, in that of the upper one or
 * at an edge, and what keeps its place tells which. So each edge tells the half of a pulse that it ends. */
static void follow(nh_part *p, const leg *l, mean *m, int side, bool up) {
    nh_time now = nh_now(p), width;
    if (side == 1) {
        *(up ? &m->low_rose : &m->low_fell) = now;
        if (up)
            m->gaps[1] = m->low_rose > m->fell ? now - m->fell : 0;
        return;
    }
    if (m->runs)
        sum_up(m, now);
    m->risen |= up;
    m->high_on = up;
    if (up) {
        nh_time low = m->fell + (now - m->fell) / 2, before = m->fell - m->rose;
        m->apart = now - m->rose;
        m->low_apart = low - m->low_middle;
        m->low_middle = low;
        m->rose = now;
        m->gaps[0] = m->low_fell > m->fell ? now - m->low_fell : 0;
        m->middle += m->period;
        if (is_alike(m->low_apart, m->period))
            m->middle = low + m->period / 2;
        else if (is_alike(m->apart, m->period))
            m->middle = now + before / 2;
        if (m->steady < ALIKE)
            return;
        width = m->middle > now ? 2 * (m->middle - now) : 0;
        if (m->runs && !tell_late(p, l, m, width))
            break_off(p, l, m);
        else if (!m->runs && now >= m->not_before && fabs(m->owes) < SAME)
            m->next = now + width / 2;
        return;
    }
    width = now - m->rose;
    nh_time middle = m->rose + width / 2, apart = middle - m->seen_middle;
    nh_time off = middle > m->middle ? middle - m->middle : m->middle - middle;
    bool centred = is_alike(apart, m->period), low = is_alike(m->low_apart, m->period);
    bool edge = !centred && !low && is_alike(m->apart, m->period), alike = centred || low || edge;
    m->seen_middle = middle;
    m->fell = now;
    if (centred || edge)
        m->middle = middle;
    else if (m->middle < now && off < m->period / 32)
        width = 2 * (now - m->middle);
    else
        alike = false;
    if (!alike) {
        if (m->runs)
            break_off(p, l, m);
        /* Whichever of the two it is that keeps its place. */
        m->period = m->turn ? apart : m->low_apart;
        m->turn = !m->turn;
        m->middle = middle;
    }
    m->steady = alike ? (uint8_t)(m->steady + (m->steady < ALIKE)) : 0;
    if (m->runs && !tell_late(p, l, m, now - m->rose))
        break_off(p, l, m);
    if (m->runs) {
        m->next = look_before_low(m);
        /* From the next period on. In this one a width that came in the middle of the pulse has done half. */
        m->width = width;
    }
}

/* How much later than it is wanted to an output changes. */
static nh_time lag_of(mean *m, int side, bool up) {
    if (up) /* the second edge of a gap */
        return m->lag;
    nh_time width = m->fell - m->rose, taken = side ? width / 4 : width / 2 + m->gaps[1] + BEFORE_LOW;
    nh_time all = side ? width : m->period / 2;
    double room = all > taken ? (double)(all - taken) : 0, owes = side ? -m->owes : m->owes;
    double lag = owes < SAME ? 0 : owes < room ? owes : room;
    m->owes -= side ? -lag : lag;
    m->lag = (nh_time)lag;
    return m->lag;
}

/* When it is plain without an edge that the mean gives something else than the pulse, or NH_NEVER: the upper one has
 * been on for so long behind the middle that the two halves are not alike, or it is off for so long that even a pulse
 * that began now would be less than what the mean has given. That is also how it ends when there are no more pulses. */
static nh_time ends_by(const mean *m) {
    if (!m->runs)
        return NH_NEVER;
    if (m->high_on)
        return m->middle > m->rose ? 2 * m->middle - m->rose + m->period / 16 : m->rose + 2 * m->period;
    nh_time next = m->middle + m->period; /* `middle` is that of the last pulse until this one begins */
    if (m->risen || next <= m->began)
        return m->middle + 2 * m->period;
    return m->began + 2 * m->period * (next - m->began) / (2 * m->period + m->shown) + SAME;
}

/* In the middle of a pulse the current is its mean. The transistors have to be off before the circuit takes the mean,
 * so both are switched off there, and it begins when their gates are empty. */
static void begin_mean(nh_part *p, const leg *l, mean *m) {
    if (!m->pausing) {
        /* Asks at first, with what changes nothing, whether anybody could take a mean. */
        if (!m->high_on || !nh_half_bridge(p, l->out[0], l->out[1], &(nh_half){0}))
            return;
        nh_tune(p, l->up[0], 0);
        nh_tune(p, l->down[0], 1);
        m->pausing = true;
        m->next = nh_now(p) + EMPTIES;
        return;
    }
    if (!is_empty(p, l, 0) || !is_empty(p, l, 1)) {
        m->next = nh_now(p) + EMPTIES;
        return;
    }
    m->pausing = false;
    nh_time width = 2 * (m->middle - m->rose);
    if (!tell(p, l, m, width)) {
        m->not_before = nh_now(p) + MEAN_PAUSE;
        return;
    }
    m->runs = true;
    m->started = nh_now(p);
    m->width = width;
    count_anew(m, nh_now(p), width);
    feed(p, l, m);
}

/* What is due by now. Returns when something will be. */
static nh_time go_with_mean(nh_part *p, const leg *l, mean *m) {
    nh_time now = nh_now(p);
    if (now >= ends_by(m))
        break_off(p, l, m);
    /* Without pulses nothing can be made up for. */
    if (!m->high_on && now > m->rose + 2 * m->period)
        m->owes = 0;
    if (m->next <= now) {
        m->next = NH_NEVER;
        if (!m->runs) {
            begin_mean(p, l, m);
        } else if (m->shown != m->width && !tell(p, l, m, m->width)) {
            end_mean(p, l, m);
        } else if (!nh_half_bridge(p, l->out[0], l->out[1], &m->how)) {
            m->not_before = now + MEAN_PAUSE;
            end_mean(p, l, m);
        } else {
            count_anew(m, now, m->width);
            feed(p, l, m);
        }
    }
    return sooner(m->next, ends_by(m));
}
