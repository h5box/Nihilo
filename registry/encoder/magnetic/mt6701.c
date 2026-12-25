/* MagnTek MT6701 after its datasheet, version 1.6 (May 2022). MODE and CSN choose what the
 * three lines are: A, B and Z with MODE low; I2C with both high; SSI while CSN is low.
 *
 * The QFN has lines of their own for U, V and W: they are shown beside A, B and Z, once in a turn.
 *
 * Not in here: I2C, and with it changes of the registers, so the options of the PWM output, more
 * than one pair of poles and U, V and W on the lines of the SOP; the output for a knob that is
 * pushed. */
#include "magnet.h"

#define START (32 * NH_MS)        /* 5: at most */
#define PULSES_START (50 * NH_MS) /* 7.3 */
#define LAG 5e-6
#define LIMIT 1.0         /* 5: typical, in place */
#define SLOPE (0.5 / 0.3) /* 1.5 degrees at 0.3 mm */
#define NOISE (0.01 / 360)
#define FASTEST (55000.0 / 60)
#define WEAKEST 20.0 /* 6: 200 to 1000 gauss, here in mT */
#define STRONGEST 100.0
#define PWM_CLOCK 244e-9
#define SELECT_TIME (100 * NH_NS)
#define CLOCK_PERIOD (64 * NH_NS)
/* The analog output is set anew so often while the shaft turns. */
#define ANALOG_LOOK (100 * NH_US)

enum { TURNING = 0x29, PULSES = 0x30, ZERO = 0x32, HYSTERESIS = 0x34, OUTPUT = 0x38 };
enum { REGISTERS = 0x41 };
/* Bits of OUTPUT. */
enum { PWM_SLOW = 1 << 7, PWM_INVERTED = 1 << 6, AS_PWM = 1 << 5 };

typedef struct mt6701 {
    magnet magnet;
    steps abz;
#ifdef PIN_U
    steps uvw;
#endif
    pulse pwm;
    nh_time ready_at, pulses_at, output_at;
    bool pulses;

    uint8_t own[REGISTERS];

    uint32_t frame;
    uint8_t bits;
    bool selected;
    nh_time select_at, edge_at;
} mt6701;

static double seen(nh_part *p, const mt6701 *m) {
    double turns = magnet_seen(p, &m->magnet, LAG, LIMIT, SLOPE);
    double zero = ((m->own[ZERO] & 15) << 8 | m->own[ZERO + 1]) / 4096.0;
    return (m->own[TURNING] & 2 ? -turns : turns) - zero;
}

static uint16_t angle(nh_part *p, mt6701 *m) {
    if (nh_now(p) < m->ready_at)
        return 0;
    return (uint16_t)magnet_code(seen(p, m) + NOISE * magnet_noise(&m->magnet), 14);
}

static unsigned status(nh_part *p, const mt6701 *m) {
    double field = nh_stimulus(p, STIM_FIELD);
    unsigned magnet = field > STRONGEST ? 1 : field < WEAKEST ? 2 : 0;
    return (unsigned)(fabs(magnet_speed(p, &m->magnet)) > FASTEST) << 3 | magnet;
}

/* x^6 + x + 1 over the 18 bits before it, the first bit first: 7.8.2. */
static unsigned crc6(uint32_t data) {
    unsigned crc = 0;
    for (int i = 17; i >= 0; i--) {
        unsigned top = (crc >> 5 ^ data >> i) & 1;
        crc = (crc << 1 & 0x3f) ^ (top ? 3 : 0);
    }
    return crc;
}

/* ------------------------------------------------------------- lines that move */

static void show_pulses(nh_part *p, mt6701 *m) {
    static const uint8_t WIDTH[] = {1, 2, 4, 8, 12, 16, 0, 1};
    static const double SLACK[] = {1, 2, 4, 8, 0, 0.25, 0.5, 1};
    int per_turn = 4 * ((m->own[PULSES] & 3) << 8 | m->own[PULSES + 1]) + 4;
    int width = WIDTH[m->own[ZERO] >> 4 & 7];
    double slack = SLACK[(m->own[ZERO] >> 7) << 2 | m->own[HYSTERESIS] >> 6];
    double turns = seen(p, m), hertz = (m->own[TURNING] & 2 ? -1 : 1) * magnet_speed(p, &m->magnet);
    if (!m->pulses)
        m->abz.at = (long long)floor(turns * per_turn);
#ifdef PIN_U
    if (!m->pulses)
        m->uvw.at = (long long)floor(turns * 6);
    steps_follow(p, &m->uvw, turns, hertz, 6, 0);
    int sixth = (int)steps_within(&m->uvw, 6); /* figure 13 */
    nh_drive(p, PIN_U, sixth < 3 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_V, sixth >= 2 && sixth < 5 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_W, sixth < 1 || sixth >= 4 ? NH_HIGH : NH_LOW);
#endif
    m->pulses = true;
    steps_follow(p, &m->abz, turns, hertz, per_turn, slack);
    steps_show(p, &m->abz, PIN_B, PIN_A);
    nh_drive(p, PIN_Z, steps_within(&m->abz, per_turn) < (width ? width : per_turn / 2) ? NH_HIGH : NH_LOW);
}

static void show_output(nh_part *p, mt6701 *m) {
    double supply = nh_volts(p, PIN_VDD);
    unsigned code = magnet_code(seen(p, m), 12), output = m->own[OUTPUT];
    if (!(output & AS_PWM)) {
        nh_tune(p, ELEM_LEVEL_VOLTS, supply * code / 4095);
        m->output_at = nh_now(p) + ANALOG_LOOK;
        return;
    }
    m->pwm.clock = output & PWM_SLOW ? 2 * PWM_CLOCK : PWM_CLOCK;
    if (pulse_turns(p, &m->pwm, 16 + code, PWM_CLOCKS))
        nh_tune(p, ELEM_LEVEL_VOLTS, m->pwm.high != !!(output & PWM_INVERTED) ? supply : 0);
    m->output_at = m->pwm.next;
}

static void go_on(nh_part *p, mt6701 *m) {
    nh_time now = nh_now(p), next;
    if (now < m->ready_at) {
        nh_wake_at(p, m->ready_at);
        return;
    }
    show_output(p, m);
    next = m->output_at;
    if (!nh_level(p, PIN_MODE)) {
        if (now >= m->pulses_at) {
            show_pulses(p, m);
            next = earlier(next, earlier(m->abz.next, now + MAGNET_LOOK));
#ifdef PIN_U
            next = earlier(next, m->uvw.next);
#endif
        } else {
            next = earlier(next, m->pulses_at);
        }
    }
    nh_wake_at(p, next);
}

/* ------------------------------------------------------------------------ SSI */

static void select_chip(nh_part *p, mt6701 *m, bool high) {
    m->selected = !high;
    m->bits = 0;
    m->edge_at = 0;
    m->select_at = nh_now(p);
    if (high) {
        nh_drive(p, PIN_A, NH_Z);
        return;
    }
    uint32_t data = (uint32_t)angle(p, m) << 4 | status(p, m);
    m->frame = data << 6 | crc6(data);
}

static bool give(const mt6701 *m) {
    return m->bits < 24 && m->frame >> (23 - m->bits) & 1;
}

static void take(mt6701 *m) {
    m->bits = m->bits < 24 ? m->bits + 1 : 24;
}

/* The first edge of the clock in a frame. */
static void begins(nh_part *p, const mt6701 *m, nh_time now) {
    if (!m->edge_at && now - m->select_at < SELECT_TIME)
        nh_fault(p, "CLK begins %.0f ns after CSN has fallen, at least 100 ns are needed",
                 (double)(now - m->select_at) / NH_NS);
}

static void clock(nh_part *p, mt6701 *m, bool high) {
    if (!m->selected || !high)
        return;
    nh_time now = nh_now(p);
    begins(p, m, now);
    if (m->edge_at && now - m->edge_at < CLOCK_PERIOD * 95 / 100)
        nh_fault(p, "CLK has a period of %.0f ns, at least 64 ns are needed", (double)(now - m->edge_at) / NH_NS);
    m->edge_at = now;
    nh_drive(p, PIN_A, give(m) ? NH_HIGH : NH_LOW);
    take(m);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    mt6701 *m = state;
    if (!on)
        return;
#ifdef PARAM_PULSES
    unsigned pulses = (unsigned)nh_param(p, PARAM_PULSES) - 1, index = (unsigned)nh_param(p, PARAM_INDEX);
#else
    unsigned pulses = 0, index = 1; /* as MT6701QT-STD comes from the maker */
#endif
    magnet_start(p, &m->magnet);
    m->own[PULSES] = (uint8_t)(pulses >> 8);
    m->own[PULSES + 1] = (uint8_t)pulses;
    m->own[ZERO] = index > 1 ? 2 << 4 : 0; /* 4 steps wide or 1 */
    m->ready_at = nh_now(p) + START;
    m->pulses_at = nh_now(p) + PULSES_START;
    nh_pull(p, PIN_MODE, NH_HIGH);
    nh_pull(p, PIN_Z, NH_HIGH);
    nh_drive(p, PIN_PUSH, NH_LOW);
#ifdef PIN_U
    nh_drive(p, PIN_U, NH_LOW);
    nh_drive(p, PIN_V, NH_LOW);
    nh_drive(p, PIN_W, NH_LOW);
#endif
    nh_listen(p, PORT_SSI, &(nh_msg){.bits = 1, .flags = NH_CPHA});
    nh_wake_at(p, m->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    mt6701 *m = state;
    if (nh_level(p, PIN_MODE) && pin == PIN_Z)
        select_chip(p, m, high);
    if (nh_level(p, PIN_MODE) && pin == PIN_B)
        clock(p, m, high);
    if (pin == PIN_MODE) {
        nh_drive(p, PIN_A, NH_Z);
        nh_drive(p, PIN_B, NH_Z);
        nh_drive(p, PIN_Z, NH_Z);
        m->pulses = false;
        go_on(p, m);
    }
}

/* The bits of a transfer that comes as a message, one by one. As everywhere in the runtime the first edge of the
 * clock comes half a bit after the start. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    mt6701 *m = state;
    (void)in;
    if (!nh_level(p, PIN_MODE) || !m->selected)
        return 1;
    if (bits) {
        nh_when w = nh_when_of(p, port);
        nh_time first = w.from + w.bit_ps / 2;
        begins(p, m, first);
        m->edge_at = first;
        take(m);
    }
    return give(m);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    mt6701 *m = state;
    magnet_stimulus(p, &m->magnet, index, value);
    go_on(p, m);
}

const nh_model mt6701_model = {
    .name = "mt6701",
    .state_size = sizeof(mt6701),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
