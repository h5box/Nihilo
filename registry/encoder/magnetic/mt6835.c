/* MagnTek MT6835 after its datasheet, version 1.3 (December 2022): the angle over SPI, as pulses at A,
 * B and Z, as U, V and W, and as the width of a pulse at OUT, all at the same time.
 *
 * Not in here, but reported to whoever asks for it: its two calibrations, burning the registers, the
 * speed at OUT and the places of the pulse at Z other than the first. The bandwidth changes nothing. */
#include "magnet.h"

#define START (2 * NH_MS)         /* 5 */
#define PULSES_START (64 * NH_MS) /* 7.3 */
#define LAG 10e-6
#define LIMIT 0.5         /* 5: typical, in place */
#define SLOPE (0.5 / 0.3) /* 1 degree at most with 0.3 mm */
#define NOISE (0.0015 / 360)
#define FASTEST (120000.0 / 60)
#define WEAKEST 30.0  /* mT */
#define LEAST_VOLTS 3 /* the level of the warning is not published: where the operating range ends */
#define PWM_CLOCK 244e-9
#define SELECT_TIME (100 * NH_NS)
#define CLOCK_PERIOD (60 * NH_NS)

enum { ANGLE = 0x003, CHECK = 0x006, ABZ = 0x007, ZERO = 0x009, UVW = 0x00b, PWM = 0x00c, TURNING = 0x00d };
enum { BANDWIDTH = 0x011, TABLE = 0x013, REGISTERS = 0x0d3, CALIBRATION = 0x113 };
/* Commands: 7.6.3. */
enum { READ = 3, WRITE = 6, BURN = 12, SET_ZERO = 5, STREAM = 10 };
/* Bits of the second byte of ABZ, of UVW and of PWM. */
enum { ABZ_OFF = 2, AB_SWAP = 1, UVW_MUX = 1 << 5, UVW_OFF = 1 << 4 };
enum { NLC_EN = 1 << 5, PWM_SLOW = 1 << 4, PWM_LOW = 1 << 3 };

typedef struct mt6835 {
    magnet magnet;
    steps abz, uvw;
    pulse pwm;
    nh_time ready_at, pulses_at;
    bool pulses;

    uint8_t own[REGISTERS];
    uint32_t caught; /* angle and status when CSN fell */
    uint32_t held;   /* the same for the four registers that are being read */

    uint16_t in;
    uint8_t out;
    uint16_t bits;
    uint16_t at;
    bool selected;
    nh_time select_at, edge_at;
} mt6835;

static double seen(nh_part *p, const mt6835 *m) {
    double turns = magnet_seen(p, &m->magnet, LAG, LIMIT, SLOPE);
    double zero = (m->own[ZERO] << 4 | m->own[ZERO + 1] >> 4) / 4096.0;
    return (m->own[TURNING] & 8 ? -turns : turns) - zero;
}

static uint32_t measure(nh_part *p, mt6835 *m) {
    if (nh_now(p) < m->ready_at)
        return 0;
    unsigned status = (unsigned)(fabs(magnet_speed(p, &m->magnet)) > FASTEST) |
                      (unsigned)(nh_stimulus(p, STIM_FIELD) < WEAKEST) << 1 |
                      (unsigned)(nh_volts(p, PIN_VDD) < LEAST_VOLTS) << 2;
    return magnet_code(seen(p, m) + NOISE * magnet_noise(&m->magnet), 21) << 3 | status;
}

/* x^8 + x^2 + x + 1 over the 24 bits, the first bit first: 7.6.8. */
static uint8_t crc8(uint32_t data) {
    unsigned crc = 0;
    for (int i = 23; i >= 0; i--) {
        unsigned top = (crc >> 7 ^ data >> i) & 1;
        crc = (crc << 1 & 0xff) ^ (top ? 7 : 0);
    }
    return (uint8_t)crc;
}

/* ------------------------------------------------------------- lines that move */

static void show_abz(nh_part *p, mt6835 *m, double turns, double hertz) {
    static const uint8_t WIDTH[] = {1, 2, 4, 8, 16};
    static const double SLACK[] = {0.022, 0.044, 0.088, 0.176, 0, 0.003, 0.006, 0.011};
    int per_turn = 4 * ((m->own[ABZ] << 6 | m->own[ABZ + 1] >> 2) + 1), code = m->own[ZERO + 1] & 7;
    bool swap = m->own[ABZ + 1] & AB_SWAP, off = m->own[ABZ + 1] & ABZ_OFF;
    int width = code < 5 ? WIDTH[code] : per_turn * (code - 4) / 6;
    if (!m->pulses)
        m->abz.at = (long long)floor(turns * per_turn);
    steps_follow(p, &m->abz, turns, hertz, per_turn, SLACK[m->own[TURNING] & 7] / 360 * per_turn);
    if (off) {
        nh_drive(p, PIN_A, NH_Z);
        nh_drive(p, PIN_B, NH_Z);
        nh_drive(p, PIN_Z, NH_Z);
        return;
    }
    steps_show(p, &m->abz, swap ? PIN_A : PIN_B, swap ? PIN_B : PIN_A);
    nh_drive(p, PIN_Z, steps_within(&m->abz, per_turn) < width ? NH_HIGH : NH_LOW);
}

/* Figure 14, or the opposite of A, B and Z. */
static void show_uvw(nh_part *p, mt6835 *m, double turns, double hertz) {
    static const int LINE[] = {PIN_U, PIN_V, PIN_W}, LIKE[] = {PIN_A, PIN_B, PIN_Z};
    int per_turn = 6 * ((m->own[UVW] & 15) + 1);
    if (!m->pulses)
        m->uvw.at = (long long)floor(turns * per_turn);
    steps_follow(p, &m->uvw, turns, hertz, per_turn, 0);
    int sixth = (int)steps_within(&m->uvw, 6);
    bool level[] = {sixth < 3, sixth >= 2 && sixth < 5, sixth < 1 || sixth >= 4};
    for (int i = 0; i < 3; i++) {
        bool high = m->own[UVW] & UVW_MUX ? !nh_level(p, LIKE[i]) : level[i];
        nh_drive(p, LINE[i], m->own[UVW] & UVW_OFF ? NH_Z : high ? NH_HIGH : NH_LOW);
    }
}

static void go_on(nh_part *p, mt6835 *m) {
    nh_time now = nh_now(p);
    if (now < m->ready_at) {
        nh_wake_at(p, m->ready_at);
        return;
    }
    double turns = seen(p, m), hertz = (m->own[TURNING] & 8 ? -1 : 1) * magnet_speed(p, &m->magnet);
    m->pwm.clock = m->own[PWM] & PWM_SLOW ? 2 * PWM_CLOCK : PWM_CLOCK;
    if (pulse_turns(p, &m->pwm, 16 + magnet_code(turns, 12), PWM_CLOCKS))
        nh_drive(p, PIN_OUT, m->pwm.high != !!(m->own[PWM] & PWM_LOW) ? NH_HIGH : NH_LOW);
    nh_time next = earlier(m->pwm.next, m->pulses_at);
    if (now >= m->pulses_at) {
        show_abz(p, m, turns, hertz);
        show_uvw(p, m, turns, hertz);
        m->pulses = true;
        next = earlier(earlier(m->pwm.next, now + MAGNET_LOOK), earlier(m->abz.next, m->uvw.next));
    }
    nh_wake_at(p, next);
}

/* ------------------------------------------------------------------------ SPI */

/* The bits of 0x00c to 0x012 that belong to the user: chapter 10. */
static uint8_t users_bits(unsigned reg) {
    static const uint8_t MASK[] = {0x3f, 0x0f, 0xf0, 0, 0, 0x07, 0};
    return reg >= PWM && reg < TABLE ? MASK[reg - PWM] : 0xff;
}

static uint8_t read_register(nh_part *p, mt6835 *m, unsigned reg) {
    if (reg == ANGLE)
        m->held = m->caught;
    if (reg >= ANGLE && reg < CHECK)
        return (uint8_t)(m->held >> (8 * (CHECK - 1 - reg)));
    if (reg == CHECK)
        return crc8(m->held);
    if (reg > 0 && reg < REGISTERS)
        return m->own[reg];
    if (reg != CALIBRATION)
        nh_fault(p, "the program reads register 0x%03x, of which the datasheet tells nothing", reg);
    return 0;
}

static void write_register(nh_part *p, mt6835 *m, unsigned reg, uint8_t value) {
    if (reg == 0 || (reg >= 2 && reg < ABZ) || reg >= REGISTERS) {
        nh_fault(p, "register 0x%03x cannot be written", reg);
        return;
    }
    if ((value ^ m->own[reg]) & ~users_bits(reg))
        nh_fault(p,
                 "0x%02x in register 0x%03x changes bits of the maker, which may ruin the chip: write back what "
                 "was read there",
                 value, reg);
    m->own[reg] = value;
    if (reg == UVW && value >> 6)
        nh_fault(p, "this model leaves the pulse at Z in its first place, 0x%02x asks for another", value);
    if (reg == ZERO + 1 && value & 8)
        nh_fault(p, "this model lets Z rise at 0 degrees, 0x%02x asks it to fall there", value);
    if (reg == PWM && value & 7)
        nh_fault(p, "OUT tells the angle in this model, 0x%02x asks for something else", value);
    if (reg == PWM && value & NLC_EN)
        nh_fault(p, "the table that corrects the angle is not in this model");
    m->pulses = false;
    go_on(p, m);
}

static void select_chip(nh_part *p, mt6835 *m, bool high) {
    if (high && m->selected) {
        unsigned command = m->in >> 12;
        if (m->bits < 24 || (m->bits % 8 && command != STREAM))
            nh_fault(p, "an SPI frame of %u bits: they have 24", m->bits);
    }
    if (!high && !nh_level(p, PIN_SCK))
        nh_fault(p, "SCK is low when CSN falls: this chip wants SPI mode 3");
    m->selected = !high;
    m->bits = 0;
    m->edge_at = 0;
    m->select_at = nh_now(p);
    nh_drive(p, PIN_MISO, NH_Z);
    if (!high)
        m->caught = measure(p, m);
}

/* After four bits of command and twelve of address. */
static uint8_t answer(nh_part *p, mt6835 *m) {
    unsigned command = m->in >> 12, reg = m->in & 0xfff;
    m->at = (uint16_t)reg;
    if (command == READ || command == STREAM) {
        if (command == STREAM && reg != ANGLE)
            nh_fault(p, "reading on and on begins at register 0x003, not at 0x%03x", reg);
        return read_register(p, m, reg);
    }
    if (command == WRITE)
        return 0;
    if (command == SET_ZERO && !reg) {
        unsigned zero = m->own[ZERO] << 4 | m->own[ZERO + 1] >> 4;
        zero += magnet_code(seen(p, m), 12);
        m->own[ZERO] = (uint8_t)(zero >> 4);
        m->own[ZERO + 1] = (uint8_t)((m->own[ZERO + 1] & 15) | zero << 4);
        m->pulses = false;
        go_on(p, m);
        return 0x55;
    }
    if (command == BURN && !reg) {
        nh_fault(p, "burning is not in this model: after the next start the registers are as the maker left them");
        return 0x55;
    }
    nh_fault(p, "0x%04x is no command", m->in);
    return 0;
}

static void take(nh_part *p, mt6835 *m, bool bit) {
    if (m->bits < 16)
        m->in = (uint16_t)(m->in << 1 | bit);
    else
        m->out = (uint8_t)(m->out << 1 | (m->in >> 12 == WRITE && bit));
    m->bits++;
    if (m->bits == 24 && m->in >> 12 == WRITE)
        write_register(p, m, m->at, m->out);
}

static bool give(nh_part *p, mt6835 *m) {
    if (m->bits == 16)
        m->out = answer(p, m);
    if (m->bits > 16 && m->bits % 8 == 0) {
        m->out = 0;
        if (m->in >> 12 == STREAM) {
            m->at = m->at == CHECK ? ANGLE : (uint16_t)(m->at + 1);
            if (m->at == CHECK)
                m->caught = measure(p, m); /* the next four: figure 25 */
            m->out = read_register(p, m, m->at);
        }
    }
    return m->bits >= 16 && m->in >> 12 != WRITE && m->out & 0x80;
}

/* The first edge of the clock in a frame. */
static void begins(nh_part *p, const mt6835 *m, nh_time now) {
    if (!m->edge_at && now - m->select_at < SELECT_TIME)
        nh_fault(p, "SCK falls %.0f ns after CSN, at least 100 ns are needed", (double)(now - m->select_at) / NH_NS);
}

static void clock(nh_part *p, mt6835 *m, bool high) {
    nh_time now = nh_now(p);
    if (!m->selected)
        return;
    if (high) {
        take(p, m, nh_level(p, PIN_MOSI));
        return;
    }
    begins(p, m, now);
    if (m->edge_at && now - m->edge_at < CLOCK_PERIOD * 95 / 100)
        nh_fault(p, "SCK has a period of %.0f ns, at least 60 ns are needed", (double)(now - m->edge_at) / NH_NS);
    m->edge_at = now;
    bool bit = give(p, m);
    if (m->bits >= 16 && m->in >> 12 != WRITE)
        nh_drive(p, PIN_MISO, bit ? NH_HIGH : NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    mt6835 *m = state;
    if (!on)
        return;
    *m = (mt6835){.ready_at = nh_now(p) + START, .pulses_at = nh_now(p) + PULSES_START};
    magnet_start(p, &m->magnet);
    grounded(p, PIN_TEST, "TEST");
    grounded(p, PIN_TEST_EN, "TEST_EN");
    /* As the maker leaves them, but for the bits that he keeps to himself: they read 0 here. */
    m->own[TURNING] = 7;
    m->own[TURNING + 1] = 3 << 4;
    m->own[BANDWIDTH] = 5;
    nh_pull(p, PIN_CAL_EN, NH_LOW);
    nh_pull(p, PIN_TEST_EN, NH_LOW);
    static const int LINES[] = {PIN_A, PIN_B, PIN_Z, PIN_U, PIN_V, PIN_W, PIN_OUT};
    for (unsigned i = 0; i < sizeof LINES / sizeof *LINES; i++)
        nh_drive(p, LINES[i], NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPOL | NH_CPHA});
    nh_wake_at(p, m->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    mt6835 *m = state;
    if (pin == PIN_CSN)
        select_chip(p, m, high);
    if (pin == PIN_SCK)
        clock(p, m, high);
    if (pin == PIN_CAL_EN && high)
        nh_fault(p, "CAL_EN is high: the chip calibrates itself while it turns, which this model does not");
}

/* The bits of a transfer that comes as a message, one by one. As everywhere in the runtime the first edge of the
 * clock comes half a bit after the start. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    mt6835 *m = state;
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
    mt6835 *m = state;
    magnet_stimulus(p, &m->magnet, index, value);
    go_on(p, m);
}

const nh_model mt6835_model = {
    .name = "mt6835",
    .state_size = sizeof(mt6835),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
