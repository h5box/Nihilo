/* nh_cards.h - the constants of the elements, as the generated solvers want them, from the parameters of the parts.
 *
 * In common for circuit.c and small.c, so that both compute the same parts. */
#ifndef NH_CARDS_H
#define NH_CARDS_H

#include "circuit_tables.h"

#define LEAST_OHMS 1e-5
/* Of a bipolar transistor. Its other junction resistances are left out. */
#define LEAST_BASE_OHMS 0.1
/* Most terminals and most parameters of an element. */
#define TERMINALS 6
#define PARAMS 12
#define TURN 6.283185307179586
/* A diode blocks while neither its saturation current nor one of its two exponential ones is
 * larger, A. The protection of a pin may pass as much unseen, see settle_guards(). */
#define BLOCKED 5e-13
/* More than any voltage, for a level that is never reached, or always was. */
#define ALWAYS 1e30

/* How a shaft turns. */
typedef struct motor_state {
    nh_time since;
    double angle, speed; /* then: rad and rad/s of the shaft */
    double acceleration; /* rad/s2, from then on */
    double impulse;      /* N m s since somebody asked */
} motor_state;

static inline double larger(double a, double b) {
    return a > b ? a : b;
}
static inline double smaller(double a, double b) {
    return a < b ? a : b;
}

static double at_least(double x, double least) {
    return x > least ? x : least;
}

/* Volts at the input from which a regulator gives its limit: those at which it goes off if its enable pin hangs at its
 * input, for down to there it is on. But a chip that says it works at half of NH_IQ_VOLTS does not begin at once. */
static inline double waking(double enable) {
    double off = 0.9 * (enable > 0 ? enable : NH_IQ_VOLTS);
    return off < 0.55 * NH_IQ_VOLTS ? 0.55 * NH_IQ_VOLTS : off > NH_IQ_VOLTS ? NH_IQ_VOLTS : off;
}

static nh_junction junction(double is, double n, double rs) {
    if (!(is > 0))
        return (nh_junction){.shift = -1000};
    rs = at_least(rs, LEAST_OHMS);
    double volts = at_least(n, 1e-3) * NH_VT, u = is * rs / volts;
    return (nh_junction){
        .is = is, .per_volt = 1 / volts, .per_rs = 1 / rs, .scale = volts / rs, .shift = nh_log(u) + u};
}

/* What a diode with these parameters leaks when it is so many K warmer than 25 C. */
static double warm_leak(const double *p, double warmer) {
    return p[0] * nh_exp(-p[6] * warmer / (at_least(p[1], 1e-3) * NH_VT));
}

/* A diode of which `tc_v` takes away more than drops across it blocks nothing any more, and its current is the
 * difference of two numbers that no double holds. That happens to one that is as good as ideal: `n` 0.02 leaves 4 mV,
 * and 2 mV for each kelvin are gone after two. No diode leaks that many A. */
#define NH_BLOCKS_NOTHING 1e3
static bool nh_leads_both_ways(nh_element_kind kind, const double *p, double warmer) {
    return kind == NH_DIODE && p[0] < NH_BLOCKS_NOTHING && warm_leak(p, warmer) > NH_BLOCKS_NOTHING;
}

static void find_blocking(nh_diode *d) {
    double is = d->forward.is;
    d->most = is > BLOCKED ? -ALWAYS : is > 0 ? nh_log(1 + BLOCKED / is) / d->forward.per_volt : ALWAYS;
    d->least = -d->bv - NH_BREAKDOWN * nh_log(BLOCKED / (NH_BREAKDOWN * d->per_rbv));
}

/* What the constants of an element depend on besides its parameters. */
typedef struct nh_about {
    bool open;     /* it is not there */
    bool on;       /* of a regulator, */
    double ramp;   /* and the fraction of its voltage at which it aims while it starts */
    bool even;     /* a transistor for which the mean of a bridge stands */
    double warmer; /* than 25 C */
} nh_about;

/* The constants of an element with the parameters p. Not those of a bridge, nor what a motor induces. */
static void nh_make_card(nh_element_kind kind, const double *p, const nh_about *how, double *card) {
    bool open = how->open;
    double warmer = how->warmer;
    switch (kind) {
    case NH_RESISTOR:
        card[0] = open ? 0 : 1 / at_least(p[0] * (1 + p[1] * warmer), LEAST_OHMS);
        break;
    case NH_SWITCH: {
        nh_throttle *q = (nh_throttle *)card;
        bool closed = p[2] >= 0.5;
        q->siemens = open ? 0 : 1 / at_least(closed ? p[0] : p[1], LEAST_OHMS);
        q->limit = p[3] > 0 ? p[3] : INFINITY;
        if (open || closed)
            q->arc = 0;
        break;
    }
    case NH_CAPACITOR:
        *(nh_store *)card = (nh_store){open ? 0 : at_least(p[0], 0), p[2] == 0 ? 0 : 1 / fabs(p[2]), at_least(p[1], 0),
                                       smaller(at_least(p[3], 0), 1)};
        break;
    case NH_INDUCTOR:
        *(nh_coil *)card = open ? (nh_coil){1e-12, 1e12} : (nh_coil){at_least(p[0], 1e-15), at_least(p[1], 0)};
        break;
    case NH_SUPPLY:
        *(nh_supply *)card = (nh_supply){p[0], open ? 0 : 1 / at_least(p[1], LEAST_OHMS)};
        break;
    case NH_LOAD:
        *(nh_sink *)card = (nh_sink){open ? 0 : p[0], 1 / at_least(p[1], 1e-3)};
        break;
    case NH_DIODE: {
        double is = p[0] > 0 && !open ? warm_leak(p, warmer) : 0;
        *(nh_diode *)card = (nh_diode){.forward = junction(is, p[1], p[2]),
                                       .cj = open ? 0 : at_least(p[3], 0),
                                       .bv = p[4] > 0 && !open ? p[4] : 1e30,
                                       .per_rbv = 1 / at_least(p[5], LEAST_OHMS)};
        find_blocking((nh_diode *)card);
        break;
    }
    case NH_NMOS:
    case NH_PMOS:
        *(nh_fet *)card = open ? (nh_fet){.body = junction(0, 1, 1)}
                               : (nh_fet){.vto = p[0],
                                          .kp = at_least(p[1], 0),
                                          .lambda = at_least(p[2], 0),
                                          .rds = at_least(p[3], 0),
                                          .cgs = at_least(p[4], 0),
                                          .cgd = how->even ? 0 : at_least(p[5], 0),
                                          .cds = how->even ? 0 : at_least(p[6], 0),
                                          .body = junction(p[7], p[8], p[9])};
        break;
    case NH_LDO:
        *(nh_ldo *)card = (nh_ldo){.volts = p[0],
                                   .line = p[8],
                                   .per_out = 1 / at_least(p[7], LEAST_OHMS),
                                   .per_drop = 1 / at_least(p[1], LEAST_OHMS),
                                   .dropout_volts = p[2],
                                   .limit = open ? 0 : at_least(p[3], 0),
                                   .shorted = open ? 0 : at_least(p[4], 0),
                                   .per_volts = p[4] > 0 && p[0] > 0 ? 1 / p[0] : 0,
                                   /* One without an enable fades away below 1 V: nh_fade. */
                                   .iq = open || (p[6] > 0 && !how->on) ? 0 : at_least(p[5], 0),
                                   .per_waking = 1 / (waking(p[6]) - NH_IQ_VOLTS / 2),
                                   .ramp = how->ramp};
        break;
    case NH_PMSM:
        *(nh_star *)card = (nh_star){.henries = at_least(p[1], 1e-15), .ohms = open ? 1e12 : p[0]};
        break;
    case NH_DCMOTOR:
        *(nh_rotor *)card = (nh_rotor){.henries = at_least(p[1], 1e-15), .ohms = open ? 1e12 : p[0]};
        break;
    case NH_OPAMP:
    case NH_SENSE:
        *(nh_amp *)card = (nh_amp){.fast = p[1] * TURN,
                                   .leak = p[1] * TURN / p[0],
                                   .slew = p[2] > 0 ? p[2] : ALWAYS,
                                   .vos = p[3],
                                   .sinks = larger(p[4], 0),
                                   .sources = larger(-p[4], 0),
                                   .per_ohm = open ? 0 : 1 / at_least(p[5], LEAST_OHMS),
                                   .low = p[6],
                                   .high = p[7],
                                   .amps = p[8] > 0 ? p[8] : ALWAYS,
                                   .iq = p[9],
                                   .half = kind == NH_OPAMP ? 0.5 : 0};
        break;
    case NH_BATTERY: {
        nh_cell *b = (nh_cell *)card;
        *b = (nh_cell){.ohms = open ? 1e12 : at_least(p[6], LEAST_OHMS),
                       .r1 = p[7],
                       .c1 = p[8],
                       .coulombs = p[9],
                       .charge = p[10],
                       .both = p[11] >= 0.5};
        memcpy(b->volts, p, sizeof b->volts);
        break;
    }
    case NH_NPN:
    case NH_PNP:
        *(nh_bjt *)card = (nh_bjt){.is = open ? 1e-30 : p[0] * nh_exp(-p[7] * warmer / NH_VT),
                                   .bf = p[1],
                                   .br = p[2],
                                   .per_vaf = p[3] > 0 ? 1 / p[3] : 0,
                                   .rb = at_least(p[4], LEAST_BASE_OHMS),
                                   .cbe = p[5],
                                   .cbc = p[6]};
        break;
    case NH_BRIDGE:
        break;
    }
}

/* Current through an element between nodes at these voltages, A; NAN of one that has coils or a charge. */
static double nh_flow(nh_element_kind kind, const double *card, const double *v) {
    double u = v[0] - v[1];
    switch (kind) {
    case NH_RESISTOR:
        return u * card[0];
    case NH_SWITCH: {
        int at = NH_FRESH;
        nh_line l = nh_throttled((const nh_throttle *)card, u, &at);
        return l.g * u + l.k;
    }
    case NH_NPN:
    case NH_PNP: {
        double sign = kind == NH_NPN ? 1 : -1, vb = sign * (v[1] - v[2]), vc = sign * (v[0] - v[2]);
        nh_plane p = nh_transport((const nh_bjt *)card, vb, vc).c;
        return sign * (p.g1 * vb + p.g2 * vc + p.k);
    }
    case NH_SUPPLY:
        return (u - ((const nh_supply *)card)->volts) * ((const nh_supply *)card)->siemens;
    case NH_LOAD: {
        const nh_sink *s = (const nh_sink *)card;
        return s->amps * smaller(larger(nh_awake(s->per_volt, u), 0), 1);
    }
    case NH_DIODE: {
        nh_line l = nh_conduct((const nh_diode *)card, u);
        return l.g * u + l.k;
    }
    case NH_NMOS:
    case NH_PMOS: {
        double sign = kind == NH_NMOS ? 1 : -1, vgs = sign * (v[1] - v[2]), vds = sign * (v[0] - v[2]);
        int side = 0;
        nh_plane p = nh_channel((const nh_fet *)card, vgs, vds, &side);
        nh_line body = nh_forward(&((const nh_fet *)card)->body, -vds);
        return sign * (p.g1 * vgs + p.g2 * vds + p.k - (body.g * -vds + body.k));
    }
    case NH_LDO: {
        nh_footing at = {.zone = -1};
        nh_plane p = nh_regulate((const nh_ldo *)card, v[0] - v[2], v[1] - v[2], &at);
        return p.g1 * (v[0] - v[2]) + p.g2 * (v[1] - v[2]) + p.k;
    }
    default:
        return NAN;
    }
}

/* The same of one whose ends all lie on ground, as the resistor of an amplifier does when a pin beside ground touches
 * it: no cluster solves for it, and nothing but itself says what flows. A coil has nothing that begins a current, a
 * cell is as full as it was put in. */
static double nh_flow_in_ground(nh_element_kind kind, const double *p, const nh_about *how) {
    const double v[6] = {0};
    double card[32] = {0};
    switch (kind) {
    case NH_INDUCTOR:
    case NH_PMSM:
    case NH_DCMOTOR:
    case NH_BRIDGE:
    case NH_OPAMP:
    case NH_SENSE:
        return 0;
    case NH_BATTERY: {
        nh_make_card(kind, p, how, card);
        const nh_cell *b = (const nh_cell *)card;
        double amps = -nh_hold(b, 0).k / b->ohms;
        return b->both ? amps : smaller(amps, 0);
    }
    default:
        nh_make_card(kind, p, how, card);
        return nh_flow(kind, card, v);
    }
}

#endif
