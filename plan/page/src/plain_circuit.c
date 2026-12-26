/* plain_circuit.c - in the place of circuit.c and its generated solvers, for the page alone.
 *
 * A wire has the voltage that its resistors, switches, diodes and outputs give it in steady state, a tenth of a
 * microsecond after something has changed. No capacitors, no coils, no curves, nothing is measured. That is right for
 * what a hand notices of this device, and it costs a phone almost nothing. Ideal supplies are taken as they are.
 *
 * The functions are those of nh_circuit.h; the state is one block without pointers, as everywhere. */
#include "core.h"

#include <math.h>
#include <string.h>

#define DELAY (100 * NH_NS)
#define MOST_PINS 128
#define MOST_NETS 64
#define MOST_PARAMS 128
#define MOST_PARTS 64
#define MOST_EVENTS 256
/* Nets that hang together through resistors and are solved together. */
#define GROUP 6
/* S, of every net: one that nobody holds is low. */
#define LEAK 1e-9
#define THERMAL_VOLTS 0.02569

struct nh_circuit {
    nh_time now, due[MOST_NETS], first;
    double params[MOST_PARAMS], given[MOST_PARAMS], volts[MOST_NETS], amps[MOST_NETS], ambient;
    double rises[MOST_NETS], falls[MOST_NETS];
    nh_time rose[MOST_NETS], fell[MOST_NETS], period[MOST_NETS]; /* the last edges, and from one rise to the next */
    uint64_t work;
    uint8_t drive[MOST_PINS], pull[MOST_PINS];
    bool level[MOST_PINS], on[MOST_PARTS];
    int32_t told, queued;
    nh_event queue[MOST_EVENTS];
};

size_t nh_circuit_size(void) {
    return sizeof(nh_circuit);
}
void nh_circuit_changed(void) {}

/* The supply that holds a net, or NULL. */
static const nh_joint_info *source_of(int net) {
    for (int i = 0; i < nh_board.joints; i++) {
        if (nh_joints[i].kind == NH_J_SUPPLY && nh_joints[i].at[0] == net) {
            return &nh_joints[i];
        }
    }
    return NULL;
}

/* What never changes, found once. */
static struct {
    bool ready;
    int8_t kind[MOST_NETS]; /* 0: a signal, 1: a supply, 2: ground */
    int8_t source[MOST_NETS];
    int8_t group[MOST_NETS][GROUP], size[MOST_NETS];
    int8_t joints[MOST_NETS][8], joint_count[MOST_NETS];
    int16_t pins[MOST_NETS][12];
    int8_t pin_count[MOST_NETS];
    int8_t supply[MOST_PARTS]; /* the net that a part lives on, or -1 */
} wiring;

static void add_to_group(int net, int start) {
    for (int i = 0; i < wiring.size[start]; i++) {
        if (wiring.group[start][i] == net) {
            return;
        }
    }
    if (wiring.size[start] == GROUP) {
        nh_die("more than %d nets hang together", GROUP);
    }
    wiring.group[start][wiring.size[start]++] = (int8_t)net;
}

static void find_wiring(void) {
    if (nh_board.pins > MOST_PINS || nh_board.nets > MOST_NETS || nh_board.params > MOST_PARAMS ||
        nh_board.parts > MOST_PARTS) {
        nh_die("this device is too large for the plain circuit");
    }
    for (int net = 0; net < nh_board.nets; net++) {
        for (int i = 0; i < nh_board.joints; i++) {
            const nh_joint_info *j = &nh_joints[i];
            if (j->kind == NH_J_SUPPLY) {
                if (j->at[1] == net) {
                    wiring.kind[net] = 2;
                }
                if (j->at[0] == net) {
                    wiring.kind[net] = 1;
                    wiring.source[net] = (int8_t)i;
                }
            } else if (j->at[0] == net || j->at[1] == net) {
                if (wiring.joint_count[net] < 8) {
                    wiring.joints[net][wiring.joint_count[net]++] = (int8_t)i;
                }
            }
        }
        for (int i = 0; i < nh_board.pins; i++) {
            if (nh_pins[i].net == net && (nh_pins[i].sends || nh_pins[i].input) && wiring.pin_count[net] < 12) {
                wiring.pins[net][wiring.pin_count[net]++] = (int16_t)i;
            }
        }
    }
    for (int net = 0; net < nh_board.nets; net++) {
        add_to_group(net, net);
        for (int i = 0; i < wiring.size[net] && !wiring.kind[net]; i++) {
            int at = wiring.group[net][i];
            for (int k = 0; k < wiring.joint_count[at]; k++) {
                const nh_joint_info *j = &nh_joints[wiring.joints[at][k]];
                int other = j->at[0] == at ? j->at[1] : j->at[0];
                if (!wiring.kind[other]) {
                    add_to_group(other, net);
                }
            }
        }
    }
    for (int part = 0; part < nh_board.parts; part++) {
        const nh_part_info *p = &nh_parts[part];
        wiring.supply[part] = -1;
        for (int i = p->first_pin; p->supplied && i < p->first_pin + p->pins; i++) {
            if (nh_pins[i].supply >= 0) {
                wiring.supply[part] = (int8_t)nh_pins[i].supply;
            }
        }
    }
    wiring.ready = true;
}

static void report(nh_circuit *c, int kind, int index, bool high) {
    if (c->told == c->queued) {
        c->told = c->queued = 0;
    }
    if (c->queued == MOST_EVENTS) {
        nh_die("too much happens at once");
    }
    c->queue[c->queued++] = (nh_event){kind, index, high};
}

static double supply_volts(const nh_circuit *c, int pin) {
    int net = nh_pins[pin].supply;
    return net < 0 ? nh_pins[pin].ideal : c->volts[net];
}

/* S of a resistor or of a switch as it is now. */
static double siemens(const nh_circuit *c, const nh_joint_info *j) {
    bool open = j->kind == NH_J_SWITCH && c->params[j->param + 2] < 0.5;
    double ohms = c->params[j->param + open];
    return 1 / (ohms > 1e-3 ? ohms : 1e-3);
}

/* What outputs, pulls and elements to held nets do to one net: the current into it at 0 V, and the conductance. */
static void sum(const nh_circuit *c, int net, const double *drop, double *amps, double *conductance) {
    double into = 0, all = LEAK;
    for (int k = 0; k < wiring.pin_count[net]; k++) {
        int pin = wiring.pins[net][k];
        if (c->drive[pin] != NH_Z) {
            all += nh_pins[pin].drive;
            into += c->drive[pin] == NH_HIGH ? nh_pins[pin].drive * supply_volts(c, pin) : 0;
        }
        if (c->pull[pin] != NH_Z) {
            all += nh_pins[pin].pull;
            into += c->pull[pin] == NH_HIGH ? nh_pins[pin].pull * supply_volts(c, pin) : 0;
        }
    }
    for (int k = 0; k < wiring.joint_count[net]; k++) {
        const nh_joint_info *j = &nh_joints[wiring.joints[net][k]];
        int other = j->at[0] == net ? j->at[1] : j->at[0];
        if (!wiring.kind[other]) {
            continue;
        }
        if (j->kind == NH_J_DIODE) {
            /* As a source of `drop` behind 1 ohm, for nh_solve() to find. */
            if (*drop > 0) {
                all += 1;
                into += *drop;
            }
            continue;
        }
        double g = siemens(c, j);
        all += g;
        into += g * c->volts[other];
    }
    *amps = into;
    *conductance = all;
}

/* All nets that hang together with this one. `drop`: of the diode among them, if there is one. */
static void solve(nh_circuit *c, int start, double drop, double *volts) {
    int size = wiring.size[start];
    double m[GROUP][GROUP + 1];
    memset(m, 0, sizeof m);
    for (int i = 0; i < size; i++) {
        int net = wiring.group[start][i];
        double amps, all;
        sum(c, net, &drop, &amps, &all);
        for (int k = 0; k < wiring.joint_count[net]; k++) {
            const nh_joint_info *j = &nh_joints[wiring.joints[net][k]];
            int other = j->at[0] == net ? j->at[1] : j->at[0];
            for (int o = 0; o < size && !wiring.kind[other]; o++) {
                if (wiring.group[start][o] == other) {
                    double g = siemens(c, j);
                    m[i][o] -= g;
                    all += g;
                }
            }
        }
        m[i][i] += all;
        m[i][GROUP] = amps;
    }
    for (int i = 0; i < size; i++) {
        for (int k = i + 1; k < size; k++) {
            double f = m[k][i] / m[i][i];
            for (int o = i; o < size; o++) {
                m[k][o] -= f * m[i][o];
            }
            m[k][GROUP] -= f * m[i][GROUP];
        }
    }
    for (int i = size - 1; i >= 0; i--) {
        double v = m[i][GROUP];
        for (int o = i + 1; o < size; o++) {
            v -= m[i][o] * volts[o];
        }
        volts[i] = v / m[i][i];
    }
}

static const nh_joint_info *diode_in(int start, int *net) {
    for (int i = 0; i < wiring.size[start]; i++) {
        *net = i;
        for (int k = 0; k < wiring.joint_count[wiring.group[start][i]]; k++) {
            const nh_joint_info *j = &nh_joints[wiring.joints[wiring.group[start][i]][k]];
            if (j->kind == NH_J_DIODE) {
                return j;
            }
        }
    }
    return NULL;
}

static void settle(nh_circuit *c, int start) {
    double volts[GROUP];
    int at;
    const nh_joint_info *diode = diode_in(start, &at);
    c->work += 1;
    solve(c, start, 0, volts);
    if (diode && volts[at] > 0) {
        /* The voltage at which the diode takes what comes: halving is slow and sure, and happens twice a second. */
        double is = c->params[diode->param], n = c->params[diode->param + 1], rs = c->params[diode->param + 2];
        double low = 0, high = volts[at], amps = 0;
        for (int i = 0; i < 40; i++) {
            double middle = (low + high) / 2;
            solve(c, start, middle, volts);
            amps = middle > 0 ? volts[at] - middle : 0; /* through 1 ohm */
            double own = amps > 0 ? n * THERMAL_VOLTS * log1p(amps / is) + (rs - 1) * amps : 0;
            if (own > middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        c->amps[wiring.group[start][at]] = amps;
    } else if (diode) {
        c->amps[wiring.group[start][at]] = 0;
    }
    for (int i = 0; i < wiring.size[start]; i++) {
        int net = wiring.group[start][i];
        c->volts[net] = volts[i];
        c->due[net] = NH_NEVER;
        bool counted = false;
        for (int k = 0; k < wiring.pin_count[net]; k++) {
            int pin = wiring.pins[net][k];
            const nh_pin_info *p = &nh_pins[pin];
            if (!p->input) {
                continue;
            }
            double supply = supply_volts(c, pin);
            bool high = volts[i] >
                        (c->level[pin] ? p->down_ratio * supply + p->down_volts : p->up_ratio * supply + p->up_volts);
            if (high == c->level[pin]) {
                continue;
            }
            if (!counted) {
                *(high ? &c->rises[net] : &c->falls[net]) += 1;
                if (high) {
                    c->period[net] = c->now - c->rose[net];
                }
                *(high ? &c->rose[net] : &c->fell[net]) = c->now;
                counted = true;
            }
            c->level[pin] = high;
            if (c->on[p->part]) {
                report(c, NH_EV_EDGE, pin, high);
            }
        }
    }
}

static void find_first(nh_circuit *c) {
    c->first = NH_NEVER;
    for (int net = 0; net < nh_board.nets; net++) {
        c->first = c->due[net] < c->first ? c->due[net] : c->first;
    }
}

/* What hangs on this net has to be looked at again. */
static void touch(nh_circuit *c, nh_time t, int net) {
    if (wiring.kind[net] == 2) {
        return;
    }
    if (c->due[net] == NH_NEVER) {
        c->due[net] = t + DELAY;
        c->first = c->due[net] < c->first ? c->due[net] : c->first;
    }
}

/* A supply has another voltage: parts go off or come on, and all signals move. */
static void feed(nh_circuit *c, int net) {
    double volts = c->given[nh_joints[wiring.source[net]].param];
    c->due[net] = NH_NEVER;
    c->volts[net] = volts;
    for (int part = 0; part < nh_board.parts; part++) {
        if (wiring.supply[part] != net) {
            continue;
        }
        bool on = volts > 2.7;
        if (on == c->on[part]) {
            continue;
        }
        const nh_part_info *p = &nh_parts[part];
        c->on[part] = on;
        if (!on) {
            for (int i = p->first_pin; i < p->first_pin + p->pins; i++) {
                c->drive[i] = c->pull[i] = NH_Z;
            }
            for (int i = p->first_param; i < p->first_param + p->params; i++) {
                c->params[i] = c->given[i];
            }
        }
        report(c, NH_EV_POWER, part, on);
        for (int i = p->first_pin; on && i < p->first_pin + p->pins; i++) {
            if (nh_pins[i].input && c->level[i]) {
                report(c, NH_EV_EDGE, i, true);
            }
        }
    }
    for (int other = 0; other < nh_board.nets; other++) {
        if (!wiring.kind[other]) {
            touch(c, c->now, other);
        }
    }
}

/* ---------------------------------------------------------------- time */

void nh_circuit_start(nh_circuit *c, nh_fidelity f, const double *param, double ambient_c) {
    (void)f;
    if (!wiring.ready) {
        find_wiring();
    }
    memset(c, 0, sizeof *c);
    memcpy(c->params, param, (size_t)nh_board.params * sizeof *param);
    memcpy(c->given, param, (size_t)nh_board.params * sizeof *param);
    c->ambient = ambient_c;
    for (int net = 0; net < MOST_NETS; net++) {
        c->due[net] = net < nh_board.nets && wiring.kind[net] != 2 ? 0 : NH_NEVER;
    }
    for (int part = 0; part < nh_board.parts; part++) {
        if (!nh_parts[part].supplied) {
            c->on[part] = true;
            report(c, NH_EV_POWER, part, true);
        }
    }
}

nh_time nh_circuit_next(nh_circuit *c) {
    return c->told < c->queued ? c->now : c->first;
}

void nh_circuit_advance(nh_circuit *c, nh_time t) {
    c->now = t;
    if (c->first > t) {
        return;
    }
    for (int net = 0; net < nh_board.nets; net++) {
        if (c->due[net] <= t && wiring.kind[net] == 1) {
            feed(c, net);
        }
    }
    for (int net = 0; net < nh_board.nets; net++) {
        if (c->due[net] <= t) {
            settle(c, net);
        }
    }
    find_first(c);
}

bool nh_circuit_event(nh_circuit *c, nh_event *e) {
    if (c->told == c->queued) {
        return false;
    }
    *e = c->queue[c->told++];
    return true;
}

/* ------------------------------------------------------------- changes */

void nh_circuit_drive(nh_circuit *c, nh_time t, int pin, nh_out out) {
    c->drive[pin] = (uint8_t)out;
    touch(c, t, nh_pins[pin].net);
}

void nh_circuit_pull(nh_circuit *c, nh_time t, int pin, nh_out pull) {
    c->pull[pin] = (uint8_t)pull;
    touch(c, t, nh_pins[pin].net);
}

void nh_circuit_load(nh_circuit *c, nh_time t, int pin, double amps) {
    (void)c, (void)t, (void)pin, (void)amps;
}

void nh_circuit_param(nh_circuit *c, nh_time t, int param, double value, nh_time end, bool tuned) {
    (void)end;
    c->params[param] = value;
    if (!tuned) {
        c->given[param] = value;
    }
    for (int i = 0; i < nh_board.joints; i++) {
        const nh_joint_info *j = &nh_joints[i];
        if (param >= j->param && param < j->param + j->params) {
            touch(c, t, j->at[0]);
            touch(c, t, j->at[1]);
        }
    }
}

void nh_circuit_lean(nh_circuit *c, nh_time t, int param, double by) {
    nh_circuit_param(c, t, param, c->given[param] + by, t, true);
}

void nh_circuit_ambient(nh_circuit *c, nh_time t, double celsius, nh_time end) {
    (void)t, (void)end;
    c->ambient = celsius;
}

void nh_circuit_turn(nh_circuit *c, nh_time t, int param, double angle, double speed, double acceleration) {
    (void)c, (void)t, (void)param, (void)angle, (void)speed, (void)acceleration;
}

void nh_circuit_inject(nh_circuit *c, nh_time t, int net, const nh_injection *what) {
    (void)c, (void)t, (void)net, (void)what;
}

/* ----------------------------------------- questions, without side effects */

bool nh_circuit_level(const nh_circuit *c, int pin) {
    return c->level[pin];
}
double nh_circuit_volts(const nh_circuit *c, nh_time t, int net) {
    (void)t;
    return c->volts[net];
}
double nh_circuit_read(nh_circuit *c, nh_time t, int pin) {
    (void)t;
    return c->volts[nh_pins[pin].net];
}
double nh_circuit_ambient_now(const nh_circuit *c, nh_time t) {
    (void)t;
    return c->ambient;
}
double nh_circuit_param_now(const nh_circuit *c, nh_time t, int param) {
    (void)t;
    return c->params[param];
}
/* Of diodes, the only ones that the page asks for. */
double nh_circuit_amps(const nh_circuit *c, nh_time t, int param) {
    (void)t;
    for (int i = 0; i < nh_board.joints; i++) {
        const nh_joint_info *j = &nh_joints[i];
        if (j->kind == NH_J_DIODE && param >= j->param && param < j->param + j->params) {
            return c->amps[j->at[0]];
        }
    }
    return 0;
}
void nh_circuit_count(const nh_circuit *c, int net, double *rises, double *falls) {
    *rises = c->rises[net];
    *falls = c->falls[net];
}
/* The tone on a net: hertz, 0 when it has been still for two periods, and the share of a period that it is high. */
double nh_plain_hertz(const nh_circuit *c, nh_time t, int net, double *duty) {
    nh_time period = c->period[net], high = c->fell[net] - c->rose[net];
    if (!period || period > 50 * NH_MS || t - c->rose[net] > 2 * period) {
        return 0;
    }
    if (c->fell[net] > c->rose[net]) {
        *duty = (double)high / (double)period;
    }
    return 1e12 / (double)period;
}
uint64_t nh_circuit_work(const nh_circuit *c) {
    return c->work;
}
const char *nh_circuit_error(const nh_circuit *c) {
    (void)c;
    return NULL;
}

/* ------------------------------------- what this device has not, or nobody asks */

double nh_circuit_charge(const nh_circuit *c, nh_time t, int param) {
    return (void)c, (void)t, (void)param, 0;
}
double nh_circuit_torque(const nh_circuit *c, nh_time t, int param) {
    return (void)c, (void)t, (void)param, 0;
}
double nh_circuit_impulse(nh_circuit *c, nh_time t, int param) {
    return (void)c, (void)t, (void)param, 0;
}
bool nh_circuit_half(nh_circuit *c, nh_time t, int high, int low, const nh_half *how) {
    return (void)c, (void)t, (void)high, (void)low, (void)how, false;
}
bool nh_circuit_half_now(const nh_circuit *c, nh_time t, int high, nh_half_now *now) {
    return (void)c, (void)t, (void)high, (void)now, false;
}
void nh_circuit_every_pulse(nh_circuit *c, nh_time t) {
    (void)c, (void)t;
}
void nh_circuit_reset_stats(nh_circuit *c, nh_time t) {
    (void)c, (void)t;
}
void nh_circuit_stats(const nh_circuit *c, nh_time t, nh_net_stats *nets, nh_pin_stats *pins, nh_part_stats *parts,
                      nh_supply_stats *supply) {
    (void)c, (void)t;
    memset(nets, 0, (size_t)nh_board.nets * sizeof *nets);
    memset(pins, 0, (size_t)nh_board.pins * sizeof *pins);
    memset(parts, 0, (size_t)nh_board.parts * sizeof *parts);
    memset(supply, 0, sizeof *supply);
}
void nh_circuit_open(nh_circuit *c, nh_time t, int slot, int net) {
    (void)c, (void)t, (void)slot, (void)net;
}
void nh_circuit_close(nh_circuit *c, nh_time t, int slot, double *min, double *max) {
    (void)c, (void)t, (void)slot;
    *min = *max = 0;
}
double nh_circuit_coulombs(const nh_circuit *c, nh_time t, int part) {
    return (void)c, (void)t, (void)part, 0;
}
double nh_circuit_joules(const nh_circuit *c, nh_time t, int part) {
    return (void)c, (void)t, (void)part, 0;
}
void nh_circuit_trace(nh_circuit *c, nh_time t, int net, bool on) {
    (void)c, (void)t, (void)net, (void)on;
}
void nh_circuit_rest(const nh_circuit *c, nh_time t, int net, void (*point)(void *to, nh_time t, double volts),
                     void *to) {
    (void)c, (void)t, (void)net, (void)point, (void)to;
}
