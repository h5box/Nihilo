/* nh_bridges.h - what bridges do on the average of a period, and what motors induce and give their shafts; "Elements"
 * in analog.md has the equations.
 *
 * In common for circuit.c and small.c, which include it where their own `struct nh_circuit` and the ways to its state
 * are known: param_at(), card_of(), pair_of(), motor_of(), seconds() and fail(). */
#ifndef NH_BRIDGES_H
#define NH_BRIDGES_H

/* Lowest forward voltage of the diodes in a bridge, V. */
#define LEAST_VF 0.1
#define ROOT3_HALF 0.8660254037844386
/* A contact of silver that opens draws an arc if it carries more than this, and the arc goes out when less is left; it
 * begins with these volts (R. Holm, Electric Contacts, 4th edition: 0.4 A and 12 V). The wider the gap, the more volts:
 * the package says how many when the contact is open, which it is taken to be after a millisecond, an estimate. */
#define ARC_AMPS 0.4
#define ARC_VOLTS 12
#define ARC_SECONDS 1e-3
/* s: so long the voltage may take to get that far, as a capacitor beside the contact makes it; later the gap is too
 * wide for an arc to begin. An estimate. */
#define ARC_LIGHTS 1e-6
/* V: by so much a voltage behind a coil may jump, such as what a motor induces, without anybody seeing it at once. */
#define SLIGHT_JUMP 0.01

static bool is_number(double x) {
    return x - x == 0;
}

/* Ohms of the low side of a converter below which the diode on the board stands, whose own they are, and the least
 * share of a period for which that one is taken to conduct. */
#define FOOT_OHMS 1e-3
#define LEAST_SHARE 1e-3
/* A of a diode that leads both ways. */
#define WIRE_LEAKS 1e4

/* Parameters of a bridge in the order of ElementKind::params(). */
enum { LEG_DUTY, LEG_HERTZ, LEG_OHMS_HIGH, LEG_OHMS_LOW, LEG_VOLTS, LEG_DEAD, LEG_ON };

/* V of a node, or A of a coil. */
static double value_at(const nh_circuit *c, int k, int p, nh_time t);
static double coil_amps(const nh_circuit *c, nh_time t, int position) {
    return value_at(c, nh_design.cluster_of[position], position, t);
}

static double leg_duty(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return smaller(larger(param_at(c, e->param + LEG_DUTY, t), 0), 1);
}

/* The element whose parameters it has: itself, but for what stands for another one. */
static int owner_of(int element) {
    const nh_element_def *e = &nh_design.element[element];
    return e->kind == NH_DIODE && e->stands >= 0 ? e->like : element;
}

/* A diode below the low side of a converter, which stands for one on the board, is given the mean of the current: what
 * that one carries while the switch is open, and nothing else. With an area as much smaller it drops the volts of the
 * whole current, and the product is its heat. Its charge is on the board already. While the converter rests nothing
 * flows below the low side, and a wire holds that on ground: between two diodes that block it would lie anywhere. */
static void stand_below(const nh_circuit *c, const nh_element_def *e, nh_time t, bool averaged, double *p) {
    const nh_element_def *leg = &nh_design.element[e->stands];
    if (param_at(c, leg->param + LEG_ON, t) < 0.5) {
        p[0] = WIRE_LEAKS;
        p[1] = 1;
        p[2] = FOOT_OHMS;
        p[6] = 0;
    } else if (averaged) {
        double share = larger(1 - leg_duty(c, leg, t), LEAST_SHARE);
        p[0] *= share;
        p[2] = at_least(p[2], LEAST_OHMS) / share;
    }
    p[3] = p[4] = 0;
}

/* Those whose constants change with this element. */
static int first_below(const nh_element_def *e) {
    return e->kind == NH_BRIDGE ? e->stands : e->kind == NH_DIODE && e->stands < 0 ? e->like : -1;
}
static int next_below(const nh_element_def *e, int i) {
    return e->kind == NH_BRIDGE ? nh_design.element[i].mate : -1;
}

/* The share of a period in whose middle the high side of an averaged bridge closes, with half of
 * the time for which neither does; -1 if it is off. */
static double centre_of(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    if (e->pair < 0)
        return param_at(c, e->param + LEG_ON, t) < 0.5 ? -1 : leg_duty(c, e, t);
    const nh_half *how = &pair_of(c)[e->pair];
    return how->on[0] + how->on[1] == 0 ? -1 : (1 + how->on[0] - how->on[1]) / 2;
}

static double choke_henries(const nh_circuit *c, const nh_element_def *choke, nh_time t) {
    return at_least(param_at(c, choke->param + (choke->kind == NH_INDUCTOR ? 0 : 1), t), 1e-15);
}

double nh_circuit_henries(const nh_circuit *c, nh_time t, int param) {
    const nh_element_def *e = &nh_design.element[nh_design.param_element[param]];
    if (e->kind != NH_BRIDGE || e->choke < 0 || nh_design.element[e->choke].kind != NH_INDUCTOR)
        return 0;
    return choke_henries(c, &nh_design.element[e->choke], t);
}

/* What the coil or the motor behind some bridges makes of their switching. It is taken as a star
 * whose arms have the voltages of the bridges, which all close their high side around the middle
 * of a period: a coil has two arms, each with half of it, unless it is an arm itself. An arm without a bridge has a
 * constant voltage, one whose bridge is off has no current. The current in an arm is the integral of its voltage less
 * the mean of all, so the bridges take ripple from each other. */
static void find_ripple(const nh_circuit *c, const nh_element_def *e, nh_time t, double duty, double hertz, nh_leg *l) {
    const nh_element_def *choke = &nh_design.element[e->choke];
    bool motor = choke->kind == NH_PMSM;
    double henries = choke_henries(c, choke, t);
    if (!motor && !e->arms)
        henries /= 2;
    int arms = e->arms ? e->arms : motor ? 3 : 2, bridges = 1;
    /* The integral up to the edge of this bridge, in volts and periods, and of the mean. */
    double own = duty * (1 - duty) / 2, all = own, rest = 0;
    for (int i = e->mate; &nh_design.element[i] != e; i = nh_design.element[i].mate) {
        const nh_element_def *other = &nh_design.element[i];
        double with = centre_of(c, other, t);
        if (with < 0) {
            arms--;
            continue;
        }
        all += smaller(with, duty) / 2 - with * duty / 2;
        rest += with > duty ? 1 : with < duty ? 0 : duty;
        bridges++;
    }
    arms = arms < 2 ? 2 : arms;
    rest = (rest + duty * larger(arms - bridges, 0)) / (arms - 1);
    l->swing = larger(own - all / arms, 0) / (henries * at_least(hertz, 1e-3));
    l->slip = l->dead / 2 / at_least(hertz, 1e-3) * (arms - 1) / (arms * henries);
    /* Not to the end: there nothing would limit the slope of the curve. */
    l->rest = smaller(larger(rest, 0.02), 0.98);
}

/* What a bridge does on the average of a period. */
static nh_leg even_leg(const nh_circuit *c, const nh_element_def *e, nh_time t, const double *p) {
    double duty = smaller(larger(p[LEG_DUTY], 0), 1), hertz = larger(p[LEG_HERTZ], 0), gap = p[LEG_DEAD] * hertz;
    nh_leg l = {.even = 1, .high = duty, .low = 1 - duty};
    if (duty > 0 && duty < 1 && gap > 0) {
        l.high = larger(duty - gap, 0);
        l.low = larger(1 - duty - gap, 0);
        l.dead = 1 - l.high - l.low;
    }
    l.ohms = l.high * at_least(p[LEG_OHMS_HIGH], LEAST_OHMS) + l.low * at_least(p[LEG_OHMS_LOW], LEAST_OHMS);
    find_ripple(c, e, t, duty, hertz, &l);
    return l;
}

/* Seconds in which the gate of a transistor gets from one voltage to another, both counted from
 * where its driver takes it: a constant current at first, then one that ends there. */
static double gate_time(double farads, double from, double to, double amps, double ohms) {
    double knee = amps > 0 ? amps * ohms : ALWAYS, time = 0;
    if (from > knee) {
        double until = larger(to, knee);
        time = farads * (from - until) / amps;
        from = until;
    }
    return from > to ? time + farads * at_least(ohms, LEAST_OHMS) * nh_log(from / to) : time;
}
/* And the current with which it is still driven at such a voltage. */
static double gate_amps(double volts, double amps, double ohms) {
    double most = volts / at_least(ohms, LEAST_OHMS);
    return amps > 0 ? smaller(most, amps) : most;
}

/* Of a transistor that is open wide. */
static double channel_ohms(const nh_fet *m, double volts) {
    double over = volts - m->vto;
    return at_least(m->rds + (over > 0 ? 1 / at_least(m->kp * over, 1e-12) : 1e12), LEAST_OHMS);
}

/* Its card has none between the middle and anything else as long as a mean is taken: what they
 * take is part of each edge, and behind some milliohms they would only ask for steps of
 * picoseconds. */
typedef struct {
    double gate, miller, plate; /* F: gate to source, to drain, and drain to source */
} fet_farads;
static fet_farads farads_of_fet(const nh_circuit *c, int element, nh_time t) {
    int p = nh_design.element[element].param;
    return (fet_farads){at_least(param_at(c, p + 4, t), 0), at_least(param_at(c, p + 5, t), 0),
                        at_least(param_at(c, p + 6, t), 0)};
}

static const nh_fet *fet_of(const nh_circuit *c, const nh_pair_def *d, int side) {
    return (const nh_fet *)(card_of(c) + nh_design.element[d->fet[side]].card);
}

/* 0 for an element that is not there. */
static double ohms_of(const nh_circuit *c, int resistor) {
    double siemens = resistor < 0 ? 0 : card_of(c)[nh_design.element[resistor].card];
    return siemens > 0 ? 1 / siemens : 0;
}

/* The current out of the middle of a bridge, as its coil or motor has it. Behind a resistor
 * nobody says which way it flows. */
static double choke_amps(const nh_circuit *c, nh_time t, const nh_element_def *e) {
    const nh_element_def *choke = e->choke < 0 ? 0 : &nh_design.element[e->choke];
    if (!choke)
        return 0;
    if (choke->kind == NH_PMSM)
        return coil_amps(c, t, choke->coil + e->near);
    return e->near ? -coil_amps(c, t, choke->coil) : coil_amps(c, t, choke->coil);
}

/* Two transistors on the average of a period; false if they would conduct at the same time. */
static bool make_duo(const nh_circuit *c, const nh_element_def *e, nh_time t, const nh_half *how, nh_duo *out) {
    const nh_pair_def *d = &nh_design.pair[e->pair];
    bool still = how->on[0] == 0 || how->on[1] == 0;
    double hertz = still ? 0 : how->hertz;
    double volts = value_at(c, e->cluster, e->at[0], t) - value_at(c, e->cluster, e->at[2], t);
    nh_duo l = {.even = how->on[0] + how->on[1] > 0, .high = how->on[0], .hertz = hertz};
    l.gap = still ? 0 : larger(1 - how->on[0] - how->on[1], 0) / 2 / hertz;
    l.shunt = ohms_of(c, d->shunt);
    for (int side = 0; side < 2; side++) {
        const nh_fet *m = fet_of(c, d, side);
        fet_farads has = farads_of_fet(c, d->fet[side], t);
        double farads = has.gate + has.miller, top = how->volts[side], in = ohms_of(c, d->resistor[side]);
        double up = how->up_ohms[side] + in, down = how->down_ohms[side] + in;
        double least = smaller(larger(m->vto, 0.01 * top), 0.99 * top);
        l.ohms[side] = channel_ohms(m, top);
        l.plate += has.plate + has.miller;
        l.begins[side] = gate_time(farads, top, top - least, how->up_amps[side], up);
        l.ends[side] = gate_time(farads, top, least, how->down_amps[side], down);
        l.slow[side] = farads * sqrt(2 / at_least(m->kp * (1 + m->lambda * larger(volts, 0)), 1e-9));
        l.miller[side] = has.miller;
        l.gives[side] = gate_amps(top - least, how->up_amps[side], up);
        l.takes[side] = gate_amps(least, how->down_amps[side], down);
        l.body[side] = m->body;
    }
    if (!still && (l.gap + l.begins[0] < l.ends[1] || l.gap + l.begins[1] < l.ends[0]))
        return false;
    nh_leg ripple = {0};
    find_ripple(c, e, t, (1 + how->on[0] - how->on[1]) / 2, how->hertz, &ripple);
    l.swing = still ? 0 : ripple.swing;
    *out = l;
    return true;
}

/* The diodes of a bridge with the parameters p. They have the resistance of the switches beside them, which is not part
 * of `vf`. */
static void leg_bodies(const double *p, bool open, nh_leg *l) {
    double is = open ? 0 : nh_exp(-larger(p[LEG_VOLTS], LEAST_VF) / NH_VT);
    l->body_high = junction(is, 1, at_least(p[LEG_OHMS_HIGH], LEAST_OHMS));
    l->body_low = junction(is, 1, at_least(p[LEG_OHMS_LOW], LEAST_OHMS));
}

static bool is_closed(const nh_circuit *c, int contact, nh_time t) {
    return contact >= 0 && param_at(c, nh_design.element[contact].param + 2, t) >= 0.5;
}

/* Whether a mean stands for what a pair does: with two coils at its middle no single ripple is right, and without one
 * nothing keeps a current flowing. */
static bool has_mean(const nh_circuit *c, int pair, nh_time t, const nh_half *how) {
    const nh_pair_def *d = &nh_design.pair[pair];
    double both = how->on[0] + how->on[1];
    bool still = how->on[0] == 0 || how->on[1] == 0, leads = d->series[0] < 0;
    for (int i = 0; i < NH_CONTACTS; i++) {
        if (is_closed(c, d->contact[i], t))
            return false;
        leads |= is_closed(c, d->series[i], t);
    }
    return leads && both <= 1 + 1e-9 && !(still && both > 0 && both < 1);
}

/* A mean begins with its middle where it belongs, and the upper gate and the supply of its driver as far above it as
 * before. Else whatever has a capacitance there would be charged at once, with hundreds of amperes through the shunt
 * for a picosecond, which are of no bridge. */
static void begin_even(nh_circuit *c, const nh_pair_def *d, const nh_half *how) {
    const nh_element_def *e = &nh_design.element[d->bridge], *high = &nh_design.element[d->fet[0]];
    double share = (1 + how->on[0] - how->on[1]) / 2, *x = x_of(c);
    double by = share * x[e->at[0]] + (1 - share) * x[e->at[2]] - x[e->at[1]];
    int gate = high->at[1], pin = -1;
    if (d->resistor[0] >= 0) {
        const nh_element_def *r = &nh_design.element[d->resistor[0]];
        pin = r->at[0] == gate ? r->at[1] : r->at[0];
    }
    const nh_cluster_def *own = &nh_design.cluster[e->cluster];
    const int moves[] = {e->at[1], gate, pin, d->boots < 0 ? -1 : nh_design.element[d->boots].at[1]};
    for (int i = 0; i < 4; i++)
        if (moves[i] >= own->at && moves[i] < own->at + own->nodes)
            x[moves[i]] += by;
}

/* Out of the supply into a bridge between nodes at these voltages, A. */
static double bridge_flow(const nh_circuit *c, nh_time t, const nh_element_def *e, const double *v) {
    const double *card = card_of(c) + e->card;
    /* Which way it flows is enough to begin with. */
    nh_tread at = {.amps = choke_amps(c, t, e), .zone = -1};
    nh_twin p = e->pair < 0 ? nh_switch((const nh_leg *)card, v[0] - v[2], v[1] - v[2], &at)
                            : nh_pair((const nh_duo *)card, v[0] - v[2], v[1] - v[2], &at);
    return (p.high.g1 + p.low.g1) * (v[0] - v[2]) + (p.high.g2 + p.low.g2) * (v[1] - v[2]) + p.high.k + p.low.k;
}

/* What the driver of a pair can measure. */
static void look_at_pair(const nh_circuit *c, nh_time t, int pair, nh_half_now *now) {
    const nh_element_def *e = &nh_design.element[nh_design.pair[pair].bridge];
    const nh_pair_def *d = &nh_design.pair[pair];
    const nh_half *how = &pair_of(c)[pair];
    double amps = choke_amps(c, t, e), volts = 0;
    if (how->on[0] > 0 && how->on[1] > 0)
        volts = value_at(c, e->cluster, e->at[0], t) - value_at(c, e->cluster, e->at[2], t);
    *now = (nh_half_now){.amps = amps, .source = -amps * ohms_of(c, d->shunt)};
    for (int side = 0; side < 2; side++) {
        const nh_fet *m = fet_of(c, d, side);
        fet_farads has = farads_of_fet(c, d->fet[side], t);
        now->drop[side] = (side ? -amps : amps) * channel_ohms(m, how->volts[side]);
        if (volts > 0)
            now->coulombs[side] = (has.gate + has.miller) * how->volts[side] + has.miller * volts;
    }
}

/* Turns of the magnetic field for each of the shaft. */
static double pairs_of(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return e->kind == NH_PMSM ? param_at(c, e->param + 3, t) / 2 : 0;
}

static double speed_of(const motor_state *q, nh_time t) {
    return q->speed + q->acceleration * seconds(q->since, t);
}
static double angle_of(const motor_state *q, nh_time t) {
    double past = seconds(q->since, t);
    return q->angle + past * (q->speed + q->acceleration * past / 2);
}

/* -sin(x - 2 pi n / 3) for n of 0 to 2, where x is the electrical angle of a motor at t: what a
 * volt of amplitude induces in the phases, and the share of `kt` with which their amperes turn it. */
static void phases_of(const nh_circuit *c, const nh_element_def *e, nh_time t, double out[3]) {
    const motor_state *q = &motor_of(c)[e->slot];
    double turns = angle_of(q, t) * pairs_of(c, e, t) / TURN;
    turns -= floor(turns);
    double sine = nh_sin_turns(turns), cosine = nh_sin_turns(turns + 0.25);
    out[0] = -sine;
    out[1] = sine / 2 + cosine * ROOT3_HALF;
    out[2] = sine / 2 - cosine * ROOT3_HALF;
}

/* The field of the magnets in phase u is strongest at angle 0. It induces its derivative. */
static void induce(const nh_circuit *c, const nh_element_def *e, nh_time t, double *volts) {
    const motor_state *q = &motor_of(c)[e->slot];
    double kt = param_at(c, e->param + 2, t);
    if (e->kind == NH_DCMOTOR) {
        volts[0] = kt * speed_of(q, t);
        return;
    }
    volts[0] = volts[1] = volts[2] = 0;
    if (q->speed == 0 && q->acceleration == 0)
        return;
    phases_of(c, e, t, volts);
    for (int i = 0; i < 3; i++)
        volts[i] *= kt / 1.5 * speed_of(q, t);
}

/* Has everything in a cluster that turns induce what it does at t. */
static void follow_motors(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind == NH_PMSM)
            induce(c, e, t, ((nh_star *)(card_of(c) + e->card))->volts);
        else if (e->kind == NH_DCMOTOR)
            induce(c, e, t, &((nh_rotor *)(card_of(c) + e->card))->volts);
    }
}

/* What a motor applies to its shaft at t. */
static double torque_at(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    double kt = param_at(c, e->param + 2, t), of[3], sum = 0;
    if (e->kind == NH_DCMOTOR)
        return kt * value_at(c, e->cluster, e->coil, t);
    phases_of(c, e, t, of);
    for (int i = 0; i < 3; i++)
        sum += of[i] * value_at(c, e->cluster, e->coil + i, t);
    return kt / 1.5 * sum;
}

static int pair_at(int high) {
    for (int i = 0; i < nh_design.pairs; i++)
        if (nh_design.pair[i].pin[0] == high)
            return i;
    return -1;
}

static bool is_sane(const nh_half *how) {
    bool sane = is_number(how->hertz) && how->hertz >= 0 && how->hertz <= 1e10;
    for (int side = 0; side < 2; side++) {
        const double all[] = {how->on[side],        how->volts[side],   how->up_amps[side],
                              how->down_amps[side], how->up_ohms[side], how->down_ohms[side]};
        for (size_t i = 0; i < sizeof all / sizeof *all; i++)
            sane &= is_number(all[i]) && all[i] >= 0;
        sane &= how->on[side] <= 1;
    }
    return sane;
}

static const nh_element_def *motor_named(nh_circuit *c, int param) {
    const nh_element_def *e =
        param < 0 || param >= nh_design.params ? 0 : &nh_design.element[nh_design.param_element[param]];
    if (e && (e->kind == NH_PMSM || e->kind == NH_DCMOTOR))
        return e;
    fail(c, "element parameter %d of %d belongs to no motor", param, nh_design.params);
    return 0;
}

/* ------------------------------------------------------------------- arcs */

static bool has_arc(const nh_circuit *c, const nh_element_def *e) {
    return e->kind == NH_SWITCH && e->limited && ((const nh_throttle *)(card_of(c) + e->card))->arc > 0;
}

/* The arcs of a cluster are as long as at the end of a step. */
static void draw_out(nh_circuit *c, int k, nh_time end) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        nh_throttle *q = (nh_throttle *)(card_of(c) + e->card);
        if (!has_arc(c, e))
            continue;
        double most = param_at(c, e->param + 4, end);
        q->arc = most <= ARC_VOLTS
                     ? most
                     : ARC_VOLTS + (most - ARC_VOLTS) * smaller((seconds(0, end) - q->since) / ARC_SECONDS, 1);
    }
}

/* Whether too little flows through an arc with `volts` across it for it to go on. */
static bool goes_out(const nh_throttle *q, double volts, double now) {
    int zone = NH_FRESH;
    nh_line l = nh_throttled(q, volts, &zone);
    return now - q->since > ARC_LIGHTS && fabs(l.g * volts + l.k) < ARC_AMPS;
}

/* A closed contact with `volts` across it opens, and what flows through it goes on as an arc if it is enough. */
static void part_contacts(nh_circuit *c, const nh_element_def *e, nh_time t, double volts) {
    nh_throttle *q = (nh_throttle *)(card_of(c) + e->card);
    double most = param_at(c, e->param + 4, t);
    if (most <= 0 || q->siemens * fabs(volts) < ARC_AMPS)
        return;
    q->arc = smaller(ARC_VOLTS, most);
    q->since = seconds(0, t);
}

static void say_leads_both_ways(nh_circuit *c, const nh_element_def *e, double warmer) {
    fail(c,
         "a diode in %s leads in both directions at %.4g C: its `tc_v` takes away more than drops across it. Give one "
         "that stands for an ideal diode `tc_v 0`",
         nh_design.part[e->part].name, 25 + warmer);
}

#endif
