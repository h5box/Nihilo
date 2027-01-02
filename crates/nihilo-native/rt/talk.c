/* talk.c - transfers as one event, and pulse trains.
 *
 * A port that sends or hears is a talker. When one begins to send, find_ways() follows its wire:
 * it solves the resistors, switches and transistors around the output twice, with the line at rest
 * (a MARK, 1, recessive) and not (a SPACE, 0, dominant), and compares what comes to each input
 * with the levels of that input. A transceiver that passes on what it hears is another
 * such step. The result holds until something on these wires changes.
 *
 * Levels in between leave an input as it was, as the hysteresis of a cell does. How late an edge
 * arrives comes from the capacitances of the pins and Elmore's formula. */
#include "core.h"

#include "nh_math.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* What an input sees of a sender: nothing, everything, everything upside down, or a line that never
 * rises. */
/* FOUGHT: another one drives the same pair, so only what both say comes through. RESTS: a target of SPI or I2S that
 * gets the clock but no data; it reads the level of its pin. */
enum { NOTHING, CLEAN, FLIPPED, LOW, FOUGHT, RESTS };

/* A way is looked at again after this time, because supplies and ramps move. */
#define HOLDS NH_MS
#define LEAK 1e-9 /* S, of every net, so that one that nobody holds is low */

/* A bus transceiver after ISO 11898-2: 2 V between the wires at 60 ohm, 1.5 V at 45 ohm. The inputs
 * lie at 2.5 V behind 25 kohm; 0.9 V is dominant, 0.5 V recessive. An estimate that keeps the limits
 * of the standard. */
#define CAN_HIGH 4.5
#define CAN_LOW 0.5
#define CAN_OHMS 30.0
#define CAN_REST 2.5
#define CAN_REST_OHMS 25e3
#define CAN_DOMINANT 0.9
#define CAN_RECESSIVE 0.5
/* RS-485 after TIA-485: at least 1.5 V at 54 ohm, inputs of 12 kohm, 200 mV each way. The receivers
 * of today take a short or open pair as a mark, so the upper level is -50 mV. */
#define PAIR_VOLTS 3.3
#define PAIR_OHMS 25.0
#define PAIR_LOAD_OHMS 12e3
#define PAIR_MARK (-0.05)
#define PAIR_SPACE (-0.2)
/* USB at full speed after USB 2.0, chapter 7: drivers of 28 to 44 ohm, their resistors included, which
 * let go between packets; receivers that need 200 mV. A mark is what the pull-up of a device makes
 * of the wires, DP above DM. */
#define USB_VOLTS 3.3
#define USB_OHMS 36.0
#define USB_LEVEL 0.2

/* -------------------------------------------------------- what never changes */

/* Which joints end at a node, which pins lie on a net: first[i] to first[i + 1] of `item`. */
typedef struct list {
    int *first, *item;
} list;
static list joints_at, pins_on;
static int *joint_of; /* by element parameter, or -1 */

static void *need(void *memory) {
    if (!memory) {
        nh_die("out of memory");
    }
    return memory;
}

static bool is_joint_end(const void *item, int i, int node) {
    const nh_joint_info *j = (const nh_joint_info *)item + i;
    return j->at[0] == node || j->at[1] == node || j->at[2] == node;
}

static bool is_pin_on(const void *item, int i, int net) {
    return ((const nh_pin_info *)item)[i].net == net;
}

static list make_list(int nodes, const void *items, int count, bool (*belongs)(const void *, int, int)) {
    list l = {need(calloc((size_t)nodes + 2, sizeof(int))), NULL};
    for (int pass = 0; pass < 2; pass++) {
        int n = 0;
        for (int node = 0; node < nodes; node++) {
            l.first[node] = n;
            for (int i = 0; i < count; i++) {
                if (belongs(items, i, node)) {
                    if (pass) {
                        l.item[n] = i;
                    }
                    n++;
                }
            }
        }
        l.first[nodes] = n;
        l.item = pass ? l.item : need(calloc((size_t)n + 1, sizeof(int)));
    }
    return l;
}

void nh_talk_number(void) {
    joints_at = make_list(nh_board.nodes, nh_joints, nh_board.joints, is_joint_end);
    pins_on = make_list(nh_board.nets, nh_pins, nh_board.pins, is_pin_on);
    joint_of = need(malloc(((size_t)nh_board.params + 1) * sizeof(int)));
    for (int i = 0; i < nh_board.params; i++) {
        joint_of[i] = -1;
    }
    for (int i = 0; i < nh_board.joints; i++) {
        for (int k = 0; k < nh_joints[i].params; k++) {
            joint_of[nh_joints[i].param + k] = i;
        }
    }
}

/* ------------------------------------------------------------------- state */

static nh_talker *talker_at(const nh_device *d, int i) {
    return (nh_talker *)((uint8_t *)(uintptr_t)d + nh_at.talkers) + i;
}

/* Which ports have something to say, make edges or read some: one bit each. Of a board with some processors hardly
 * any do at a time, and to look at them all for the next moment took a quarter of the run. Whoever makes a port
 * begin with one of these three calls stirs(); talk_next() takes out those that are done. */
static uint64_t *stirs_at(const nh_device *d) {
    return (uint64_t *)((uint8_t *)(uintptr_t)d + nh_at.stirs);
}
static void stirs(nh_device *d, int i) {
    stirs_at(d)[i / 64] |= 1ull << i % 64;
}
/* The first of them from `i` on, or as many as there are ports. */
static int stirring(const nh_device *d, int i) {
    for (; i < nh_board.talkers; i = (i / 64 + 1) * 64) {
        uint64_t left = stirs_at(d)[i / 64] >> i % 64;
        if (left) {
            return i + __builtin_ctzll(left);
        }
    }
    return nh_board.talkers;
}
static nh_way *way_at(const nh_device *d, int from, int to) {
    return (nh_way *)((uint8_t *)(uintptr_t)d + nh_at.ways) + from * nh_board.talkers + to;
}
static uint8_t *chatty(const nh_device *d) {
    return (uint8_t *)(uintptr_t)d + nh_at.chatty;
}
static nh_touch *touch_at(const nh_device *d, int net) {
    return (nh_touch *)((uint8_t *)(uintptr_t)d + nh_at.touches) + net;
}
static nh_train *train_at(const nh_device *d, int i) {
    return (nh_train *)((uint8_t *)(uintptr_t)d + nh_at.trains) + i;
}
static const uint8_t *outs_of(const nh_device *d) {
    return (const uint8_t *)d + nh_at.outs;
}

static bool is_on(const nh_device *d, int talker) {
    return nh_part_at((nh_device *)(uintptr_t)d, nh_talkers[talker].part)->on;
}
static bool is_fixed(int node) {
    return node < nh_board.nets && nh_fixed[node];
}
static bool is_can(const nh_talker *t) {
    return t->kind == NH_CAN;
}
static bool is_pair(int kind) {
    return kind == NH_CANBUS || kind == NH_RS485 || kind == NH_USBFS;
}
static bool is_usb(const nh_talker *t) {
    return t->kind == NH_USBFS;
}
static bool is_target(const nh_talker *t) {
    return t->kind == NH_SPI && t->pins[3] >= 0;
}

static bool is_sound(const nh_talker *t) {
    return t->kind == NH_I2S;
}
/* What only has to do with its own clock, and not with who else speaks on the wire. */
static bool is_clocked(const nh_talker *t) {
    return t->kind == NH_SPI || is_sound(t);
}
/* Whoever puts out the clock is the controller, and so is every port whose pins the firmware chooses. */
static bool is_ear(const nh_device *d, int i) {
    const nh_talker *t = talker_at(d, i);
    return is_sound(t) && nh_talkers[i].port < NH_CHIP_PORT && nh_pins[t->pins[0]].input;
}

int nh_talk_words(int part, int pin) {
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker_info *t = &nh_talkers[i];
        if (t->part == part && t->kind == NH_I2S && nh_parts[part].model->sound &&
            (t->pins[0] == pin || t->pins[1] == pin || t->pins[3] == pin)) {
            return i;
        }
        if (t->part == part && t->kind == NH_SPI && t->pins[3] >= 0 && nh_parts[part].model->spi &&
            (t->pins[0] == pin || t->pins[1] == pin)) {
            return i;
        }
        if (t->part == part && (t->kind == NH_UART || t->kind == NH_HALF) && nh_parts[part].model->heard &&
            nh_pins[pin].input && (t->pins[0] == pin || t->pins[1] == pin)) {
            return i;
        }
    }
    return -1;
}

static bool is_told(const nh_device *d, int to);

/* A model with edge() whose serial port nobody has set reads characters bit by bit itself. */
static bool reads_bits(const nh_device *d, int port) {
    const nh_talker *t = talker_at(d, port);
    return !t->set && !t->deaf && nh_parts[nh_talkers[port].part].model->edge;
}

bool nh_talk_twice(const nh_device *d, int target) {
    if (!is_clocked(talker_at(d, target))) {
        return reads_bits(d, target) && is_told(d, target);
    }
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *c = talker_at(d, i);
        if (c->clocked && is_clocked(c) && way_at(d, i, target)->how != NOTHING) {
            return true;
        }
    }
    return false;
}

/* Pins through which a port sends, or hears; -1: none. */
static void ends_of(const nh_talker *t, bool sends, int pin[2]) {
    pin[0] = pin[1] = -1;
    if (is_pair(t->kind)) {
        pin[0] = t->pins[0];
        pin[1] = t->pins[1];
        return;
    }
    int count = t->kind == NH_HALF ? 1 : 2;
    for (int i = 0; i < count; i++) {
        int p = t->pins[i];
        if (p < 0) {
            continue;
        }
        bool out = nh_pins[p].sends && (!nh_pins[p].input || t->kind == NH_HALF || i == 0);
        bool in = nh_pins[p].input && (!nh_pins[p].sends || t->kind == NH_HALF || i == 1);
        if (sends ? out : in) {
            pin[0] = p;
            return;
        }
    }
}

/* Every net from which something reaches these pins. Changes there spoil the ways. */
static void listen_around(nh_device *d, const int *pins, int count) {
    static int *stack;
    stack = stack ? stack : need(calloc((size_t)nh_board.nodes + 1, sizeof(int)));
    int n = 0;
    uint8_t *flags = chatty(d);
    for (int i = 0; i < count; i++) {
        if (pins[i] >= 0 && !is_fixed(nh_pins[pins[i]].net) && !flags[nh_pins[pins[i]].net]) {
            flags[stack[n++] = nh_pins[pins[i]].net] = 1;
        }
    }
    while (n) {
        int node = stack[--n];
        for (int k = joints_at.first[node]; k < joints_at.first[node + 1]; k++) {
            const nh_joint_info *j = &nh_joints[joints_at.item[k]];
            for (int e = 0; e < 3; e++) {
                if (j->at[e] >= 0 && !is_fixed(j->at[e]) && !flags[j->at[e]]) {
                    flags[stack[n++] = j->at[e]] = 1;
                }
            }
        }
    }
}

static void begin_talker(nh_device *d, int i) {
    nh_talker *t = talker_at(d, i);
    const nh_talker_info *info = &nh_talkers[i];
    memset(t, 0, sizeof *t);
    t->kind = (uint8_t)info->kind;
    memcpy(t->pins, info->pins, sizeof t->pins);
    t->begins = t->ends = NH_NEVER;
    t->to[0] = t->to[1] = -1;
    t->hears = d->now;
}

/* By net: whether somebody looks at it, by a scenario, a promise or a curve. Until a scenario begins all are. */
static uint64_t *eyed_at(const nh_device *d) {
    return (uint64_t *)((uint8_t *)(uintptr_t)d + nh_at.eyed);
}

void nh_talk_start(nh_device *d) {
    memset(eyed_at(d), 0xff, ((size_t)nh_board.nets / 64 + 1) * sizeof(uint64_t));
    d->wiring = 1;
    for (int i = 0; i < nh_board.talkers; i++) {
        begin_talker(d, i);
        listen_around(d, nh_talkers[i].pins, nh_talkers[i].kind == NH_I2S ? 4 : nh_talkers[i].kind == NH_SPI ? 3 : 2);
    }
}

void nh_talk_pin(nh_device *d, int pin) {
    d->wiring += chatty(d)[nh_pins[pin].net];
}

/* --------------------------------------------------------- wires around a pin */

/* Who puts what on the wires. */
typedef struct source {
    int talker; /* that is a pair, or -1 */
    int pin[2];
    bool space;
} source;

static struct {
    int count, room;
    int *node;
    double *volts[2]; /* at a mark, at a space */
    double *late[2];  /* integral of what is left of the change towards each, V s */
    double **g, *amps, *farads, *answer;
    int *low, *high; /* columns of each row of `g` before and behind which all is 0 */
} here;
static int *place; /* by node: 1 + its number in `here`, or 0 */

static double volts_of(const nh_device *d, int net) {
    return nh_circuit_volts(nh_circuit_at((nh_device *)(uintptr_t)d), nh_time_of(d), net);
}

static double *numbers(double *old, size_t count) {
    free(old);
    return need(calloc(count, sizeof(double)));
}

/* Room for twice as many nets as there were. What is known of them is worked out once they are all found. */
static void make_room(void) {
    size_t room = here.room ? 2 * (size_t)here.room : 64;
    double *all = numbers(here.g ? here.g[0] : NULL, room * room);
    here.node = need(realloc(here.node, room * sizeof(int)));
    here.g = need(realloc(here.g, room * sizeof(double *)));
    here.low = need(realloc(here.low, room * sizeof(int)));
    here.high = need(realloc(here.high, room * sizeof(int)));
    for (size_t i = 0; i < room; i++) {
        here.g[i] = all + i * room;
        here.low[i] = here.high[i] = (int)i;
    }
    for (int i = 0; i < 2; i++) {
        here.volts[i] = numbers(here.volts[i], room);
        here.late[i] = numbers(here.late[i], room);
    }
    here.amps = numbers(here.amps, room);
    here.farads = numbers(here.farads, room);
    here.answer = numbers(here.answer, room);
    here.room = (int)room;
}

static void take_in(int node) {
    if (node < 0 || is_fixed(node) || place[node]) {
        return;
    }
    if (here.count == here.room) {
        make_room();
    }
    here.node[here.count++] = node;
    place[node] = here.count;
}

/* What a resistor or a switch is to pulses: a wire, nothing, or neither of both. */
typedef enum { IS_WIRE, IS_GAP, IS_NEITHER } nh_path;
static nh_path path_through(const nh_device *d, const nh_joint_info *j) {
    const double wire_ohms = 1e6, gap_ohms = 1e8;
    if (j->kind != NH_J_RESISTOR && j->kind != NH_J_SWITCH) {
        return IS_NEITHER;
    }
    const nh_circuit *c = nh_circuit_at((nh_device *)(uintptr_t)d);
    bool open = j->kind == NH_J_SWITCH && nh_circuit_param_now(c, nh_time_of(d), j->param + 2) < 0.5;
    double ohms = nh_circuit_param_now(c, nh_time_of(d), j->param + open);
    return ohms < wire_ohms ? IS_WIRE : ohms >= gap_ohms ? IS_GAP : IS_NEITHER;
}

/* Fills `here.node` with all that hangs together with an output. With a device it is what its pulses reach now, without
 * one also what lies behind open switches. */
static void collect(const nh_device *d, const source *s) {
    place = place ? place : need(calloc((size_t)nh_board.nodes + 1, sizeof(int)));
    for (int i = 0; i < here.count; i++) {
        place[here.node[i]] = 0;
    }
    here.count = 0;
    for (int i = 0; i < 2; i++) {
        if (s->pin[i] >= 0) {
            take_in(nh_pins[s->pin[i]].net);
        }
    }
    for (int i = 0; i < here.count; i++) {
        for (int k = joints_at.first[here.node[i]]; k < joints_at.first[here.node[i] + 1]; k++) {
            const nh_joint_info *j = &nh_joints[joints_at.item[k]];
            for (int e = 0; e < 3 && !(d && path_through(d, j) == IS_GAP); e++) {
                take_in(j->at[e]);
            }
        }
    }
}

/* The voltage at a node; one that is not among these is a supply. */
static double at_node(const nh_device *d, const double *volts, int node) {
    return node < 0 ? 0 : place[node] ? volts[place[node] - 1] : volts_of(d, node);
}

/* A number of row i in column j may be other than 0 from now on. */
static void meet(int i, int j) {
    here.low[i] = j < here.low[i] ? j : here.low[i];
    here.high[i] = j > here.high[i] ? j : here.high[i];
}

/* A conductance between two nodes with a voltage in series: i = g (va - vb - volts). */
static void connect(const nh_device *d, int a, int b, double g, double volts) {
    int i = a < 0 ? 0 : place[a], j = b < 0 ? 0 : place[b];
    if (i) {
        here.g[i - 1][i - 1] += g;
        here.amps[i - 1] += g * volts;
    }
    if (j) {
        here.g[j - 1][j - 1] += g;
        here.amps[j - 1] -= g * volts;
    }
    if (i && j) {
        here.g[i - 1][j - 1] -= g;
        here.g[j - 1][i - 1] -= g;
        meet(i - 1, j - 1);
        meet(j - 1, i - 1);
    } else if (i) {
        here.amps[i - 1] += g * (b < 0 ? 0 : volts_of(d, b));
    } else if (j) {
        here.amps[j - 1] += g * (a < 0 ? 0 : volts_of(d, a));
    }
}

/* From a node to a fixed voltage. */
static void hold(int node, double volts, double siemens) {
    int i = node < 0 ? 0 : place[node];
    if (i) {
        here.g[i - 1][i - 1] += siemens;
        here.amps[i - 1] += siemens * volts;
    }
}

static double supply_of(const nh_device *d, int pin) {
    return nh_pins[pin].supply < 0 ? nh_pins[pin].ideal : volts_of(d, nh_pins[pin].supply);
}

/* A junction that conducts from 0.6 V on. */
static void junction(const nh_device *d, const double *volts, int anode, int cathode) {
    if (at_node(d, volts, anode) - at_node(d, volts, cathode) > 0.6) {
        connect(d, anode, cathode, 1, 0.6);
    }
}

static void add_joint(const nh_device *d, const nh_joint_info *j, const double *volts) {
    const nh_circuit *c = nh_circuit_at((nh_device *)(uintptr_t)d);
    double p[3];
    for (int i = 0; i < 3; i++) {
        p[i] = i < j->params ? nh_circuit_param_now(c, nh_time_of(d), j->param + i) : 0;
    }
    int a = j->at[0], b = j->at[1], s = j->at[2];
    switch ((nh_joint_kind)j->kind) {
    case NH_J_RESISTOR:
        connect(d, a, b, 1 / fmax(p[0], 1e-3), 0);
        break;
    case NH_J_COIL:
        connect(d, a, b, 1 / fmax(p[1], 1e-3), 0);
        break;
    case NH_J_SWITCH:
        connect(d, a, b, 1 / fmax(p[2] >= 0.5 ? p[0] : p[1], 1e-3), 0);
        break;
    case NH_J_SUPPLY:
        connect(d, a, b, 1 / fmax(p[1], 1e-3), p[0]);
        break;
    case NH_J_DIODE:
        junction(d, volts, a, b);
        break;
    case NH_J_NMOS:
    case NH_J_PMOS: {
        /* drain, gate, source */
        double sign = j->kind == NH_J_NMOS ? 1 : -1;
        double vd = sign * at_node(d, volts, a), vg = sign * at_node(d, volts, b), vs = sign * at_node(d, volts, s);
        double over = vg - fmin(vd, vs) - p[0];
        if (over > 0) {
            connect(d, a, s, p[1] * over, 0);
        }
        junction(d, volts, sign > 0 ? s : a, sign > 0 ? a : s);
        break;
    }
    }
}

/* By talker, whether something is passed on to it, so that the driver of a pair is on: as find_drivers() has seen it
 * last. */
static bool *driven;
/* By pin, how many ports send there. */
static int *sends_at;

static void find_drivers(const nh_device *d) {
    driven = driven ? driven : need(calloc((size_t)nh_board.talkers + 1, sizeof(bool)));
    sends_at = sends_at ? sends_at : need(malloc(((size_t)nh_board.pins + 1) * sizeof(int)));
    memset(sends_at, 0, ((size_t)nh_board.pins + 1) * sizeof(int));
    for (int i = 0; i < nh_board.talkers; i++) {
        driven[i] = talker_at(d, i)->sending;
    }
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        int pin[2];
        ends_of(t, true, pin);
        for (int k = 0; k < 2 && t->kind && is_on(d, i); k++) {
            if (t->to[k] >= 0) {
                driven[t->to[k]] = true;
            }
            if (pin[k] >= 0) {
                sends_at[pin[k]]++;
            }
        }
    }
}

/* Whether a switch is the output stage of a transceiver which says something of its own on the pair. In the circuit
 * the switches hold the level at rest; here add_pairs() stands for them. */
static bool is_stage(const nh_device *d, const source *s, const nh_joint_info *j) {
    if (j->kind != NH_J_SWITCH) {
        return false;
    }
    const nh_part_info *info = &nh_parts[j->part];
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        if (!is_pair(t->kind) || t->kind == NH_USBFS || !is_on(d, i)) {
            continue;
        }
        for (int k = 0; k < 2; k++) {
            int net = t->pins[k] < 0 ? -1 : nh_pins[t->pins[k]].net;
            if (net >= 0 && (j->at[0] == net || j->at[1] == net)) {
                return i == s->talker || (t->kind == NH_RS485 && driven[i]);
            }
        }
    }
    return false;
}

static void add_pairs(const nh_device *d, const source *s) {
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        if (!is_pair(t->kind) || !is_on(d, i)) {
            continue;
        }
        int a = t->pins[0] < 0 ? -1 : nh_pins[t->pins[0]].net, b = t->pins[1] < 0 ? -1 : nh_pins[t->pins[1]].net;
        bool space = i == s->talker && s->space;
        if (t->kind == NH_CANBUS) {
            hold(a, space ? CAN_HIGH : CAN_REST, 1 / (space ? CAN_OHMS : CAN_REST_OHMS));
            hold(b, space ? CAN_LOW : CAN_REST, 1 / (space ? CAN_OHMS : CAN_REST_OHMS));
        } else if (t->kind == NH_USBFS) {
            if (i == s->talker) {
                hold(a, space ? 0 : USB_VOLTS, 1 / USB_OHMS);
                hold(b, space ? USB_VOLTS : 0, 1 / USB_OHMS);
            }
        } else if (i == s->talker || driven[i]) {
            hold(a, space ? 0 : PAIR_VOLTS, 1 / PAIR_OHMS);
            hold(b, space ? PAIR_VOLTS : 0, 1 / PAIR_OHMS);
        } else {
            hold(a, 0, 1 / PAIR_LOAD_OHMS);
            hold(b, 0, 1 / PAIR_LOAD_OHMS);
        }
    }
}

static void add_pins(const nh_device *d, const source *s, int net) {
    for (int k = pins_on.first[net]; k < pins_on.first[net + 1]; k++) {
        int pin = pins_on.item[k];
        const nh_pin_info *info = &nh_pins[pin];
        int told = outs_of(d)[pin], out = told & 3, pull = told >> 2 & 3;
        here.farads[place[net] - 1] += info->farads;
        if (s->talker < 0 && pin == s->pin[0]) {
            out = s->space ? NH_LOW : info->open_drain ? NH_Z : NH_HIGH;
        }
        if (out != NH_Z) {
            hold(net, out == NH_HIGH ? supply_of(d, pin) : 0, info->drive);
        }
        if (pull != NH_Z) {
            hold(net, pull == NH_HIGH ? supply_of(d, pin) : 0, info->pull);
        }
    }
    const nh_touch *touch = touch_at(d, net);
    if (touch->siemens > 0) {
        hold(net, touch->volts, touch->siemens);
    }
}

static void assemble(const nh_device *d, const source *s, const double *volts) {
    for (int i = 0; i < here.count; i++) {
        memset(here.g[i] + here.low[i], 0, (size_t)(here.high[i] + 1 - here.low[i]) * sizeof(double));
        here.low[i] = here.high[i] = i;
        here.g[i][i] = LEAK;
        here.amps[i] = here.farads[i] = 0;
    }
    for (int i = 0; i < here.count; i++) {
        int node = here.node[i];
        for (int k = joints_at.first[node]; k < joints_at.first[node + 1]; k++) {
            const nh_joint_info *j = &nh_joints[joints_at.item[k]];
            /* Each joint once: from the first of its ends that is among these. */
            int first = -1;
            for (int e = 0; e < 3 && first < 0; e++) {
                first = j->at[e] >= 0 && place[j->at[e]] ? j->at[e] : -1;
            }
            if (first == node && !is_stage(d, s, j)) {
                add_joint(d, j, volts);
            }
        }
        if (node < nh_board.nets) {
            add_pins(d, s, node);
        }
    }
    add_pairs(d, s);
}

/* Solves g x = b; g is symmetric and positive, and its lower half is taken apart in place the first
 * time. collect() goes from node to node, so on a line with many boards only those meet that it has found soon after
 * each other. What lies further from the diagonal than anything of the rows above is 0 and stays so. */
static void factor(void) {
    for (int k = 0, last = 0; k < here.count; k++) {
        last = here.high[k] > last ? here.high[k] : last;
        here.high[k] = last;
        for (int i = k + 1; i <= last; i++) {
            here.low[i] = k < here.low[i] ? k : here.low[i];
            double f = here.g[i][k] / here.g[k][k];
            for (int j = k + 1; f != 0 && j <= last; j++) {
                here.g[i][j] -= f * here.g[k][j];
            }
            here.g[i][k] = f;
        }
    }
}
static void solve(double *x) {
    for (int k = 0; k < here.count; k++) {
        for (int i = k + 1; i <= here.high[k]; i++) {
            x[i] -= here.g[i][k] * x[k];
        }
    }
    for (int i = here.count - 1; i >= 0; i--) {
        for (int j = i + 1; j <= here.high[i]; j++) {
            x[i] -= here.g[i][j] * x[j];
        }
        x[i] /= here.g[i][i];
    }
}

/* Transistors and diodes change the wires they lie on, so it goes round until nothing moves. */
static void settle(const nh_device *d, const source *s, double *volts) {
    enum { ROUNDS = 40 };
    for (int round = 0; round < ROUNDS; round++) {
        double moved = 0, *x = here.answer;
        assemble(d, s, volts);
        factor();
        memcpy(x, here.amps, (size_t)here.count * sizeof(double));
        solve(x);
        for (int i = 0; i < here.count; i++) {
            /* Half steps later on: a transistor that switches itself off would swing for ever. */
            double next = round < ROUNDS / 4 ? x[i] : (x[i] + volts[i]) / 2;
            moved = fmax(moved, fabs(next - volts[i]));
            volts[i] = next;
        }
        if (moved < 1e-3) {
            break;
        }
    }
}

/* Fills `here`: the wires around an output, at a mark and at a space. */
static void look_around(const nh_device *d, source s) {
    collect(NULL, &s);
    find_drivers(d);
    for (int space = 0; space < 2; space++) {
        s.space = space;
        for (int i = 0; i < here.count; i++) {
            here.volts[space][i] = space ? here.volts[0][i] : 0;
        }
        settle(d, &s, here.volts[space]);
        for (int i = 0; i < here.count; i++) {
            here.late[space][i] = here.farads[i];
        }
        if (space) {
            /* The matrix of the space is still there; that of the mark comes again after it. */
            for (int i = 0; i < here.count; i++) {
                here.late[1][i] *= here.volts[0][i] - here.volts[1][i];
            }
            solve(here.late[1]);
        }
    }
    s.space = false;
    assemble(d, &s, here.volts[0]);
    factor();
    for (int i = 0; i < here.count; i++) {
        here.late[0][i] = here.farads[i] * (here.volts[1][i] - here.volts[0][i]);
    }
    solve(here.late[0]);
}

/* The limit of the leakage in a datasheet is no matter here, what is usual is: an input that leaks some 50 nA is moved
 * by a volt behind this resistance, S. */
#define TOO_WEAK 50e-9

bool nh_talk_hangs(const nh_device *d, int pin) {
    source s = {-1, {-1, -1}, false};
    const nh_pin_info *info = &nh_pins[pin];
    if (is_fixed(info->net)) {
        return false;
    }
    s.pin[1] = pin; /* where to begin; nobody sends */
    collect(NULL, &s);
    for (int i = 0; i < here.count; i++) {
        if (nh_unsure[here.node[i]]) {
            return false;
        }
    }
    find_drivers(d);
    double *volts = here.volts[0], *ohms = here.answer;
    int at = place[info->net] - 1;
    memset(volts, 0, (size_t)here.count * sizeof(double));
    settle(d, &s, volts);
    assemble(d, &s, volts);
    factor();
    memset(ohms, 0, (size_t)here.count * sizeof(double));
    ohms[at] = 1;
    solve(ohms);
    if (1 / ohms[at] - here.count * LEAK < TOO_WEAK) {
        return true;
    }
    double supply = supply_of(d, pin);
    return volts[at] > info->down_ratio * supply + info->down_volts &&
           volts[at] < info->up_ratio * supply + info->up_volts;
}

/* What one input, or a pair of them, sees: volts at a mark and at a space, and the levels. */
typedef struct view {
    double volts[2], late[2];
    double up, down;
} view;

/* False if none of its pins is on these wires. */
static bool view_of(const nh_device *d, int kind, const int pin[2], view *v) {
    int at[2] = {-1, -1};
    for (int i = 0; i < 2; i++) {
        at[i] = pin[i] < 0 ? -1 : place[nh_pins[pin[i]].net] - 1;
    }
    if (at[0] < 0 && at[1] < 0) {
        return false;
    }
    for (int space = 0; space < 2; space++) {
        double volts[2], late[2] = {0, 0};
        for (int i = 0; i < 2; i++) {
            double open = kind == NH_CANBUS ? CAN_REST : 0;
            volts[i] = at[i] >= 0 ? here.volts[space][at[i]] : pin[i] >= 0 ? volts_of(d, nh_pins[pin[i]].net) : open;
            late[i] = at[i] >= 0 ? here.late[space][at[i]] : 0;
        }
        bool pair = is_pair(kind);
        v->volts[space] = pair ? volts[0] - volts[1] : volts[0];
        v->late[space] = pair ? late[0] - late[1] : late[0];
    }
    if (kind == NH_CANBUS) {
        /* A dominant pair is a space. */
        for (int space = 0; space < 2; space++) {
            v->volts[space] = -v->volts[space];
            v->late[space] = -v->late[space];
        }
        v->up = -CAN_RECESSIVE;
        v->down = -CAN_DOMINANT;
    } else if (kind == NH_RS485) {
        v->up = PAIR_MARK;
        v->down = PAIR_SPACE;
    } else if (kind == NH_USBFS) {
        v->up = USB_LEVEL;
        v->down = -USB_LEVEL;
    } else {
        const nh_pin_info *info = &nh_pins[pin[0]];
        double supply = supply_of(d, pin[0]);
        v->up = info->up_ratio * supply + info->up_volts;
        v->down = info->down_ratio * supply + info->down_volts;
    }
    return true;
}

/* Seconds until a voltage on its way passes a level; `late` is the integral of what is left of the
 * change, which makes its time constant. */
static double passes(double from, double to, double late, double level) {
    double change = from - to, left = level - to;
    if (change == 0 || left / change <= 0 || left / change >= 1) {
        return 0;
    }
    return -late / change * nh_log(left / change);
}

static uint32_t in_ps(double seconds) {
    double ps = fmax(seconds, 0) * 1e12;
    return ps < 1e9 ? (uint32_t)ps : 1000000000u;
}

static nh_way seen(const view *v) {
    double mark = v->volts[0], space = v->volts[1];
    nh_way w = {.how = NOTHING};
    /* Between the levels it stays as it was. */
    bool high = mark >= v->up || space >= v->up, low = mark <= v->down || space <= v->down;
    if (!low) {
        return w;
    }
    if (!high) {
        w.how = LOW;
        return w;
    }
    bool flipped = space > mark;
    w.how = flipped ? FLIPPED : CLEAN;
    w.space = in_ps(passes(mark, space, v->late[1], flipped ? v->up : v->down));
    w.mark = in_ps(passes(space, mark, v->late[0], flipped ? v->down : v->up));
    return w;
}

/* ---------------------------------------------------------------------- ways */

static bool same_language(int a, int b) {
    bool serial = (a == NH_UART || a == NH_HALF) && (b == NH_UART || b == NH_HALF);
    return a && (a == b || serial);
}

static uint32_t sum(uint32_t a, uint64_t b) {
    uint64_t s = a + b;
    return s < 1000000000u ? (uint32_t)s : 1000000000u;
}

static nh_way behind(nh_way first, nh_way then, nh_time delay) {
    if (then.how == NOTHING || then.how == LOW) {
        return then;
    }
    then.how = first.how == FOUGHT || then.how == FOUGHT ? FOUGHT : first.how == then.how ? CLEAN : FLIPPED;
    then.mark = sum(then.mark, first.mark + delay);
    then.space = sum(then.space, first.space + delay);
    return then;
}

static source output_of(const nh_device *d, int talker) {
    const nh_talker *t = talker_at(d, talker);
    source s = {is_pair(t->kind) ? talker : -1, {-1, -1}, false};
    ends_of(t, true, s.pin);
    return s;
}

static bool is_serial(int kind) {
    return kind == NH_UART || kind == NH_HALF;
}

/* A port whose model knows edges only, where none can be made. */
static void says_edges(nh_device *d, int from, int to) {
    static const char format[] = "`%s` sends whole frames here, but this part reads the edges of its wire";
    int part = nh_talkers[to].part;
    if (nh_first_time(d, part, format)) {
        char text[300];
        int n = snprintf(text, sizeof text, format, nh_parts[nh_talkers[from].part].path);
        nh_write_line(d, nh_time_of(d), part, true, text, n < (int)sizeof text ? (size_t)n : sizeof text - 1);
    }
}

/* Whether the port of this pin takes messages, or passes them on. A transceiver that sleeps passes nothing on at any
 * of its ports, and is woken by edges. */
static bool takes_messages(const nh_device *d, int pin) {
    const nh_part_info *info = &nh_parts[nh_pins[pin].part];
    bool passes = false;
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        passes |= talker_at(d, i)->to[0] >= 0 || talker_at(d, i)->to[1] >= 0;
    }
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        int in[2];
        ends_of(t, false, in);
        bool knows = is_sound(t)         ? info->model->sound != NULL
                     : t->kind == NH_SPI ? info->model->spi != NULL
                                         : info->model->heard != NULL;
        if (t->kind && in[0] == pin && ((t->relays && passes) || knows)) {
            return true;
        }
    }
    return false;
}

/* Whether somebody on the wires of the last look_around() reads the edges that come from port `out`. */
static bool wants_edges(nh_device *d, int out) {
    for (int i = 0; i < here.count; i++) {
        int node = here.node[i];
        for (int k = node < nh_board.nets ? pins_on.first[node] : 0;
             node < nh_board.nets && k < pins_on.first[node + 1]; k++) {
            int pin = pins_on.item[k], alone[2] = {pin, -1};
            const nh_pin_info *info = &nh_pins[pin];
            const nh_model *m = nh_parts[info->part].model;
            view v;
            if (info->part != nh_talkers[out].part && info->input && m && m->edge && nh_part_at(d, info->part)->on &&
                !takes_messages(d, pin) && view_of(d, NH_UART, alone, &v) && seen(&v).how != NOTHING) {
                return true;
            }
        }
    }
    return false;
}

/* Whether another transceiver drives the wires of the last look_around(), as port `out` does. */
static bool is_fought(const nh_device *d, int out) {
    if (talker_at(d, out)->kind != NH_RS485) {
        return false;
    }
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        int into = t->to[0] >= 0 ? t->to[0] : t->to[1], pin[2];
        if (into < 0 || into == out || !is_on(d, i) || talker_at(d, into)->kind != NH_RS485) {
            continue;
        }
        ends_of(talker_at(d, into), true, pin);
        if (pin[0] >= 0 && pin[1] >= 0 && place[nh_pins[pin[0]].net] > 0 && place[nh_pins[pin[1]].net] > 0) {
            return true;
        }
    }
    return false;
}

/* Whether nobody but port `out` sends on the wires of the last look_around(). */
static bool sends_alone(const nh_device *d, int out) {
    int own[2];
    ends_of(talker_at(d, out), true, own);
    for (int i = 0; i < here.count; i++) {
        int node = here.node[i];
        for (int k = node < nh_board.nets ? pins_on.first[node] : 0;
             node < nh_board.nets && k < pins_on.first[node + 1]; k++) {
            int pin = pins_on.item[k];
            if (sends_at[pin] > (pin == own[0] || pin == own[1])) {
                return false;
            }
        }
    }
    return true;
}

/* From one that sends to all who hear it, through whoever passes it on. */
static void find_ways(nh_device *d, int from) {
    struct {
        int talker;
        nh_way way;
    } todo[nh_board.talkers + 1]; /* each of them once */
    int count = 1, done = 0;
    todo[0].talker = from;
    todo[0].way = (nh_way){.how = CLEAN};
    for (int i = 0; i < nh_board.talkers; i++) {
        *way_at(d, from, i) = (nh_way){.how = NOTHING};
    }
    talker_at(d, from)->edges = 0;
    for (; done < count; done++) {
        int out = todo[done].talker;
        if (!is_on(d, out)) {
            continue;
        }
        look_around(d, output_of(d, out));
        bool serial = is_serial(talker_at(d, out)->kind), fought = is_fought(d, out);
        if (serial && (d->exact || wants_edges(d, out))) {
            way_at(d, from, out)->aloud = todo[done].way.how;
            way_at(d, from, out)->alone = sends_alone(d, out);
        }
        for (int i = 0; i < nh_board.talkers; i++) {
            const nh_talker *t = talker_at(d, i);
            int in[2], own[2];
            view v;
            bool passes_on = t->relays;
            if (!same_language(talker_at(d, out)->kind, t->kind) || !is_on(d, i)) {
                continue;
            }
            ends_of(t, false, in);
            ends_of(t, true, own);
            /* Half duplex does not hear itself; a controller of CAN reads back what it sends, also on the same pin. */
            if ((i == out && in[0] == own[0] && !passes_on && !is_can(t)) || !view_of(d, t->kind, in, &v)) {
                continue;
            }
            nh_way own_way = seen(&v);
            own_way.how = fought && own_way.how == NOTHING ? FOUGHT : own_way.how;
            nh_way w = behind(todo[done].way, own_way, 0);
            for (int k = 0; k < 2; k++) {
                bool known = t->to[k] < 0 || w.how == NOTHING || w.how == LOW;
                for (int j = 0; j < count; j++) {
                    known |= todo[j].talker == t->to[k];
                }
                if (!known) {
                    todo[count].talker = t->to[k];
                    todo[count++].way = behind(w, (nh_way){.how = CLEAN}, t->later[k]);
                }
            }
            way_at(d, from, i)->through = passes_on && w.how != NOTHING;
            if (!passes_on && w.how != NOTHING) {
                if (!nh_parts[nh_talkers[i].part].model->heard) {
                    if (!serial) {
                        talker_at(d, from)->edges = i + 1;
                    }
                    continue;
                }
                w.aloud = way_at(d, from, i)->aloud;
                w.alone = way_at(d, from, i)->alone;
                *way_at(d, from, i) = w;
            }
        }
    }
}

static nh_way straight(nh_device *d, int from, int to) {
    view v;
    source s = {-1, {from, -1}, false};
    int in[2] = {to, -1};
    if (from < 0 || to < 0) {
        return (nh_way){.how = NOTHING};
    }
    look_around(d, s);
    if (!view_of(d, NH_UART, in, &v)) {
        return (nh_way){.how = NOTHING};
    }
    return seen(&v);
}

static uint32_t latest(nh_way w) {
    return w.mark > w.space ? w.mark : w.space;
}

/* From a controller of SPI or I2S to its targets, and back. The way back has the delay of the clock in
 * it, that to the target the difference between clock and data. Without the word select of I2S a target
 * does not know a frame when it sees one. */
static void find_targets(nh_device *d, int from) {
    const nh_talker *c = talker_at(d, from);
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        nh_way none = {.how = NOTHING}, *to = way_at(d, from, i), *back = way_at(d, i, from);
        *to = *back = none;
        if (i == from || t->kind != c->kind || (!is_target(t) && !is_ear(d, i)) || !is_on(d, i)) {
            continue;
        }
        nh_way clock = straight(d, c->pins[0], t->pins[0]);
        if (clock.how != CLEAN || (is_sound(t) && straight(d, c->pins[3], t->pins[3]).how != CLEAN)) {
            continue;
        }
        nh_way data = straight(d, c->pins[1], t->pins[1]), answer = straight(d, t->pins[2], c->pins[2]);
        uint32_t late = latest(data), first = clock.mark < clock.space ? clock.mark : clock.space;
        data.mark = data.space = late > first ? late - first : 0;
        /* A target hears something as soon as there is a clock. */
        data.how = data.how == NOTHING ? RESTS : data.how;
        *to = data;
        answer.mark = answer.space = sum(latest(answer), latest(clock));
        *back = answer;
    }
    source sck = {-1, {c->pins[0], -1}, false};
    if (c->pins[0] < 0) {
        return;
    }
    look_around(d, sck);
    if (d->exact || wants_edges(d, from)) {
        way_at(d, from, from)->aloud = CLEAN;
    }
}

static void know_ways(nh_device *d, int from) {
    nh_talker *t = talker_at(d, from);
    nh_time now = nh_time_of(d);
    if (t->wiring == d->wiring && now < t->known) {
        return;
    }
    if (is_clocked(t)) {
        find_targets(d, from);
    } else {
        find_ways(d, from);
    }
    t->wiring = d->wiring;
    t->known = now + HOLDS;
}

/* ---------------------------------------------------------------- lengths */

/* Bits of a frame up to the end of what is stuffed. */
typedef struct bits {
    int count, stuffed, same;
    int last;
    uint32_t crc;
} bits;

static void add_bits(bits *b, uint32_t value, int count) {
    for (int i = count - 1; i >= 0; i--) {
        int bit = value >> i & 1;
        b->crc = (b->crc << 1 ^ ((b->crc >> 14 & 1) != (uint32_t)bit ? 0x4599u : 0)) & 0x7fff;
        b->same = bit == b->last ? b->same + 1 : 1;
        b->last = bit;
        b->count++;
        if (b->same == 5) {
            b->stuffed++;
            b->same = 1;
            b->last = !bit;
        }
    }
}

static int fd_code(int length) {
    static const uint8_t longer[] = {12, 16, 20, 24, 32, 48, 64};
    for (int i = 0; i < 7; i++) {
        if (length == longer[i]) {
            return 9 + i;
        }
    }
    return length;
}

/* How long a frame of ISO 11898-1 takes, from the first bit to the end of the last field, without
 * the three bits before the next. `slow` and `fast`: bits of each phase; `acked`: slow bits up
 * to the one with the acknowledge. */
typedef struct frame {
    int slow, fast, acked;
} frame;

static frame measure(const nh_msg *m) {
    bits b = {.last = -1};
    bool fd = m->flags & NH_FD, extended = m->flags & NH_EXTENDED, remote = m->flags & NH_REMOTE && !fd;
    add_bits(&b, 0, 1);
    if (extended) {
        add_bits(&b, m->id >> 18 & 0x7ff, 11);
        add_bits(&b, 3, 2); /* SRR, IDE */
        add_bits(&b, m->id & 0x3ffff, 18);
        add_bits(&b, remote, 1);
        if (!fd) {
            add_bits(&b, 0, 1); /* reserved */
        }
    } else {
        add_bits(&b, m->id & 0x7ff, 11);
        add_bits(&b, remote, 1);
        add_bits(&b, 0, 1); /* IDE */
    }
    int quick = 0;
    if (fd) {
        add_bits(&b, 2, 2); /* FDF, reserved */
        add_bits(&b, m->fast_ps != 0, 1);
        quick = b.count + b.stuffed;
        add_bits(&b, 0, 1); /* error state */
    } else {
        add_bits(&b, 0, 1);
    }
    add_bits(&b, (uint32_t)(fd ? fd_code(m->length) : m->length), 4);
    for (int i = 0; !remote && i < m->length; i++) {
        add_bits(&b, m->data[i], 8);
    }
    enum { AFTER = 9 }; /* acknowledge, its delimiter, end of frame */
    if (!fd) {
        add_bits(&b, b.crc, 15);
        int all = b.count + b.stuffed + 1;
        return (frame){all + AFTER, 0, all + 1};
    }
    /* Count of stuffed bits, checksum, fixed stuffing, delimiter. */
    int check = m->length > 16 ? 4 + 21 + 7 : 4 + 17 + 6, all = b.count + b.stuffed + check + 1;
    if (!m->fast_ps) {
        return (frame){all + AFTER, 0, all + 1};
    }
    return (frame){quick + AFTER, all - quick, quick + 1};
}

/* The same for a packet of USB: a zero follows after six ones, which count from the end of SYNC. */
typedef struct wire_bits {
    int count, ones;
    uint32_t crc;
} wire_bits;

/* `poly` is that of the checksum, turned round because the lowest bit goes first; 0: none. */
static void add_low_first(wire_bits *b, uint32_t value, int count, uint32_t poly) {
    for (int i = 0; i < count; i++) {
        uint32_t bit = value >> i & 1;
        b->crc = b->crc >> 1 ^ ((b->crc ^ bit) & 1 ? poly : 0);
        b->count++;
        b->ones = bit ? b->ones + 1 : 0;
        if (b->ones == 6) {
            b->count++;
            b->ones = 0;
        }
    }
}

static int packet_bits(const nh_msg *m) {
    enum { SYNC = 8, END = 3 };
    wire_bits b = {.ones = 1};
    add_low_first(&b, m->id & 0xff, 8, 0);
    if ((m->id & 3) == 1) {
        b.crc = 0x1f;
        add_low_first(&b, m->id >> 8 & 0x7ff, 11, 0x14);
        add_low_first(&b, ~b.crc & 0x1f, 5, 0);
    } else if ((m->id & 3) == 3) {
        b.crc = 0xffff;
        for (int i = 0; i < m->length; i++) {
            add_low_first(&b, m->data[i], 8, 0xa001);
        }
        add_low_first(&b, ~b.crc & 0xffff, 16, 0);
    }
    return SYNC + b.count + END;
}

/* USB 2.0, 7.1.18: between two packets there are 2 bits, and an answer comes after 6.5 at the
 * latest. */
#define USB_PAUSE 3

static int bits_of(const nh_msg *m) {
    return m->bits ? m->bits : 8;
}

static nh_time length_of(const nh_talker *t, const nh_msg *m) {
    if (is_clocked(t)) {
        return (nh_time)m->bit_ps * (nh_time)bits_of(m) * (is_sound(t) ? 2 : 1);
    }
    if (is_can(t)) {
        frame f = measure(m);
        return (nh_time)f.slow * m->bit_ps + (nh_time)f.fast * m->fast_ps;
    }
    if (is_usb(t)) {
        return (nh_time)packet_bits(m) * m->bit_ps;
    }
    int all = 1 + bits_of(m) + ((m->flags & (NH_EVEN | NH_ODD)) != 0) + (m->flags & NH_STOP2 ? 2 : 1);
    return (nh_time)m->bit_ps * (nh_time)all;
}

/* ---------------------------------------------------------- serial characters */

/* A line as levels: up to the first turn it is `first`, then each turns it over. */
typedef struct wave {
    bool first;
    int count;
    double turn[16];
} wave;

static void turn_to(wave *w, bool level, double at) {
    bool now = w->first ^ (w->count & 1);
    if (level == now) {
        return;
    }
    /* An edge that is overtaken by the next is none. */
    if (w->count && at <= w->turn[w->count - 1]) {
        w->count--;
    } else {
        w->turn[w->count++] = at;
    }
}

static bool level_at(const wave *w, double t) {
    int i = 0;
    while (i < w->count && w->turn[i] <= t) {
        i++;
    }
    return w->first ^ (i & 1);
}

static int parity_of(uint32_t value, int bits, uint8_t flags) {
    int odd = (flags & NH_ODD) != 0;
    for (int i = 0; i < bits; i++) {
        odd ^= value >> i & 1;
    }
    return odd;
}

/* Start, data, parity and one stop bit, the first one lowest; `count` says how many. */
static uint32_t levels_of(const nh_msg *m, int *count) {
    int bits = bits_of(m), parity = (m->flags & (NH_EVEN | NH_ODD)) != 0;
    uint32_t value = nh_value(m) & ((1u << bits) - 1), stop = 1u << (bits + parity + 1);
    *count = bits + parity + 2;
    if (m->flags & NH_BREAK) {
        return stop;
    }
    return stop | value << 1 | (parity ? (uint32_t)parity_of(value, bits, m->flags) << (bits + 1) : 0);
}

static wave wave_of(const nh_msg *m, nh_way way) {
    bool upright = way.how != FLIPPED;
    wave w = {.first = upright};
    double t = 0;
    int count;
    uint32_t levels = levels_of(m, &count);
    for (int i = 0; i < count; i++, t += m->bit_ps) {
        bool level = levels >> i & 1;
        turn_to(&w, level == upright, t + (level ? way.mark : way.space));
    }
    return w;
}

/* What a receiver makes of its samples, one in the middle of each bit from the first one of data on
 * to the first stop bit. */
static nh_msg character_of(const nh_msg *as, uint32_t samples) {
    int count = bits_of(as), parity = (as->flags & (NH_EVEN | NH_ODD)) != 0;
    uint32_t value = samples & ((1u << count) - 1);
    bool stop = samples >> (count + parity) & 1;
    bool wrong = parity && (int)(samples >> count & 1) != parity_of(value, count, as->flags);
    nh_msg m = nh_spi_word(value, count, as->bit_ps, as->flags & (NH_EVEN | NH_ODD | NH_STOP2));
    m.length = count > 8 ? 2 : 1;
    m.flags |= (uint8_t)((!stop || wrong ? NH_BAD : 0) | (!stop && !value ? NH_BREAK : 0));
    return m;
}

/* The next character that a receiver finds in the line after `from`. False: there is none. `low`: it takes a line that
 * is low there for a start bit. */
static bool receive(const wave *w, const nh_msg *as, double *from, bool low, nh_msg *out) {
    double bit = as->bit_ps, start = low && !level_at(w, *from) && !level_at(w, *from + bit / 2) ? *from : -1;
    int count = bits_of(as), parity = (as->flags & (NH_EVEN | NH_ODD)) != 0;
    for (int i = 0; start < 0 && i < w->count; i++) {
        bool falls = !(w->first ^ (~i & 1));
        if (falls && w->turn[i] >= *from && !level_at(w, w->turn[i] + bit / 2)) {
            start = w->turn[i];
        }
    }
    if (start < 0) {
        return false;
    }
    uint32_t samples = 0;
    int last = count + parity;
    for (int i = 0; i <= last; i++) {
        samples |= (uint32_t)level_at(w, start + (i + 1.5) * bit) << i;
    }
    *out = character_of(as, samples);
    *from = start + (last + 1.5) * bit;
    return true;
}

/* ------------------------------------------------------------------ callbacks */

static void tell(nh_device *d, int to, const nh_msg *m) {
    int part = nh_talkers[to].part;
    const nh_model *model = nh_parts[part].model;
    if (!model->heard || !nh_part_at(d, part)->on) {
        return;
    }
    nh_saw_it(d, NH_TALK, NH_SAW_HEARD, part, nh_talkers[to].port);
    nh_enter(part, "heard()");
    model->heard(nh_part_at(d, part), nh_state_at(d, part), nh_talkers[to].port, m);
    nh_core_settle(d, part);
}

static void tell_sent(nh_device *d, int from, const nh_msg *m, bool good) {
    int part = nh_talkers[from].part;
    const nh_model *model = nh_parts[part].model;
    if (!model->sent || !nh_part_at(d, part)->on) {
        return;
    }
    nh_saw_it(d, NH_TALK, NH_SAW_SENT, part, nh_talkers[from].port);
    nh_enter(part, "sent()");
    model->sent(nh_part_at(d, part), nh_state_at(d, part), nh_talkers[from].port, m, good);
    nh_core_settle(d, part);
}

static uint32_t ask_target(nh_device *d, int to, uint32_t in, int bits) {
    int part = nh_talkers[to].part;
    const nh_model *model = nh_parts[part].model;
    if (!model->spi || !nh_part_at(d, part)->on) {
        return UINT32_MAX;
    }
    nh_saw_it(d, NH_TALK, NH_SAW_SPI, part, bits);
    nh_enter(part, "spi()");
    uint32_t out = model->spi(nh_part_at(d, part), nh_state_at(d, part), nh_talkers[to].port, in, bits);
    nh_core_settle(d, part);
    return out;
}

static void complain(nh_device *d, int talker, const char *format, double a, double b) {
    int part = nh_talkers[talker].part;
    if (nh_first_time(d, part, format)) {
        char text[300];
        snprintf(text, sizeof text, format, a, b);
        nh_write_line(d, nh_time_of(d), part, true, text, strlen(text));
    }
}

static void check_speed(nh_device *d, int to, uint32_t bit_ps) {
    double most = nh_talkers[to].max_hertz, hertz = 1e12 / bit_ps;
    if (most > 0 && hertz > 1.05 * most) {
        complain(d, to, "the clock runs at %.0f kHz; this part takes no more than %.0f kHz", hertz * 1e-3, most * 1e-3);
    }
}

/* A part that hears nonsense because its port is set to another rate cannot know that; whoever looks for the reason
 * why the device is silent should. Terminals and their like say it themselves, but not when the characters are too
 * short for them to be seen: then they hear `nothing`. Zeros at a lower rate are how a break is sent. */
static void tell_rates(nh_device *d, int to, const nh_msg *as, const nh_msg *m, bool nothing) {
    static const char *const FORMAT = "its serial input %s listens with %.0f baud, but what comes has %.0f baud";
    const nh_talker_info *info = &nh_talkers[to];
    double off = (double)as->bit_ps / m->bit_ps - 1;
    int pin[2];
    if ((nh_parts[info->part].harness && !nothing) || !nh_value(m) || fabs(off) < 0.03 ||
        !nh_first_time(d, info->part, FORMAT)) {
        return;
    }
    ends_of(talker_at(d, to), false, pin);
    char text[200];
    snprintf(text, sizeof text, FORMAT, pin[0] < 0 ? "" : nh_pins[pin[0]].name, 1e12 / as->bit_ps, 1e12 / m->bit_ps);
    nh_write_line(d, nh_time_of(d), info->part, false, text, strlen(text));
}

static void deliver_character(nh_device *d, int from, int to, const nh_msg *m, bool damaged) {
    const nh_talker *t = talker_at(d, to);
    nh_way way = *way_at(d, from, to);
    /* Of two that fight for a pair one alone says nothing: at its spaces the wires lie between the levels. */
    if (way.how == NOTHING || t->deaf ||
        (way.how == FOUGHT && (!talker_at(d, from)->meets || talker_at(d, from)->yields))) {
        return;
    }
    nh_msg as = t->set ? t->as : *m, out;
    if (way.how == LOW) {
        out = nh_spi_word(0, bits_of(&as), as.bit_ps, NH_BAD | NH_BREAK);
        out.length = bits_of(&as) > 8 ? 2 : 1;
        tell(d, to, &out);
        return;
    }
    check_speed(d, to, m->bit_ps);
    wave w = wave_of(m, way);
    nh_time begun = talker_at(d, from)->begun;
    double at = t->hears > begun ? (double)(t->hears - begun) : 0;
    bool low = at > 0 && as.flags & NH_FROM_LOW;
    int heard = 0;
    while (heard < 16 && receive(&w, &as, &at, low, &out)) {
        heard++;
        low = false;
        out.flags |= damaged ? NH_BAD : 0;
        if (out.flags & NH_BAD || out.length != m->length || memcmp(out.data, m->data, out.length) != 0) {
            tell_rates(d, to, &as, m, false);
        }
        if (out.flags & NH_BAD) {
            out.bit_ps = m->bit_ps;
        }
        tell(d, to, &out);
        /* A model may have switched its receiver off meanwhile. */
        if (talker_at(d, to)->deaf) {
            return;
        }
    }
    if (!heard) {
        tell_rates(d, to, &as, m, true);
    }
}

/* --------------------------------------------------------------------- edges
 *
 * Some parts know nothing of messages: they read their input at every edge, or make a character
 * bit by bit. A character that reaches such a reader is made of edges at the last output in front of
 * it, by whoever sends it or by the transceiver that passes it on. In `exact` this is always so,
 * and the currents and voltages of the bits are there. Who knows messages gets one all the same.
 * The other way round a port that hears messages samples what others make. */

static void say_aloud(nh_device *d, int from, const nh_msg *m) {
    for (int i = 0; i < nh_board.talkers; i++) {
        uint32_t how = way_at(d, from, i)->aloud;
        nh_talker *t = talker_at(d, i);
        int pin[2], count;
        ends_of(t, true, pin);
        if (!how || !is_serial(t->kind) || pin[0] < 0) {
            continue;
        }
        uint32_t levels = levels_of(m, &count);
        t->levels = how == CLEAN ? levels : ~levels;
        t->rests = t->aloud ? t->rests : outs_of(d)[pin[0]] & 3;
        t->fought = how == FOUGHT;
        t->says = (uint8_t)count;
        t->said = 0;
        t->says_from = t->says_next = d->now;
        t->says_ps = m->bit_ps;
        t->aloud = true;
        t->speaker = from;
        stirs(d, i);
    }
}

/* The next level of a character at the pin of port `out`. Where nobody else sends on its wires, they lead where they
 * led: look_around() has seen both levels there, and for each bit on a line with 60 receivers it would look at them
 * all. */
static void say_level(nh_device *d, int out, int pin, nh_out level) {
    int speaker = talker_at(d, out)->speaker;
    nh_talker *from = talker_at(d, speaker);
    nh_way way = *way_at(d, speaker, out);
    bool holds = from->wiring == d->wiring && way.aloud && way.alone;
    uint64_t after = d->wiring + chatty(d)[nh_pins[pin].net];
    nh_put(d, pin, level);
    if (holds && d->wiring == after) {
        from->wiring = after;
    }
}

/* Whether several drive the pair in front of this output by now, of whom one talks. */
static bool is_fought_now(nh_device *d, int out) {
    bool fought = false;
    for (int i = stirring(d, 0); i < nh_board.talkers; i = stirring(d, i + 1)) {
        if (talker_at(d, i)->sending && is_serial(talker_at(d, i)->kind)) {
            know_ways(d, i);
            fought |= way_at(d, i, out)->aloud == FOUGHT;
        }
    }
    return fought;
}

/* Of several that drive one pair: it is low where two or more say a space and nobody a mark. Where they differ, or
 * one only holds it, the wires are near 0 V, and the receiver stays as it was. */
static void say_fought(nh_device *d, int out) {
    nh_talker *t = talker_at(d, out);
    int pin[2], marks = 0, spaces = 0, count;
    ends_of(t, true, pin);
    t->says_next = NH_NEVER;
    for (int i = stirring(d, 0); i < nh_board.talkers; i = stirring(d, i + 1)) {
        const nh_talker *from = talker_at(d, i);
        if (!from->sending || !is_serial(from->kind) || way_at(d, i, out)->aloud != FOUGHT) {
            continue;
        }
        uint32_t levels = levels_of(&from->queue[0], &count), ps = from->queue[0].bit_ps;
        int bit = (int)((d->now - from->begun) / ps);
        bool level = bit >= count || levels >> bit & 1;
        while (bit < count && (levels >> bit & 1) == level) {
            bit++;
        }
        nh_time turns = from->begun + (nh_time)bit * ps;
        t->says_next = turns > d->now && turns < t->says_next ? turns : t->says_next;
        marks += level;
        spaces += !level;
    }
    if (t->says_next == NH_NEVER) {
        t->aloud = t->fought = false;
        nh_put(d, pin[0], t->rests);
    } else if (!marks && spaces > 1) {
        nh_put(d, pin[0], NH_LOW);
    } else if (!spaces) {
        nh_put(d, pin[0], NH_HIGH);
    }
}

/* The next bit, or the end of a character. */
static void say_bit(nh_device *d, int i) {
    nh_talker *t = talker_at(d, i);
    int pin[2];
    ends_of(t, true, pin);
    t->fought |= is_fought_now(d, i);
    if (t->fought) {
        say_fought(d, i);
        return;
    }
    if (t->said == t->says) {
        t->aloud = false;
        say_level(d, i, pin[0], (nh_out)t->rests);
        return;
    }
    bool level = t->levels >> t->said & 1;
    say_level(d, i, pin[0], level ? NH_HIGH : NH_LOW);
    /* On to the next turn, or the end. */
    do {
        t->said++;
    } while (t->said < t->says && (t->levels >> t->said & 1) == level);
    t->says_next = t->says_from + (nh_time)t->said * t->says_ps;
}

/* Whether what comes to this port now is told as a message, to its model or to whom it passes it on. */
static bool is_told(const nh_device *d, int to) {
    for (int i = stirring(d, 0); i < nh_board.talkers; i = stirring(d, i + 1)) {
        const nh_talker *t = talker_at(d, i);
        if (t->sending && is_serial(t->kind) &&
            ((i == to && t->kind == NH_HALF) || way_at(d, i, to)->how || way_at(d, i, to)->through)) {
            return true;
        }
    }
    return false;
}

static nh_time sample_at(const nh_talker *t, int i) {
    return t->takes_from + (nh_time)((i + 0.5) * t->as.bit_ps + 0.5);
}

/* All that lie before this moment have seen `level`. */
static void take_samples(nh_talker *t, nh_time now, bool level) {
    while (t->taking && sample_at(t, t->taken) < now) {
        if (!t->taken && level) {
            t->taking = false; /* only a spike */
            return;
        }
        t->samples |= t->taken ? (uint32_t)level << (t->taken - 1) : 0;
        t->taken++;
    }
}

static void begin_to_take(nh_device *d, int i, nh_time from) {
    nh_talker *t = talker_at(d, i);
    stirs(d, i);
    t->taking = true;
    t->taken = 0;
    t->samples = 0;
    t->takes_from = from;
    t->takes_until = sample_at(t, bits_of(&t->as) + ((t->as.flags & (NH_EVEN | NH_ODD)) != 0) + 1);
}

static void take_edge(nh_device *d, int i, bool high) {
    nh_talker *t = talker_at(d, i);
    if (is_told(d, i)) {
        t->taking = false;
        return;
    }
    if (t->relays) {
        /* A short low is a bit; a long one is a supply that went away. */
        nh_time low = d->now - t->takes_from;
        if (!high) {
            t->takes_from = d->now;
        } else if (t->takes_from && low < NH_MS)
            complain(d, i, "edges come here that somebody makes one by one; this part passes on whole characters", 0,
                     0);
        return;
    }
    if (t->deaf || !nh_parts[nh_talkers[i].part].model->heard || reads_bits(d, i)) {
        return;
    }
    take_samples(t, d->now, !high);
    if (t->taking || high) {
        return;
    }
    if (!t->set) {
        complain(d, i, "a character comes bit by bit, and nh_listen() has not said at which rate it is to be read", 0,
                 0);
        return;
    }
    begin_to_take(d, i, d->now);
}

/* In the middle of the stop bit. */
static void taken(nh_device *d, int i) {
    nh_talker *t = talker_at(d, i);
    int pin[2];
    ends_of(t, false, pin);
    take_samples(t, d->now + 1, nh_circuit_level(nh_circuit_at(d), pin[0]));
    if (t->taking) {
        t->taking = false;
        const nh_msg m = character_of(&t->as, t->samples);
        tell(d, i, &m);
    }
}

/* ----------------------------------------------------------------------- CAN */

/* What becomes of a frame: nobody acknowledges it; somebody destroys it. */
typedef enum { ARRIVES, LONELY, BROKEN } fate;

/* Edges that are late by more than this share of a bit change what is sampled. */
#define MOST_LATE 0.25

static bool arrives(nh_way way, const nh_msg *m) {
    double bit = m->fast_ps ? m->fast_ps : m->bit_ps;
    double skew = way.mark > way.space ? way.mark - way.space : way.space - way.mark;
    return way.how == CLEAN && skew < MOST_LATE * bit;
}

static bool near(uint32_t a, uint32_t b) {
    double more = a > b ? a - b : b - a;
    return more <= 0.01 * b;
}

/* A node takes part in what it hears if it is set to the same rates and knows such frames. */
static bool follows(const nh_talker *t, const nh_msg *m) {
    if (!t->set) {
        return true;
    }
    bool fast = !m->fast_ps || near(t->as.fast_ps, m->fast_ps);
    return near(t->as.bit_ps, m->bit_ps) && fast && (!(m->flags & NH_FD) || t->as.flags & NH_FD);
}

static fate fate_of(const nh_device *d, int from, const nh_msg *m) {
    int agree = 0;
    /* A node reads back what it sends. */
    if (!arrives(*way_at(d, from, from), m)) {
        return BROKEN;
    }
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        nh_way way = *way_at(d, from, i);
        bool quiet = t->set && t->as.flags & NH_SILENT;
        if (i == from || way.how == NOTHING || t->deaf) {
            continue;
        }
        if (arrives(way, m) && follows(t, m)) {
            agree += !quiet;
        } else if (!quiet && !(t->set && t->as.flags & NH_PASSIVE) && way.how != LOW) {
            return BROKEN;
        }
    }
    return agree ? ARRIVES : LONELY;
}

/* A frame that fails ends with an error flag of six bits and a delimiter of eight. One that a
 * node cannot follow breaks off after its first bits. */
#define ERROR_BITS 14
#define BREAKS_AT 12

static nh_time frame_time(const nh_device *d, int from, const nh_msg *m) {
    const nh_talker *t = talker_at(d, from);
    frame f = measure(m);
    switch (fate_of(d, from, m)) {
    case LONELY:
        return (nh_time)(f.acked + ERROR_BITS) * m->bit_ps + (nh_time)f.fast * m->fast_ps;
    case BROKEN:
        return (nh_time)(BREAKS_AT + ERROR_BITS) * m->bit_ps;
    default:
        return length_of(t, m);
    }
}

/* The bits by which two nodes find out who goes first, the first one on top. */
static uint32_t rank(const nh_msg *m) {
    bool remote = m->flags & NH_REMOTE;
    if (m->flags & NH_EXTENDED) {
        return (m->id >> 18 & 0x7ff) << 21 | 3u << 19 | (m->id & 0x3ffff) << 1 | remote;
    }
    return (m->id & 0x7ff) << 21 | (uint32_t)remote << 20;
}

/* Three bits between frames. */
static nh_time quiet_after(const nh_talker *t, const nh_msg *m) {
    return t->ends + 3 * (nh_time)m->bit_ps;
}

/* Another frame is on the bus, or begins at the same time. True if this one may begin now. */
static bool wins(nh_device *d, int from) {
    nh_talker *t = talker_at(d, from);
    const nh_msg *m = &t->queue[0];
    for (int i = 0; i < nh_board.talkers; i++) {
        nh_talker *other = talker_at(d, i);
        nh_way way = *way_at(d, i, from);
        if (i == from || !is_can(other) || (way.how != CLEAN && way.how != FLIPPED)) {
            continue;
        }
        if (!other->sending) {
            if (d->now < other->free) {
                t->begins = other->free;
                return false;
            }
            continue;
        }
        const nh_msg *theirs = &other->queue[0];
        bool unseen = d->now < other->begun + way.space;
        bool before = rank(m) < rank(theirs);
        if ((d->now == other->begun || unseen) && before) {
            /* The other one hears that somebody else goes on, and waits. */
            other->sending = false;
            other->ends = NH_NEVER;
            other->begins = d->now + 1;
            continue;
        }
        if ((d->now == other->begun || unseen) && rank(m) == rank(theirs)) {
            other->damaged = t->damaged = true;
            continue;
        }
        t->begins = quiet_after(other, theirs);
        return false;
    }
    return true;
}

static void deliver_frame(nh_device *d, int from, const nh_msg *m, fate what) {
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        if (i == from || way_at(d, from, i)->how == NOTHING || way_at(d, from, i)->how == LOW || t->deaf) {
            continue;
        }
        nh_msg out = *m;
        bool good = arrives(*way_at(d, from, i), m) && follows(t, m);
        out.flags |= what == BROKEN || !good ? NH_BAD : 0;
        tell(d, i, &out);
    }
}

/* ----------------------------------------------------------------------- USB */

static void deliver_packet(nh_device *d, int from, const nh_msg *m, bool damaged) {
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        if (i == from || way_at(d, from, i)->how == NOTHING || way_at(d, from, i)->how == LOW || t->deaf) {
            continue;
        }
        nh_msg out = *m;
        out.flags |= damaged || !arrives(*way_at(d, from, i), m) || !follows(t, m) ? NH_BAD : 0;
        tell(d, i, &out);
    }
}

/* ----------------------------------------------------------------------- SPI */

static int word_of(const nh_talker *t) {
    return t->set && t->as.bits ? t->as.bits : 8;
}

/* Bit number i of a word as it goes over the wire. */
static int nth(uint32_t value, int bits, int i, bool low_first) {
    return value >> (low_first ? i : bits - 1 - i) & 1;
}

/* Clocks the bits of a controller up to `until` through a target. */
static void clock_through(nh_device *d, int from, int to, int until) {
    nh_talker *c = talker_at(d, from), *t = talker_at(d, to);
    const nh_msg *m = &c->queue[0];
    const nh_way there = *way_at(d, from, to), back = *way_at(d, to, from);
    int bits = bits_of(m), size = word_of(t);
    bool low_first = m->flags & NH_LSB, own_low_first = t->set && t->as.flags & NH_LSB;
    bool shifted = t->set && (t->as.flags ^ m->flags) & NH_CPHA;
    bool rests = there.how != RESTS || t->pins[1] < 0 || nh_circuit_level(nh_circuit_at(d), t->pins[1]);
    for (; t->fed < until; t->fed++) {
        int i = t->fed, bit = nth(nh_value(m), bits, shifted && i + 1 < bits ? i + 1 : i, low_first);
        bool late = 2 * (uint64_t)latest(there) > m->bit_ps;
        bit = there.how == CLEAN && !late ? bit : there.how == LOW ? 0 : rests;
        nh_time begins = c->begun + (nh_time)i * m->bit_ps;
        t->word.from = t->got ? t->word.from : begins;
        int answer = nth(begins < t->settles ? t->before : t->out, size, t->got, own_low_first);
        late = 2 * (uint64_t)latest(back) > m->bit_ps;
        answer = back.how == CLEAN && !late ? answer : back.how == LOW ? 0 : 1;
        if (!answer) {
            c->answer &= ~(1u << (low_first ? i : bits - 1 - i));
        }
        t->in |= (uint32_t)bit << (own_low_first ? t->got : size - 1 - t->got);
        if (++t->got == size) {
            uint32_t in = t->in;
            t->got = 0;
            t->in = 0;
            t->word.until = begins + m->bit_ps;
            t->word.bit_ps = m->bit_ps;
            t->settles = 0;
            uint32_t out = ask_target(d, to, in, size);
            talker_at(d, to)->out = out;
        }
    }
}

static bool is_selected(const nh_device *d, int to) {
    const nh_talker *t = talker_at(d, to);
    return is_target(t) && t->selected && is_on(d, to) && nh_parts[nh_talkers[to].part].model->spi;
}

static int bits_so_far(const nh_device *d, const nh_talker *c) {
    nh_time bits = (d->now - c->begun) / c->queue[0].bit_ps;
    return bits < (nh_time)bits_of(&c->queue[0]) ? (int)bits : bits_of(&c->queue[0]);
}

/* Who is selected after the word has begun, as by a cs that falls together with it, answers from the next bit on.
 * Until then the controller has read the wire as it is. */
static void answers_from(nh_device *d, int from, int bit) {
    nh_talker *c = talker_at(d, from);
    for (int i = 0; i < nh_board.talkers; i++) {
        if (way_at(d, from, i)->how != NOTHING && is_selected(d, i)) {
            return;
        }
    }
    int bits = bits_of(&c->queue[0]);
    uint32_t before = c->wire ? c->samples : c->answer;
    uint32_t first = (uint32_t)((1ull << bit) - 1), rest = (uint32_t)((1ull << (bits - bit)) - 1);
    c->answer = before | (c->queue[0].flags & NH_LSB ? ~first : rest);
    c->wire = false;
}

static void select_target(nh_device *d, int to, bool on) {
    nh_talker *t = talker_at(d, to);
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_talker *c = talker_at(d, i);
        if (c->kind != NH_SPI || is_target(c) || !c->sending || way_at(d, i, to)->how == NOTHING) {
            continue;
        }
        if (on) {
            t->fed = bits_so_far(d, c);
            if (!t->selected && is_on(d, to) && nh_parts[nh_talkers[to].part].model->spi) {
                answers_from(d, i, t->fed);
            }
        } else if (t->selected) {
            clock_through(d, i, to, bits_so_far(d, c));
        }
    }
    if (!on && t->selected && t->got) {
        complain(d, to, "cs goes high after %.0f of the %.0f bits of a word", t->got, word_of(t));
    }
    t->selected = on;
    t->got = 0;
    t->in = 0;
    if (on) {
        t->word = (nh_when){.from = nh_time_of(d), .until = nh_time_of(d)};
        t->settles = 0;
        uint32_t out = ask_target(d, to, 0, 0);
        talker_at(d, to)->out = out;
    }
}

static void talk_next(nh_device *d);
static void ask_at(nh_device *d, int first, int pins);

void nh_talk_edge(nh_device *d, int part, int pin, bool high) {
    const nh_part_info *info = &nh_parts[part];
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        int in[2];
        if (is_target(t) && t->pins[3] == pin && t->selected == high) {
            select_target(d, i, !high);
        }
        ends_of(t, false, in);
        if (is_serial(t->kind) && in[0] == pin) {
            take_edge(d, i, high);
            talk_next(d);
        }
    }
}

static bool hears_pulses(const nh_model *m) {
    return m && m->pwm && (!m->pwm_if_small || nh_circuit_is_small());
}

/* A part that comes on while its cs is low is selected. */
void nh_talk_ready(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        if (is_target(t) && !nh_circuit_level(nh_circuit_at(d), t->pins[3])) {
            select_target(d, i, true);
        }
    }
    if (d->trains && hears_pulses(nh_parts[part].model)) {
        ask_at(d, info->first_pin, info->pins);
    }
}

/* A word for those who read edges. The first edge of the clock comes half a bit after the start, the last
 * one with the end. With CPHA = 0 a bit is there before the first of its two edges and is read at it, with
 * CPHA = 1 it comes with the first and is read at the second. */
static void clock_edge(nh_device *d, int i) {
    nh_talker *t = talker_at(d, i);
    const nh_msg *m = &t->queue[0];
    bool late = m->flags & NH_CPHA, low_first = m->flags & NH_LSB, odd = t->said & 1;
    int bits = bits_of(m), edge = t->said, bit = (edge - 1) / 2;
    if (edge && odd != late && (t->pins[2] < 0 || nh_circuit_level(nh_circuit_at(d), t->pins[2]))) {
        t->samples |= 1u << (low_first ? bit : bits - 1 - bit);
    }
    bit = edge / 2;
    if (odd == late && bit < bits && t->pins[1] >= 0) {
        nh_put(d, t->pins[1], nth(nh_value(m), bits, bit, low_first) ? NH_HIGH : NH_LOW);
    }
    if (edge) {
        nh_put(d, t->pins[0], odd != !!(m->flags & NH_CPOL) ? NH_HIGH : NH_LOW);
    }
    t->aloud = ++t->said <= t->says;
    stirs(d, i);
    t->says_next = t->says_from + (nh_time)t->said * m->bit_ps / 2;
}

static bool is_mute(int talker) {
    const nh_model *model = nh_parts[nh_talkers[talker].part].model;
    return !model->spi && !model->edge;
}

static void begin_word(nh_device *d, int from) {
    nh_talker *c = talker_at(d, from);
    const nh_msg *m = &c->queue[0];
    c->answer = UINT32_MAX;
    /* Nobody answers: what is on the wire by itself. */
    if (c->pins[2] >= 0 && nh_pins[c->pins[2]].input && !nh_circuit_level(nh_circuit_at(d), c->pins[2])) {
        c->answer = 0;
    }
    int selected = 0;
    for (int i = 0; i < nh_board.talkers; i++) {
        nh_talker *t = talker_at(d, i);
        if (way_at(d, from, i)->how != NOTHING && is_target(t) && t->selected && is_on(d, i) && is_mute(i)) {
            complain(d, i, "is selected, but its model takes neither words over SPI nor the edges of the clock", 0, 0);
        }
        if (way_at(d, from, i)->how == NOTHING || !is_selected(d, i)) {
            continue;
        }
        t->fed = 0;
        c->answer = UINT32_MAX;
        check_speed(d, i, m->bit_ps);
        uint8_t mode = NH_CPHA | NH_CPOL;
        if (t->set && (t->as.flags ^ m->flags) & mode) {
            complain(d, i, "the controller uses SPI mode %.0f; this part is in mode %.0f",
                     (m->flags & NH_CPOL ? 2 : 0) + (m->flags & NH_CPHA ? 1 : 0),
                     (t->as.flags & NH_CPOL ? 2 : 0) + (t->as.flags & NH_CPHA ? 1 : 0));
        }
        if (++selected == 2) {
            complain(d, i, "answers while another part on the same bus is selected too", 0, 0);
        }
    }
    c->aloud = way_at(d, from, from)->aloud;
    c->wire = c->aloud && !selected;
    if (c->aloud) {
        c->clocked = true;
        stirs(d, from);
        c->samples = 0;
        c->said = 0;
        c->says = (uint8_t)(2 * bits_of(m));
        c->says_from = c->says_next = d->now;
    }
}

static void deliver_word(nh_device *d, int from) {
    nh_talker *c = talker_at(d, from);
    int bits = bits_of(&c->queue[0]);
    for (int i = 0; i < nh_board.talkers; i++) {
        if (way_at(d, from, i)->how != NOTHING && is_selected(d, i)) {
            clock_through(d, from, i, bits);
        }
    }
}

/* ----------------------------------------------------------------------- I2S
 *
 * A message is a frame: both channels from the first bit of the left one to the last of the right one. A target
 * keeps in `out`, `answer` and `got` what it puts on the wire during the frame under way: left, right, and the
 * channels in which it does. */

/* One channel as it arrives over this way, or else what a wire says that `rests` high or low */
static uint32_t channel_over(uint32_t value, nh_way way, const nh_msg *m, bool rests) {
    uint32_t cut = ~0u << (32 - bits_of(m));
    bool late = 2 * (uint64_t)latest(way) > m->bit_ps;
    return way.how == LOW ? 0 : way.how == CLEAN && !late ? value & cut : rests ? cut : 0;
}

/* For those who read edges, and in `exact`. The clock falls at the start of a bit, when data changes, and rises in its
 * middle. `ws` changes one bit before the first of a channel. */
static void sound_edge(nh_device *d, int i) {
    nh_talker *t = talker_at(d, i);
    const nh_msg *m = &t->queue[0];
    int bits = bits_of(m), bit = t->said / 2, next = (bit + 1) % (2 * bits);
    if (t->said & 1) {
        nh_put(d, t->pins[0], NH_HIGH);
    } else {
        nh_put(d, t->pins[0], NH_LOW);
        if (t->pins[1] >= 0) {
            nh_put(d, t->pins[1], nh_sample(m, bit >= bits) >> (31 - bit % bits) & 1 ? NH_HIGH : NH_LOW);
        }
        if (t->pins[3] >= 0 && next % bits == 0) {
            nh_put(d, t->pins[3], next ? NH_HIGH : NH_LOW);
        }
    }
    t->aloud = ++t->said < t->says;
    stirs(d, i);
    t->says_next = t->says_from + (nh_time)t->said * m->bit_ps / 2;
}

static void begin_sound(nh_device *d, int from) {
    nh_talker *c = talker_at(d, from);
    const nh_msg *m = &c->queue[0];
    for (int i = 0; i < nh_board.talkers; i++) {
        if (way_at(d, from, i)->how == NOTHING || !is_ear(d, i)) {
            continue;
        }
        check_speed(d, i, m->bit_ps);
        const nh_model *model = nh_parts[nh_talkers[i].part].model;
        if (!model->sound && !model->edge) {
            complain(d, i, "gets sound over I2S, but its model takes neither frames nor the edges of the clock", 0, 0);
        }
    }
    c->aloud = way_at(d, from, from)->aloud;
    if (c->aloud) {
        c->clocked = true;
        stirs(d, from);
        c->said = 0;
        c->says = (uint8_t)(4 * bits_of(m));
        c->says_from = c->says_next = d->now;
    }
}

/* The frame reaches those who listen; returns what the controller has read meanwhile. */
static nh_msg deliver_sound(nh_device *d, int from) {
    const nh_talker *c = talker_at(d, from);
    const nh_msg m = c->queue[0];
    bool rests = c->pins[2] < 0 || nh_circuit_level(nh_circuit_at(d), c->pins[2]);
    uint32_t idle = rests ? ~0u << (32 - bits_of(&m)) : 0, read[2] = {idle, idle};
    unsigned taken = 0;
    for (int i = 0; i < nh_board.talkers; i++) {
        const nh_way there = *way_at(d, from, i), back = *way_at(d, i, from);
        const nh_model *model = nh_parts[nh_talkers[i].part].model;
        nh_talker *t = talker_at(d, i);
        if (there.how == NOTHING || !is_ear(d, i) || !is_on(d, i) || !model->sound) {
            continue;
        }
        for (int right = 0; right < 2; right++) {
            unsigned channel = right ? NH_RIGHT : NH_LEFT;
            if (back.how == NOTHING || !((unsigned)t->got & channel)) {
                continue;
            }
            uint32_t value = channel_over(right ? t->answer : t->out, back, &m, rests);
            if (taken & channel) {
                complain(d, i, "puts sound on a wire on which another part puts its own in the same channel", 0, 0);
            }
            read[right] = taken & channel ? read[right] & value : value;
            taken |= channel;
        }
        /* What lies on the line if the controller does not reach it */
        bool floats = t->pins[1] < 0 || nh_circuit_level(nh_circuit_at(d), t->pins[1]);
        nh_msg in = nh_sound_frame(channel_over(nh_sample(&m, 0), there, &m, floats),
                                   channel_over(nh_sample(&m, 1), there, &m, floats), bits_of(&m), m.bit_ps);
        uint32_t out[2] = {0, 0};
        int part = nh_talkers[i].part;
        nh_saw_it(d, NH_TALK, NH_SAW_SOUND, part, nh_talkers[i].port);
        nh_enter(part, "sound()");
        unsigned puts = model->sound(nh_part_at(d, part), nh_state_at(d, part), nh_talkers[i].port, &in, out);
        nh_core_settle(d, part);
        t = talker_at(d, i);
        t->out = out[0];
        t->answer = out[1];
        t->got = (int32_t)(puts & (NH_LEFT | NH_RIGHT));
    }
    return nh_sound_frame(read[0], read[1], bits_of(&m), m.bit_ps);
}

/* ------------------------------------------------------------ what is due */

static nh_time next_of(const nh_talker *t) {
    return !t->kind ? NH_NEVER : t->sending ? t->ends : t->queued ? t->begins : NH_NEVER;
}
static nh_time next_edge_of(const nh_talker *t) {
    nh_time says = t->aloud ? t->says_next : NH_NEVER, takes = t->taking ? t->takes_until : NH_NEVER;
    return says < takes ? says : takes;
}

static void talk_next(nh_device *d) {
    nh_time t = NH_NEVER;
    for (int i = stirring(d, 0); i < nh_board.talkers; i = stirring(d, i + 1)) {
        const nh_talker *who = talker_at(d, i);
        if (!who->queued && !who->aloud && !who->taking) {
            stirs_at(d)[i / 64] &= ~(1ull << i % 64);
            continue;
        }
        nh_time own = next_of(who), edge = next_edge_of(who);
        t = own < t ? own : t;
        t = edge < t ? edge : t;
    }
    for (int i = 0; i < d->trains; i++) {
        nh_time own = train_at(d, i)->next;
        t = own < t ? own : t;
    }
    d->due[NH_TALK] = t;
    nh_others_next(d);
    nh_core_due(d, t);
}

/* Two that reach the same port, or each other over one wire, at the same time. */
static void collide(nh_device *d, int from) {
    nh_talker *t = talker_at(d, from);
    for (int i = 0; i < nh_board.talkers; i++) {
        nh_talker *other = talker_at(d, i);
        if (i == from || !other->sending || is_clocked(other) || is_can(other)) {
            continue;
        }
        bool meet = way_at(d, from, i)->how && (other->kind == NH_HALF || is_usb(other)), fight = false;
        for (int k = 0; k < nh_board.talkers; k++) {
            bool both = way_at(d, from, k)->how && way_at(d, i, k)->how;
            meet |= both;
            fight |= both && way_at(d, from, k)->how == FOUGHT;
        }
        if (!meet) {
            continue;
        }
        /* It is over before the first bit is looked at. */
        if (fight && other->ends - t->begun <= t->queue[0].bit_ps / 4) {
            continue;
        }
        if (fight) {
            /* A receiver makes one character of both. */
            t->meets = other->meets = true;
            (from < i ? other : t)->yields = true;
        }
        /* Two that say the same at the same time do not disturb each other. */
        const nh_msg *a = &t->queue[0], *b = &other->queue[0];
        bool same = fight && t->begun - other->begun <= a->bit_ps / 4 && a->bit_ps == b->bit_ps &&
                    a->length == b->length && a->flags == b->flags && a->bits == b->bits &&
                    memcmp(a->data, b->data, a->length) == 0;
        if (!same) {
            t->damaged = other->damaged = true;
        }
    }
}

static void begin(nh_device *d, int from) {
    nh_talker *t = talker_at(d, from);
    know_ways(d, from);
    if (t->edges) {
        says_edges(d, from, t->edges - 1);
    }
    t->damaged = t->meets = t->yields = false;
    if (is_can(t) && !wins(d, from)) {
        return;
    }
    const nh_msg *m = &t->queue[0];
    t->sending = true;
    t->begins = NH_NEVER;
    t->begun = d->now;
    t->ends = d->now + (is_can(t) ? frame_time(d, from, m) : length_of(t, m));
    if (t->kind == NH_SPI) {
        begin_word(d, from);
    } else if (is_sound(t)) {
        begin_sound(d, from);
    } else if (!is_can(t)) {
        collide(d, from);
        say_aloud(d, from, m);
    }
}

static void finish(nh_device *d, int from) {
    nh_talker *t = talker_at(d, from);
    const nh_msg m = t->queue[0];
    bool damaged = t->damaged, cut = t->cut;
    if (!cut) {
        know_ways(d, from);
    }
    fate what = !is_can(t) ? ARRIVES : damaged || cut ? BROKEN : fate_of(d, from, &m);
    if (t->kind == NH_SPI && !cut) {
        deliver_word(d, from);
    }
    nh_msg recorded = is_sound(t) && !cut ? deliver_sound(d, from) : m;
    uint32_t answer = t->wire ? t->samples : t->answer;
    int kind = t->kind;
    nh_time after = is_can(t) ? quiet_after(t, &m) : is_usb(t) ? t->ends + USB_PAUSE * (nh_time)m.bit_ps : t->ends;
    memmove(t->queue, t->queue + 1, (NH_QUEUE - 1) * sizeof *t->queue);
    t->queued--;
    t->sending = t->damaged = t->cut = false;
    t->ends = NH_NEVER;
    t->begins = t->queued ? after : NH_NEVER;
    t->free = after;
    if (cut) {
        begin_talker(d, from);
    } else {
        nh_msg told = m;
        told.flags |= what == BROKEN ? NH_BAD : 0;
        tell_sent(d, from, &told, what == ARRIVES);
    }
    if (kind == NH_SPI && !cut) {
        nh_msg back = nh_spi_word(answer, bits_of(&m), m.bit_ps, m.flags);
        uint32_t mask = bits_of(&m) < 32 ? (1u << bits_of(&m)) - 1 : UINT32_MAX;
        back = nh_spi_word(answer & mask, bits_of(&m), m.bit_ps, m.flags);
        back.length = (uint8_t)((bits_of(&m) + 7) / 8);
        tell(d, from, &back);
    } else if (kind == NH_I2S) {
        if (!cut) {
            tell(d, from, &recorded);
        }
    } else if (kind == NH_CAN) {
        deliver_frame(d, from, &m, what);
    } else if (kind == NH_USBFS) {
        deliver_packet(d, from, &m, damaged || cut);
    } else if (kind != NH_SPI) {
        for (int i = 0; i < nh_board.talkers; i++) {
            deliver_character(d, from, i, &m, damaged || cut);
        }
    }
}

static bool talker_due(nh_device *d) {
    /* What ends goes before what begins, so that characters can follow each other. */
    for (int i = stirring(d, 0); i < nh_board.talkers; i = stirring(d, i + 1)) {
        const nh_talker *t = talker_at(d, i);
        if (t->aloud && t->says_next == d->now) {
            if (t->kind == NH_SPI) {
                clock_edge(d, i);
            } else if (is_sound(t)) {
                sound_edge(d, i);
            } else {
                say_bit(d, i);
            }
            return true;
        }
        if (t->taking && t->takes_until == d->now) {
            taken(d, i);
            return true;
        }
    }
    for (int i = stirring(d, 0); i < nh_board.talkers; i = stirring(d, i + 1)) {
        const nh_talker *t = talker_at(d, i);
        if (next_of(t) == d->now) {
            if (t->sending) {
                finish(d, i);
            } else {
                begin(d, i);
            }
            return true;
        }
    }
    return false;
}

/* -------------------------------------------------------------- pulse trains */

static void ask_again(nh_device *d, nh_train *t);

/* What hears this pin now. */
static void reach(const nh_device *d, int pin) {
    source s = {-1, {pin, -1}, false};
    collect(d, &s);
}

/* Nothing else is on its net, but for open switches. */
static bool is_alone(const nh_device *d, int pin) {
    int net = nh_pins[pin].net;
    for (int k = pins_on.first[net]; k < pins_on.first[net + 1]; k++) {
        int other = pins_on.item[k], part = nh_pins[other].part;
        bool open = !nh_parts[part].model && !nh_pins[other].input;
        for (int i = joints_at.first[net]; other != pin && open && i < joints_at.first[net + 1]; i++) {
            const nh_joint_info *j = &nh_joints[joints_at.item[i]];
            open = j->part != part || path_through(d, j) == IS_GAP;
        }
        if (other != pin && !open) {
            return false;
        }
    }
    return !nh_loaded[net];
}

void nh_eye(nh_device *d, int net) {
    nh_circuit_look_at(nh_circuit_at(d), net);
    if (net >= 0) {
        eyed_at(d)[net / 64] |= 1ull << net % 64;
        return;
    }
    memset(eyed_at(d), 0, ((size_t)nh_board.nets / 64 + 1) * sizeof(uint64_t));
    for (int i = 0; i < d->trains; i++) {
        if (is_alone(d, train_at(d, i)->pin)) {
            ask_again(d, train_at(d, i));
        }
    }
    talk_next(d);
}

/* Whether everybody who hears this pin has pwm(), and nothing else hangs on it. In `exact` there are edges. A pin that
 * is alone on its net, such as the output of a clock that a board does not use, has them only if somebody looks: they
 * would be most of the work of the whole device. */
static bool all_know(const nh_device *d, int pin) {
    int count = 0;
    if (d->pulses || is_fixed(nh_pins[pin].net)) {
        return false;
    }
    reach(d, pin);
    for (int i = 0; i < here.count; i++) {
        int node = here.node[i];
        for (int k = joints_at.first[node]; k < joints_at.first[node + 1]; k++) {
            if (path_through(d, &nh_joints[joints_at.item[k]]) == IS_NEITHER) {
                return false;
            }
        }
        if (nh_loaded[node]) {
            return false;
        }
        if (node >= nh_board.nets) {
            continue;
        }
        if (touch_at(d, node)->there) {
            return false;
        }
        for (int k = pins_on.first[node]; k < pins_on.first[node + 1]; k++) {
            const nh_pin_info *info = &nh_pins[pins_on.item[k]];
            const nh_model *m = nh_parts[info->part].model;
            if (pins_on.item[k] != pin && info->input) {
                if (!hears_pulses(m)) {
                    return false;
                }
                count++;
            }
        }
    }
    int net = nh_pins[pin].net;
    return count > 0 || (here.count == 1 && is_alone(d, pin) && !(eyed_at(d)[net / 64] >> net % 64 & 1));
}

/* By pin: 1 + the output whose pulses it was told of last, 0 if they are over. */
static int32_t *told_at(const nh_device *d) {
    return (int32_t *)((uint8_t *)(uintptr_t)d + nh_at.told);
}

/* Whether this input is content with that; true if it does not care. */
static bool tell_pin(nh_device *d, int pin, const nh_pulses *pulses) {
    int part = nh_pins[pin].part, own = pin - nh_parts[part].first_pin;
    const nh_model *m = nh_parts[part].model;
    if (!hears_pulses(m) || !nh_part_at(d, part)->on) {
        return true;
    }
    nh_saw_it(d, NH_TALK, NH_SAW_PWM, part, own);
    nh_enter(part, "pwm()");
    bool content = m->pwm(nh_part_at(d, part), nh_state_at(d, part), own, pulses);
    nh_core_settle(d, part);
    return content;
}

/* These pulses are over for everybody who was told of them, or for those only whom they do not reach any more. */
static void tell_end(nh_device *d, const nh_train *t, bool all) {
    const nh_pulses none = {.start = t->start, .around = t->around};
    for (int pin = 0; pin < nh_board.pins; pin++) {
        if (told_at(d)[pin] != t->pin + 1) {
            continue;
        }
        if (!all) {
            reach(d, t->pin);
        }
        if (!all && place[nh_pins[pin].net]) {
            continue;
        }
        told_at(d)[pin] = 0;
        tell_pin(d, pin, &none);
    }
}

/* Whether everybody whom it reaches is content with that. */
static bool tell_train(nh_device *d, const nh_train *t) {
    const nh_pulses pulses = {
        .start = t->start,
        .hertz = (double)NH_S / (double)t->period,
        .duty = t->duty,
        .around = t->around,
    };
    bool content = true;
    int *found = need(malloc(((size_t)nh_board.pins + 1) * sizeof(int))), count = 0;
    reach(d, t->pin);
    for (int i = 0; i < here.count; i++) {
        int node = here.node[i];
        for (int k = node < nh_board.nets ? pins_on.first[node] : 0;
             node < nh_board.nets && k < pins_on.first[node + 1]; k++) {
            int pin = pins_on.item[k];
            if (pin != t->pin && nh_pins[pin].input) {
                found[count++] = pin;
            }
        }
    }
    for (int i = 0; i < count; i++) {
        told_at(d)[found[i]] = t->pin + 1;
        content &= tell_pin(d, found[i], &pulses);
    }
    free(found);
    return content;
}

/* The part of a period that is unlike its ends lies in the middle. */
static void plan_pulse(nh_train *t) {
    nh_time high = (nh_time)(t->duty * (double)t->period + 0.5), middle = t->around ? t->period - high : high;
    nh_time from = t->start + (t->period - middle) / 2, to = from + middle;
    bool never = middle <= 0 || middle >= t->period;
    t->rise = never ? NH_NEVER : t->around ? to : from;
    t->fall = never ? NH_NEVER : t->around ? from : to;
}
static void next_of_train(nh_train *t) {
    nh_time end = t->start + t->period, first = t->rise < t->fall ? t->rise : t->fall;
    t->next = first < end ? first : end;
}

static nh_train *train_of(nh_device *d, int pin) {
    for (int i = 0; i < d->trains; i++) {
        if (train_at(d, i)->pin == pin) {
            return train_at(d, i);
        }
    }
    return NULL;
}

/* A period begins that is unlike the last one, or those who hear it want to be asked. */
static bool agree(nh_device *d, nh_train *t) {
    const nh_train now = *t;
    t->rewired = false;
    bool able = all_know(d, now.pin), content = able && tell_train(d, &now);
    if (!content && (able || now.told)) {
        tell_end(d, &now, true);
    } else if (now.rewired) {
        tell_end(d, &now, false);
    }
    return content;
}

static bool runs_at_gate(const nh_train *t) {
    return nh_pins[t->pin].gate && t->told && t->period && t->duty > 0 && t->duty < 1;
}

/* Whether this output is high now, in the middle of its period. */
static bool in_pulse(const nh_device *d, const nh_train *t) {
    nh_train now = *t;
    now.start += (d->now - t->start) / t->period * t->period;
    plan_pulse(&now);
    if (now.rise == NH_NEVER) {
        return now.duty > 0.5;
    }
    bool middle = d->now >= (now.around ? now.fall : now.rise) && d->now < (now.around ? now.rise : now.fall);
    return middle != now.around;
}

static bool train_due(nh_device *d) {
    int i = 0;
    while (i < d->trains && train_at(d, i)->next != d->now) {
        i++;
    }
    if (i == d->trains) {
        return false;
    }
    nh_train *t = train_at(d, i);
    if (!t->period) {
        const nh_train copy = *t;
        *t = *train_at(d, --d->trains);
        tell_end(d, &copy, true);
        return true;
    }
    if (t->shows) {
        const nh_train now = *t;
        t->shows = false;
        tell_end(d, &now, true);
        if (runs_at_gate(&now)) {
            nh_gate_train(d);
        }
        t = train_of(d, now.pin);
        if (!t || !t->told) {
            return true;
        }
        nh_put(d, t->pin, in_pulse(d, t) ? NH_HIGH : NH_LOW);
        t->told = false;
        t->start += (d->now - t->start) / t->period * t->period;
        plan_pulse(t);
        t->rise = t->rise > d->now ? t->rise : NH_NEVER;
        t->fall = t->fall > d->now ? t->fall : NH_NEVER;
        next_of_train(t);
        return true;
    }
    if (d->now == t->rise || d->now == t->fall) {
        bool high = d->now == t->rise;
        *(high ? &t->rise : &t->fall) = NH_NEVER;
        nh_put(d, t->pin, high ? NH_HIGH : NH_LOW);
        next_of_train(t);
        return true;
    }
    if (runs_at_gate(t)) {
        nh_gate_train(d);
    }
    t->start = d->now;
    t->period = t->next_period;
    t->duty = t->next_duty;
    t->around = t->next_around;
    t->next = NH_NEVER;
    if (t->ask) {
        int pin = t->pin;
        t->ask = false;
        bool told = agree(d, t);
        /* Whoever was told may have done something to it. */
        t = train_of(d, pin);
        if (!t) {
            return true;
        }
        t->told = told;
        if (runs_at_gate(t)) {
            nh_gate_train(d);
        }
        if (t->next != NH_NEVER) {
            return true;
        }
    }
    bool high = t->duty >= 1 || (t->around && !t->told && t->duty > 0);
    nh_put(d, t->pin, high ? NH_HIGH : NH_LOW);
    if (!t->told) {
        plan_pulse(t);
        next_of_train(t);
    }
    return true;
}

bool nh_talk_level(nh_device *d, int pin, nh_out *now) {
    const nh_part_info *info = &nh_parts[nh_pins[pin].part];
    const nh_train *train = train_of(d, pin);
    if (train && train->period) {
        *now = in_pulse(d, train) ? NH_HIGH : NH_LOW;
        return true;
    }
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        const nh_talker *t = talker_at(d, i);
        int own[2], count;
        ends_of(t, true, own);
        if (!t->sending || t->cut || !is_serial(t->kind) || is_pair(t->kind) || own[0] != pin) {
            continue;
        }
        uint32_t levels = levels_of(&t->queue[0], &count);
        nh_time bit = (d->now - t->begun) / t->queue[0].bit_ps;
        *now = bit >= (nh_time)count || (levels >> bit & 1) ? NH_HIGH : NH_LOW;
        return true;
    }
    return false;
}

bool nh_gates_run(const nh_device *d) {
    for (int i = 0; i < d->trains; i++) {
        if (runs_at_gate(train_at(d, i))) {
            return true;
        }
    }
    return false;
}

void nh_train_ends(nh_device *d, int pin) {
    nh_train *t = d->trains ? train_of(d, pin) : NULL;
    if (!t) {
        return;
    }
    if (t->told) {
        if (runs_at_gate(t)) {
            nh_gate_train(d);
        }
        t->period = 0;
        t->start = t->next = nh_time_of(d);
    } else {
        *t = *train_at(d, --d->trains);
    }
    talk_next(d);
}

/* A model wants its pin at a level while a character that it passes on shows there: that is where the pin goes
 * afterwards. If it lets go of the pin, nothing shows any more. True if the pin keeps the bits of the character. */
bool nh_talk_rests(nh_device *d, int pin, nh_out out) {
    const nh_part_info *info = &nh_parts[nh_pins[pin].part];
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        nh_talker *t = talker_at(d, i);
        int own[2];
        if (!t->aloud || !is_serial(t->kind)) {
            continue;
        }
        ends_of(t, true, own);
        if (own[0] == pin) {
            t->rests = (uint8_t)out;
            t->aloud = out != NH_Z;
            if (!t->aloud) {
                talk_next(d);
            }
            return t->aloud;
        }
    }
    return false;
}

/* Those who are told of a pulse train hear of it again when its next period begins. */
static void ask_again(nh_device *d, nh_train *t) {
    nh_time now = nh_time_of(d);
    t->ask = true;
    if (t->told && t->period && t->next == NH_NEVER) {
        t->next = t->start + ((now - t->start) / t->period + 1) * t->period;
    }
}

/* Asks again for what comes to these pins of a part. */
static void ask_at(nh_device *d, int first, int pins) {
    bool any = false;
    for (int i = 0; i < d->trains; i++) {
        nh_train *t = train_at(d, i);
        source s = {-1, {t->pin, -1}, false};
        if (!t->period) {
            continue;
        }
        collect(NULL, &s);
        for (int k = 0; k < here.count; k++) {
            for (int pin = first; pin < first + pins; pin++) {
                if (nh_pins[pin].input && nh_pins[pin].net == here.node[k] && pin != t->pin) {
                    ask_again(d, t);
                    any = true;
                    break;
                }
            }
        }
    }
    if (any) {
        talk_next(d);
    }
}

/* Asks again for all pulses that may get to one of these nets. */
static void ask_around(nh_device *d, const int *nets, int count) {
    bool any = false;
    for (int i = 0; i < d->trains; i++) {
        source s = {-1, {train_at(d, i)->pin, -1}, false};
        if (is_fixed(nh_pins[s.pin[0]].net)) {
            continue;
        }
        collect(NULL, &s);
        bool near = false;
        for (int k = 0; k < count; k++) {
            near |= nets[k] >= 0 && place[nets[k]];
        }
        if (near) {
            train_at(d, i)->rewired = true;
            ask_again(d, train_at(d, i));
            any = true;
        }
    }
    if (any) {
        talk_next(d);
    }
}

void nh_talk_param(nh_device *d, int param) {
    if (joint_of[param] < 0) {
        return;
    }
    const nh_joint_info *j = &nh_joints[joint_of[param]];
    for (int e = 0; e < 3; e++) {
        d->wiring += j->at[e] >= 0 && chatty(d)[j->at[e]];
    }
    /* Where one of another kind is, there are edges anyway. */
    if (d->trains && (j->kind == NH_J_RESISTOR || j->kind == NH_J_SWITCH)) {
        ask_around(d, j->at, 2);
    }
}

void nh_talk_touch(nh_device *d, int net, const nh_injection *what) {
    bool source = what->kind == NH_INJ_SOURCE;
    *touch_at(d, net) = (nh_touch){
        .volts = source ? what->volts : 0,
        .siemens = source ? 1 / fmax(what->ohms, 1e-3) : 0,
        .there = what->kind != NH_INJ_NONE,
    };
    d->wiring++;
    ask_around(d, &net, 1);
}

/* --------------------------------------------------------- for the scheduler */

void nh_talk_due(nh_device *d) {
    if (!talker_due(d) && !train_due(d)) {
        nh_die("nobody has anything to say");
    }
    talk_next(d);
}

/* Before the model is told. What a part was saying breaks off when its supply goes, and so do its pulses. */
void nh_talk_power(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    d->wiring++;
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        nh_talker *t = talker_at(d, i);
        if (t->sending && !t->cut && !is_clocked(t)) {
            t->queued = 1;
            t->cut = true;
            t->aloud = t->taking = false;
            t->ends = d->now;
        } else if (!t->cut) {
            begin_talker(d, i);
        }
    }
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        nh_train_ends(d, pin);
    }
    talk_next(d);
}

/* ------------------------------------------------------------------ services */

static nh_talker *port_of(nh_device *d, const nh_part *p, const char *service, int port, int *number) {
    const nh_part_info *info = &nh_parts[p->index];
    for (int i = info->first_talker; i < info->first_talker + info->talkers; i++) {
        if (nh_talkers[i].port == port) {
            *number = i;
            return talker_at(d, i);
        }
    }
    nh_die("`%s`: %s() for port %d, which carries no messages", info->path, service, port);
}

void nh_send(nh_part *p, int port, const nh_msg *m) {
    nh_device *d = nh_acting(p, "nh_send");
    int i;
    nh_talker *t = port_of(d, p, "nh_send", port, &i);
    const char *path = nh_parts[p->index].path;
    if (!p->on || !t->kind) {
        return;
    }
    int most = t->kind == NH_CAN ? 64 : is_clocked(t) ? 32 : 9;
    if (!m->bit_ps || bits_of(m) > (is_can(t) ? 255 : most)) {
        nh_die("`%s`: nh_send() with bits of %u ps and %d of them", path, m->bit_ps, m->bits);
    }
    if (is_can(t) && (m->length > (m->flags & NH_FD ? 64 : 8) || fd_code(m->length) > 15)) {
        nh_die("`%s`: nh_send() with a frame of %d bytes", path, m->length);
    }
    if (is_usb(t) && ((m->id & 15) != (~m->id >> 4 & 15) || (m->id & 3) == 0 || m->length > 64)) {
        nh_die("`%s`: nh_send() with a packet %02x of %d bytes", path, m->id & 0xff, m->length);
    }
    if ((is_pair(t->kind) && !is_usb(t)) || is_target(t) || is_ear(d, i)) {
        nh_die("`%s`: nh_send() at port %d, which only passes on or answers", path, port);
    }
    if (t->queued == NH_QUEUE) {
        nh_die("`%s`: nh_send() with %d messages waiting at port %d; the next may follow sent()", path, NH_QUEUE, port);
    }
    nh_msg *own = &t->queue[t->queued++];
    *own = *m;
    stirs(d, i);
    if (!is_can(t) && !is_usb(t)) {
        own->length = is_sound(t) ? 8 : (uint8_t)((bits_of(m) + 7) / 8);
    }
    if (t->queued == 1) {
        nh_time now = nh_time_of(d) + (is_usb(t) ? USB_PAUSE * (nh_time)m->bit_ps : 0);
        t->begins = t->free > now ? t->free : now;
        talk_next(d);
    }
}

bool nh_can_send(nh_part *p, int port) {
    int i;
    nh_device *d = nh_acting(p, "nh_can_send");
    return port_of(d, p, "nh_can_send", port, &i)->queued < NH_QUEUE;
}

/* Whether a message from here reaches a port that hears it (`heard`) or passes it on (`passed`). */
static bool reaches(nh_part *p, const char *service, int port, bool heard, bool passed) {
    int i;
    nh_device *d = nh_acting(p, service);
    if (!port_of(d, p, service, port, &i)->kind || !p->on) {
        return false;
    }
    know_ways(d, i);
    for (int k = 0; k < nh_board.talkers; k++) {
        const nh_way *way = way_at(d, i, k);
        if (k != i && ((heard && way->how != NOTHING) || (passed && way->through))) {
            return true;
        }
    }
    return false;
}

bool nh_hearing(nh_part *p, int port) {
    return reaches(p, "nh_hearing", port, true, true);
}

bool nh_passed_on(nh_part *p, int port) {
    return reaches(p, "nh_passed_on", port, false, true);
}

bool nh_shows(nh_part *p, int port) {
    int i;
    const nh_talker *t = port_of(nh_acting(p, "nh_shows"), p, "nh_shows", port, &i);
    return t->aloud && is_serial(t->kind);
}

void nh_listen(nh_part *p, int port, const nh_msg *as) {
    nh_device *d = nh_acting(p, "nh_listen");
    int i;
    nh_talker *t = port_of(d, p, "nh_listen", port, &i);
    if (!p->on) {
        return;
    }
    bool comes_on = as && !t->set, was_deaf = t->deaf;
    t->deaf = !as;
    t->set = as != NULL;
    if (!as) {
        t->taking = false;
        talk_next(d);
        return;
    }
    t->as = *as;
    if (!is_clocked(t) && !as->bit_ps) {
        nh_die("`%s`: nh_listen() at a rate of nothing", nh_parts[p->index].path);
    }
    if (was_deaf) {
        t->hears = nh_time_of(d);
    }
    for (int k = 0; comes_on && is_serial(t->kind) && k < nh_board.talkers; k++) {
        /* What is under way since before this port was there reaches it as well, and is told as a message. */
        if (talker_at(d, k)->sending && is_serial(talker_at(d, k)->kind)) {
            know_ways(d, k);
        }
    }
    int in[2];
    ends_of(t, false, in);
    if (comes_on && as->flags & NH_FROM_LOW && is_serial(t->kind) && in[0] >= 0 && !is_told(d, i) &&
        !nh_circuit_level(nh_circuit_at(d), in[0])) {
        begin_to_take(d, i, nh_time_of(d));
        talk_next(d);
    }
}

nh_when nh_when_of(nh_part *p, int port) {
    int i;
    return port_of(nh_acting(p, "nh_when_of"), p, "nh_when_of", port, &i)->word;
}

void nh_answer_from(nh_part *p, int port, nh_time when, uint32_t before) {
    int i;
    nh_talker *t = port_of(nh_acting(p, "nh_answer_from"), p, "nh_answer_from", port, &i);
    t->settles = when;
    t->before = before;
}

void nh_pass(nh_part *p, int from, int to, nh_time delay, bool on) {
    nh_device *d = nh_acting(p, "nh_pass");
    int i, k, pin[2];
    nh_talker *t = port_of(d, p, "nh_pass", from, &i);
    const nh_talker *other = port_of(d, p, "nh_pass", to, &k);
    if (!p->on) {
        return;
    }
    int free = t->to[0] == k || (t->to[1] != k && t->to[0] < 0) ? 0 : 1;
    if (t->to[free] >= 0 && t->to[free] != k) {
        nh_die("`%s`: nh_pass() from port %d to more than two others", nh_parts[p->index].path, from);
    }
    /* What the model has said since at `to` stays when it only says the same again. */
    if (t->relays && (on ? t->to[free] == k && t->later[free] == delay : t->to[free] < 0)) {
        return;
    }
    t->to[free] = on ? k : -1;
    t->later[free] = delay;
    t->relays = true;
    d->wiring++;
    ends_of(other, true, pin);
    if (!is_pair(other->kind) && pin[0] >= 0) {
        nh_put(d, pin[0], on ? NH_HIGH : NH_Z);
    }
}

void nh_attach(nh_part *p, int port, nh_wire kind, const int pins[4]) {
    nh_device *d = nh_acting(p, "nh_attach");
    int i;
    nh_talker *t = port_of(d, p, "nh_attach", port, &i);
    const nh_part_info *info = &nh_parts[p->index];
    if (port < NH_CHIP_PORT) {
        nh_die("`%s`: nh_attach() for port %d, whose pins are in its package", info->path, port);
    }
    if (!p->on) {
        return;
    }
    if (t->aloud && t->kind == NH_SPI && t->pins[0] >= 0) { /* the clock goes back to its rest */
        nh_put(d, t->pins[0], t->queue[0].flags & NH_CPOL ? NH_HIGH : NH_LOW);
    } else if (t->aloud && is_sound(t) && t->pins[0] >= 0) {
        nh_put(d, t->pins[0], NH_LOW);
    }
    begin_talker(d, i);
    t->kind = (uint8_t)kind;
    for (int k = 0; k < 4; k++) {
        int pin = kind ? pins[k] : NH_NOWHERE;
        if (pin != NH_NOWHERE && (pin < 0 || pin >= info->pins)) {
            nh_die("`%s`: nh_attach() for pin %d of %d", info->path, pin, info->pins);
        }
        t->pins[k] = pin == NH_NOWHERE ? -1 : info->first_pin + pin;
    }
    listen_around(d, t->pins, kind == NH_I2S ? 4 : 3);
    d->wiring++;
    talk_next(d);
}

static void pulse(nh_part *p, const char *service, int pin, double hertz, double duty, bool around) {
    nh_device *d = nh_acting(p, service);
    const nh_part_info *info = &nh_parts[p->index];
    if (pin < 0 || pin >= info->pins || !nh_pins[info->first_pin + pin].sends) {
        nh_die("`%s`: %s() for pin %d, which has no output", info->path, service, pin);
    }
    if (!(hertz > 0 && hertz <= 1e8) || !(duty >= 0 && duty <= 1)) {
        nh_die("`%s`: %s() with %g Hz and a duty of %g", info->path, service, hertz, duty);
    }
    if (!p->on) {
        return;
    }
    int n = info->first_pin + pin;
    if (duty > 0) {
        nh_raises(d, n);
    }
    nh_time now = nh_time_of(d), period = (nh_time)((double)NH_S / hertz + 0.5);
    nh_train *t = train_of(d, n);
    if (!t) {
        if (d->trains == NH_TRAINS) {
            nh_die("`%s`: %s() for more than %d pins at once", info->path, service, NH_TRAINS);
        }
        t = train_at(d, d->trains++);
        *t = (nh_train){.pin = n};
    } else if (t->period && t->next_period == period && t->next_duty == duty && t->next_around == around) {
        return;
    }
    bool begins = !t->period || now == t->start;
    t->next_period = period;
    t->next_duty = duty;
    t->next_around = around;
    if (!t->period) {
        t->period = period;
        t->start = now;
        t->ask = true;
    }
    if (t->told) {
        ask_again(d, t);
    }
    if (begins) {
        t->rise = t->fall = NH_NEVER;
        t->next = now;
    }
    talk_next(d);
}

void nh_pwm(nh_part *p, int pin, double hertz, double duty) {
    pulse(p, "nh_pwm", pin, hertz, duty, false);
}

void nh_pwm_around(nh_part *p, int pin, double hertz, double duty) {
    pulse(p, "nh_pwm_around", pin, hertz, duty, true);
}

bool nh_pulses_heard(nh_part *p, int pin) {
    nh_device *d = nh_acting(p, "nh_pulses_heard");
    const nh_part_info *info = &nh_parts[p->index];
    if (pin < 0 || pin >= info->pins || !nh_pins[info->first_pin + pin].sends) {
        nh_die("`%s`: nh_pulses_heard() for pin %d, which has no output", info->path, pin);
    }
    return p->on && all_know(d, info->first_pin + pin);
}

void nh_pulses_again(nh_part *p, int pin) {
    nh_device *d = nh_acting(p, "nh_pulses_again");
    const nh_part_info *info = &nh_parts[p->index];
    if (pin < 0 || pin >= info->pins || !nh_pins[info->first_pin + pin].input) {
        nh_die("`%s`: nh_pulses_again() for pin %d, which is no input", info->path, pin);
    }
    if (!p->on) {
        return;
    }
    int n = info->first_pin + pin;
    ask_at(d, n, 1);
    for (int i = 0; i < d->trains; i++) {
        nh_train *t = train_at(d, i);
        if (t->told && t->period && told_at(d)[n] == t->pin + 1) {
            t->shows = true;
            t->next = nh_time_of(d);
        }
    }
    talk_next(d);
}
