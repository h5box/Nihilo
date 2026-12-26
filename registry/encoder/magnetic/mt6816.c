/* MagnTek MT6816 after its datasheet, version 2.1 (December 2022). HVPP chooses what the
 * three lines are: SPI when it is high, A, B and Z when it is low.
 *
 * Not in here: writing registers and the memory behind them, U, V and W, SPI with three wires. */
#include "magnet.h"

#define START (16 * NH_MS)
#define LAG 1e-6
#define LIMIT 0.75         /* 6: typical, in place */
#define SLOPE (0.75 / 0.3) /* 1.5 degrees at 0.3 mm */
#define NOISE (0.005 / 360)
#define FASTEST (25000.0 / 60)
#define WEAKEST 30.0 /* 5: mT */
#define PWM_CLOCK 250e-9
#define HYSTERESIS (0.022 / 360)
#define SELECT_TIME (100 * NH_NS)
#define CLOCK_PERIOD (64 * NH_NS)

typedef struct mt6816 {
    magnet magnet;
    steps abz;
    pulse pwm;
    nh_time ready_at;
    bool pulses;
    uint16_t held; /* the angle that register 3 told */

    uint8_t in, out, bits;
    bool selected;
    nh_time select_at, edge_at;
} mt6816;

static double seen(nh_part *p, const mt6816 *m) {
    return magnet_seen(p, &m->magnet, LAG, LIMIT, SLOPE);
}

static uint8_t read_register(nh_part *p, mt6816 *m, unsigned reg) {
    if (nh_now(p) < m->ready_at)
        return 0;
    if (reg == 3) {
        double turns = seen(p, m) + NOISE * magnet_noise(&m->magnet);
        m->held = (uint16_t)(magnet_code(turns, 14) << 2 | (nh_stimulus(p, STIM_FIELD) < WEAKEST) << 1);
        unsigned bits = m->held;
        bits ^= bits >> 8;
        bits ^= bits >> 4;
        bits ^= bits >> 2;
        m->held |= (bits ^ bits >> 1) & 1;
        return (uint8_t)(m->held >> 8);
    }
    if (reg == 4)
        return (uint8_t)m->held;
    if (reg == 5)
        return (uint8_t)((fabs(magnet_speed(p, &m->magnet)) > FASTEST) << 3);
    nh_fault(p, "the program reads register 0x%02x: the datasheet tells only of 3, 4 and 5", reg);
    return 0;
}

static void go_on(nh_part *p, mt6816 *m) {
    if (nh_now(p) < m->ready_at) {
        nh_wake_at(p, m->ready_at);
        return;
    }
    double turns = seen(p, m);
    int per_turn = 4 * (int)nh_param(p, PARAM_PULSES);
    if (pulse_turns(p, &m->pwm, 16 + magnet_code(turns, 12), PWM_CLOCKS))
        nh_drive(p, PIN_OUT, m->pwm.high ? NH_HIGH : NH_LOW);
    nh_time next = m->pwm.next;
    if (!nh_level(p, PIN_HVPP)) {
        if (!m->pulses)
            m->abz.at = (long long)floor(turns * per_turn);
        m->pulses = true;
        steps_follow(p, &m->abz, turns, magnet_speed(p, &m->magnet), per_turn, HYSTERESIS * per_turn);
        steps_show(p, &m->abz, PIN_B_V, PIN_A_U);
        nh_drive(p, PIN_Z_W, steps_within(&m->abz, per_turn) < (int)nh_param(p, PARAM_INDEX) ? NH_HIGH : NH_LOW);
        next = earlier(next, earlier(m->abz.next, nh_now(p) + MAGNET_LOOK));
    }
    nh_wake_at(p, next);
}

/* Mode 3, eight bits of command and eight of data: 8.6.3. */
static void select_chip(nh_part *p, mt6816 *m, bool high) {
    if (high && m->selected && m->bits % 16)
        nh_fault(p, "an SPI frame of %u bits: they have 16", m->bits);
    if (!high && !nh_level(p, PIN_Z_W))
        nh_fault(p, "SCK is low when CSN falls: this chip wants SPI mode 3");
    m->selected = !high;
    m->bits = 0;
    m->edge_at = 0;
    m->select_at = nh_now(p);
    nh_drive(p, PIN_B_V, NH_Z);
}

static void take(nh_part *p, mt6816 *m, bool bit) {
    (void)p;
    m->in = (uint8_t)(m->in << 1 | bit);
    m->bits = m->bits < 255 ? m->bits + 1 : 255;
}

static bool give(nh_part *p, mt6816 *m) {
    if (m->bits == 8) {
        if (!(m->in & 0x80))
            nh_fault(p, "the program writes a register: this model does not");
        m->out = read_register(p, m, m->in & 0x7f);
    }
    return m->bits >= 8 && m->bits < 16 && m->out >> (15 - m->bits) & 1;
}

/* The first edge of the clock in a frame. */
static void begins(nh_part *p, const mt6816 *m, nh_time now) {
    if (!m->edge_at && now - m->select_at < SELECT_TIME)
        nh_fault(p, "SCK falls %.0f ns after CSN, at least 100 ns are needed", (double)(now - m->select_at) / NH_NS);
}

static void clock(nh_part *p, mt6816 *m, bool high) {
    nh_time now = nh_now(p);
    if (!m->selected)
        return;
    if (high) {
        take(p, m, nh_level(p, PIN_A_U));
        return;
    }
    begins(p, m, now);
    if (m->edge_at && now - m->edge_at < CLOCK_PERIOD * 95 / 100)
        nh_fault(p, "SCK has a period of %.0f ns, at least 64 ns are needed", (double)(now - m->edge_at) / NH_NS);
    m->edge_at = now;
    bool bit = give(p, m);
    if (m->bits >= 8)
        nh_drive(p, PIN_B_V, bit ? NH_HIGH : NH_LOW);
}

static void power(nh_part *p, void *state, bool on) {
    mt6816 *m = state;
    if (!on)
        return;
    magnet_start(p, &m->magnet);
    m->pwm.clock = PWM_CLOCK;
    m->ready_at = nh_now(p) + START;
    nh_pull(p, PIN_CSN, NH_HIGH);
    nh_pull(p, PIN_HVPP, NH_LOW);
    nh_drive(p, PIN_OUT, NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPOL | NH_CPHA});
    nh_wake_at(p, m->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    mt6816 *m = state;
    if (pin == PIN_HVPP) {
        nh_drive(p, PIN_A_U, NH_Z);
        nh_drive(p, PIN_B_V, NH_Z);
        nh_drive(p, PIN_Z_W, NH_Z);
        m->pulses = false;
        go_on(p, m);
    }
    if (!nh_level(p, PIN_HVPP))
        return;
    if (pin == PIN_CSN)
        select_chip(p, m, high);
    if (pin == PIN_Z_W)
        clock(p, m, high);
}

/* The bits of a transfer that comes as a message, one by one. As everywhere in the runtime the first edge of the
 * clock comes half a bit after the start. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    mt6816 *m = state;
    if (!nh_level(p, PIN_HVPP))
        return 1;
    if (bits) {
        nh_when w = nh_when_of(p, port);
        nh_time first = w.from + w.bit_ps / 2;
        begins(p, m, first);
        m->edge_at = first;
        take(p, m, in);
    }
    return give(p, m);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    mt6816 *m = state;
    magnet_stimulus(p, &m->magnet, index, value);
    go_on(p, m);
}

const nh_model mt6816_model = {
    .name = "mt6816",
    .state_size = sizeof(mt6816),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
