/* The bus servo STS3215 in a device: its wire bit by bit, its motor every millisecond. What it
 * does with bytes stands in sts.h, what the motor does in motor.h. */
#include "nh_model.h"

#include "sts.h"

enum { START_BIT = 0, STOP_BIT = 9 };

/* Where its electronics start and stop. The datasheet only says 4 V to 14 V; the lower one is an
 * estimate. */
#define ON_VOLTS 4.0
#define OFF_VOLTS 3.5

typedef struct servo {
    sts s;
    nh_time tick;
    bool alive;     /* it has a supply */
    double from;    /* the angle at the start, rad: there the shaft counts from 0 */
    double inertia; /* what the shaft was told last, kg m2 */
    double lowest, highest;

    bool receiving;
    uint8_t rx_bit, rx_byte;
    nh_time rx_start;

    bool sending; /* or waiting to begin */
    uint8_t tx_bit;
    uint16_t tx_byte;
    nh_time tx_start;
    double tx_baud, rx_baud;
    sts_answer answer;

    uint8_t told; /* one bit for each thing that is not modelled */
} servo;

static sts_kind kind_of(nh_part *p) {
    return (sts_kind){
        .motor =
            {
                .kt = nh_param(p, PARAM_KT),
                .ohms = nh_param(p, PARAM_OHMS),
                .inertia = nh_param(p, PARAM_INERTIA),
                .viscous = nh_param(p, PARAM_VISCOUS),
                .friction = nh_param(p, PARAM_FRICTION),
                .by_motor = nh_param(p, PARAM_BY_MOTOR),
                .by_load = nh_param(p, PARAM_BY_LOAD),
                .still = nh_param(p, PARAM_STILL),
                .still_by_motor = nh_param(p, PARAM_STILL_BY_MOTOR),
                .still_by_load = nh_param(p, PARAM_STILL_BY_LOAD),
                .still_by_motor2 = nh_param(p, PARAM_STILL_BY_MOTOR2),
                .still_by_load2 = nh_param(p, PARAM_STILL_BY_LOAD2),
                .slow = nh_param(p, PARAM_SLOW),
                .steep = nh_param(p, PARAM_STEEP),
                .gear = nh_param(p, PARAM_GEAR),
            },
        .gain = nh_param(p, PARAM_GAIN),
        .full_speed = nh_param(p, PARAM_SPEED),
        .volts_max = nh_param(p, PARAM_VOLTS_MAX),
        .idle_amps = nh_param(p, PARAM_IDLE),
    };
}

static nh_time bits_after(nh_time start, double baud, double bits) {
    return start + (nh_time)(bits * (double)NH_S / baud);
}

static nh_time receive_time(const servo *v) {
    return v->receiving ? bits_after(v->rx_start, v->rx_baud, v->rx_bit + 0.5) : NH_NEVER;
}

static nh_time send_time(const servo *v) {
    return v->sending ? bits_after(v->tx_start, v->tx_baud, v->tx_byte * 10.0 + v->tx_bit) : NH_NEVER;
}

static void plan(nh_part *p, const servo *v) {
    nh_time t = v->tick, rx = receive_time(v), tx = send_time(v);
    t = rx < t ? rx : t;
    nh_wake_at(p, tx < t ? tx : t);
}

static void once(nh_part *p, servo *v, uint8_t bit, bool is, const char *what) {
    if (!is || (v->told & bit))
        return;
    v->told |= bit;
    nh_note(p, "%s is not modelled: the servo goes on without it", what);
}

static void admit(nh_part *p, servo *v) {
    once(p, v, 1, v->s.reg[STS_I] != 0, "the integral part of the position loop (register 23)");
    once(p, v, 2, v->s.reg[STS_RESOLUTION] != 1, "a coarser angle (register 30)");
    once(p, v, 4, v->s.reg[STS_PHASE] & 0x81, "another direction (register 18)");
    once(p, v, 8, v->s.reg[STS_TORQUE] == 2, "a torque limit for braking (register 48)");
}

static shaft_load load_of(nh_part *p) {
    double degree = 3.14159265358979323846 / 180;
    double one = nh_stimulus(p, STIM_LOW) * degree, other = nh_stimulus(p, STIM_HIGH) * degree;
    return (shaft_load){
        .torque = nh_stimulus(p, STIM_TORQUE),
        .inertia = nh_stimulus(p, STIM_INERTIA),
        .low = fmin(one, other),
        .high = fmax(one, other),
    };
}

/* The electronics start and stop with the supply. The motor and its gears are there without it. */
static void look_at_supply(nh_part *p, servo *v, const sts_kind *k, double volts) {
    if (v->alive ? volts >= OFF_VOLTS : volts < ON_VOLTS)
        return;
    v->alive = !v->alive;
    v->receiving = v->sending = false;
    nh_pull(p, PIN_SIGNAL, v->alive ? NH_HIGH : NH_Z);
    if (v->alive)
        sts_wakes(&v->s, k);
    else
        nh_drive(p, PIN_SIGNAL, NH_Z);
}

/* What this servo and the bench add to the shaft beside torque. */
static void tell_shaft(nh_part *p, servo *v, const shaft_load *l, double own) {
    if (v->inertia != own + l->inertia)
        nh_inertia(p, PIN_OUT, v->inertia = own + l->inertia);
    if (v->lowest != l->low || v->highest != l->high) {
        v->lowest = l->low, v->highest = l->high;
        nh_stops(p, PIN_OUT, l->low - v->from, l->high - v->from);
    }
}

/* motor.h finds the speed that the shaft will have in a millisecond with all that hangs on it, with
 * the losses of the gears that depend on that. The shaft is told the torque of the winding and what
 * rubs, each for itself: friction told as a torque would throw a joint back that comes to its stop. */
static void tick(nh_part *p, servo *v) {
    sts_kind k = kind_of(p);
    shaft_load l = load_of(p);
    double volts = nh_volts(p, PIN_VCC), air = nh_stimulus(p, STIM_TEMPERATURE), amps = 0;
    motor *m = &v->s.m;
    tell_shaft(p, v, &l, k.motor.inertia);
    nh_shaft_load others = nh_on_shaft(p, PIN_OUT);
    l.torque += others.torque;
    l.inertia += others.inertia;
    m->angle = v->from + nh_angle(p, PIN_OUT);
    m->speed = nh_speed(p, PIN_OUT);
    look_at_supply(p, v, &k, volts);
    uint8_t before = v->s.reg[STS_STATUS];
    if (v->alive)
        amps = sts_tick(&v->s, &k, volts, &l, air);
    else
        motor_step(&k.motor, m, &l, BRIDGE_OPEN, 0, air, TICK_SECONDS);
    nh_load(p, PIN_VCC, amps);
    nh_friction(p, PIN_OUT, m->dry, m->viscous);
    nh_torque(p, PIN_OUT, m->drive + l.torque - others.torque);
    uint8_t new = v->s.reg[STS_STATUS] & ~before;
    if (new)
        nh_note(p, "servo %u reports%s%s%s%s", v->s.reg[STS_ID], new &STS_BAD_VOLTS ? " a wrong voltage" : "",
                new &STS_HOT ? " heat" : "", new &STS_OVERCURRENT ? " too much current" : "",
                new &STS_OVERLOADED ? " an overload" : "");
    v->tick += NH_MS;
}

static void byte_came(nh_part *p, servo *v) {
    sts_kind k = kind_of(p);
    double baud = sts_baud(&v->s);
    sts_answer a;
    if (!sts_hear(&v->s, &k, v->rx_byte, nh_now(p), &a)) {
        admit(p, v);
        return;
    }
    admit(p, v);
    v->answer = a;
    v->sending = true;
    v->tx_baud = baud; /* also if the question has changed it */
    v->tx_byte = v->tx_bit = 0;
    v->tx_start = bits_after(nh_now(p), baud, 0.5) + a.after;
}

static void look_at_bit(nh_part *p, servo *v) {
    bool high = nh_level(p, PIN_SIGNAL);
    if (v->rx_bit == START_BIT) {
        v->receiving = !high;
        v->rx_byte = 0;
    } else if (v->rx_bit < STOP_BIT) {
        v->rx_byte |= (uint8_t)(high << (v->rx_bit - 1));
    } else {
        v->receiving = false;
        if (high)
            byte_came(p, v);
    }
    v->rx_bit++;
}

/* Lets the wire go after the last stop bit. */
static void next_bit(nh_part *p, servo *v) {
    if (v->tx_byte == v->answer.length) {
        v->sending = false;
        nh_drive(p, PIN_SIGNAL, NH_Z);
        return;
    }
    v->receiving = false; /* does not listen to itself */
    uint32_t frame = (uint32_t)v->answer.bytes[v->tx_byte] << 1 | 1u << STOP_BIT;
    nh_drive(p, PIN_SIGNAL, frame >> v->tx_bit & 1 ? NH_HIGH : NH_LOW);
    if (++v->tx_bit > STOP_BIT) {
        v->tx_bit = 0;
        v->tx_byte++;
    }
}

static void power(nh_part *p, void *state, bool on) {
    servo *v = state;
    if (!on)
        return;
    sts_kind k = kind_of(p);
    shaft_load l = load_of(p);
    v->from = v->s.m.angle = nh_param(p, PARAM_ANGLE) * STS_RADIANS * STS_STEPS / 360;
    sts_start(&v->s, &k, nh_stimulus(p, STIM_TEMPERATURE));
    v->s.reg[STS_ID] = v->s.kept[STS_ID] = (uint8_t)nh_param(p, PARAM_ID);
    v->alive = nh_volts(p, PIN_VCC) >= ON_VOLTS;
    nh_load(p, PIN_VCC, v->alive ? k.idle_amps : 0);
    tell_shaft(p, v, &l, k.motor.inertia);
    v->tick = nh_now(p) + NH_MS;
    plan(p, v);
}

static void wake(nh_part *p, void *state) {
    servo *v = state;
    nh_time now = nh_now(p);
    if (receive_time(v) <= now)
        look_at_bit(p, v);
    if (send_time(v) <= now)
        next_bit(p, v);
    if (v->tick <= now)
        tick(p, v);
    plan(p, v);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    servo *v = state;
    bool speaks = v->sending && (v->tx_byte || v->tx_bit);
    if (pin != PIN_SIGNAL || high || v->receiving || speaks || !v->alive)
        return;
    v->receiving = true;
    v->rx_bit = START_BIT;
    v->rx_baud = sts_baud(&v->s);
    v->rx_start = nh_now(p);
    plan(p, v);
}

const nh_model sts3215 = {
    .name = "sts3215",
    .state_size = sizeof(servo),
    .power = power,
    .wake = wake,
    .edge = edge,
};
