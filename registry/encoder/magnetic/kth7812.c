/* Conntek KTH7812-X-N after its datasheet (29 pages, neither version nor date): the angle over SPI, as
 * pulses at A, B and Z, as U, V and W, and two lines that tell of a field too weak or too strong.
 *
 * Not in here, but reported to whoever asks for it: the correction for a magnet beside the chip, the
 * other shapes of the pulse at Z, a limit for the frequency at A and B. The filter of 0.51 ms does not
 * delay an angle that moves steadily, so it changes nothing here; the size of the hysteresis at A and B
 * is not published and is 0. */
#include "magnet.h"

#define START NH_MS /* table 7 */
#define LAG 1e-6
#define LIMIT 0.35 /* table 7 */
/* The datasheet allows 0.3 to 1 mm beside the axis and names no price for it: that of the MT6835. */
#define SLOPE (0.5 / 0.3)
#define NOISE (0.015 / 360)
#define WRITE_TIME (20 * NH_MS)
#define PAUSE (150 * NH_NS)
#define CLOCK_PERIOD (100 * NH_NS)
#define CLOCK_TO_SELECT (120 * NH_NS)

enum { ZERO, GAIN = 2, TRIM, PULSES_LOW, PULSES, FIELD, POLES, ABZ_LIMIT, TURNING, REGISTERS };
enum { ANY = 0, READ = 1, WRITE = 2, LOCK = 0xe802 };

typedef struct kth7812 {
    magnet magnet;
    steps abz, uvw;
    nh_time ready_at;
    bool pulses, weak, strong;

    uint8_t own[REGISTERS];
    bool delivered; /* the registers survive without a supply */
    bool locked;    /* until the next start */
    uint8_t writing, value;
    nh_time written_at;

    uint16_t in, out;
    uint8_t reply; /* 1 + the register that the next frame tells */
    uint16_t bits;
    bool selected;
    nh_time select_at, fall_at, rise_at;
} kth7812;

static bool clockwise(const kth7812 *m) {
    return m->own[TURNING] >> 7;
}

static double seen(nh_part *p, const kth7812 *m) {
    double turns = magnet_seen(p, &m->magnet, LAG, LIMIT, SLOPE);
    double zero = (m->own[ZERO + 1] << 8 | m->own[ZERO]) / 65536.0;
    return clockwise(m) ? zero - turns : turns - zero; /* 8.2 */
}

/* ------------------------------------------------------------- lines that move */

static void show_abz(nh_part *p, kth7812 *m, double turns, double hertz) {
    int per_turn = 4 * ((m->own[PULSES] << 2 | m->own[PULSES_LOW] >> 6) + 1);
    if (!m->pulses)
        m->abz.at = (long long)floor(turns * per_turn);
    steps_follow(p, &m->abz, turns, hertz, per_turn, 0);
    steps_show(p, &m->abz, PIN_A, PIN_B);
    nh_drive(p, PIN_Z, steps_within(&m->abz, per_turn) == 0 ? NH_HIGH : NH_LOW);
}

/* Figures 12 and 13. */
static void show_uvw(nh_part *p, kth7812 *m, double turns, double hertz) {
    int per_turn = 6 * ((m->own[POLES] >> 5) + 1);
    if (!m->pulses)
        m->uvw.at = (long long)floor(turns * per_turn);
    steps_follow(p, &m->uvw, turns, hertz, per_turn, 0);
    int sixth = (int)steps_within(&m->uvw, 6);
    nh_drive(p, PIN_U, sixth < 3 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_V, sixth >= 2 && sixth < 5 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_W, sixth < 1 || sixth >= 4 ? NH_HIGH : NH_LOW);
}

/* Table 13: where each line rises and where it falls again. */
static void show_field(nh_part *p, kth7812 *m) {
    static const uint8_t STRONG[8][2] = {{23, 16}, {34, 28}, {47, 40}, {58, 52},
                                         {70, 63}, {81, 75}, {92, 86}, {103, 97}};
    static const uint8_t WEAK[8][2] = {{18, 24}, {30, 36}, {42, 48}, {54, 60}, {65, 71}, {77, 83}, {88, 94}, {99, 105}};
    const uint8_t *high = STRONG[m->own[FIELD] >> 5], *low = WEAK[m->own[FIELD] >> 2 & 7];
    double field = nh_stimulus(p, STIM_FIELD);
    m->strong = field > high[m->strong ? 1 : 0];
    m->weak = field < low[m->weak ? 1 : 0];
    nh_drive(p, PIN_MGH, m->strong ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_MGL, m->weak ? NH_HIGH : NH_LOW);
}

static void go_on(nh_part *p, kth7812 *m) {
    if (nh_now(p) < m->ready_at) {
        nh_wake_at(p, m->ready_at);
        return;
    }
    if (nh_now(p) >= m->written_at) {
        m->own[m->writing] = m->value;
        m->written_at = NH_NEVER;
        m->pulses = false;
    }
    double turns = seen(p, m), hertz = (clockwise(m) ? -1 : 1) * magnet_speed(p, &m->magnet);
    show_field(p, m);
    show_abz(p, m, turns, hertz);
    show_uvw(p, m, turns, hertz);
    m->pulses = true;
    nh_time next = earlier(nh_now(p) + MAGNET_LOOK, m->written_at);
    nh_wake_at(p, earlier(next, earlier(m->abz.next, m->uvw.next)));
}

/* ------------------------------------------------------------------------ SPI */

static void write_register(nh_part *p, kth7812 *m, unsigned reg, uint8_t value) {
    /* The bits that mean something, and those of them that this model can follow. */
    static const uint8_t KNOWN[] = {0xff, 0xff, 0xff, 0x03, 0xfc, 0xff, 0xfc, 0xe0, 0x07, 0x80};
    static const uint8_t DONE[] = {0xff, 0xff, 0, 0, 0xc0, 0xff, 0xfc, 0xe0, 0, 0x80};
    if ((value ^ m->own[reg]) & KNOWN[reg] & ~DONE[reg])
        nh_fault(p, "0x%02x in register 0x%02x changes something that this model leaves out", value, reg);
    if (m->written_at != NH_NEVER) {
        nh_fault(p, "register 0x%02x is written while the one before still burns: that takes 20 ms", reg);
        return;
    }
    m->writing = (uint8_t)reg;
    m->value = value;
    m->written_at = nh_now(p) + WRITE_TIME;
    nh_wake_at(p, earlier(m->written_at, earlier(m->abz.next, m->uvw.next)));
}

/* Any other word than a command that is known asks for the angle. */
static void command(nh_part *p, kth7812 *m) {
    unsigned what = m->in >> 14, reg = m->in >> 8 & 63;
    if (m->in == LOCK) {
        m->locked = true;
        return;
    }
    if (what == 3 || (what == ANY && m->in >> 13)) {
        nh_fault(p, "0x%04x is no command", m->in);
        return;
    }
    if (what == ANY)
        return;
    if (m->locked) {
        nh_fault(p, "0x%04x asks for a register, but they are locked until the next start", m->in);
        return;
    }
    if (reg >= REGISTERS) {
        nh_fault(p, "there is no register 0x%02x", reg);
        return;
    }
    if (what == WRITE)
        write_register(p, m, reg, (uint8_t)m->in);
    m->reply = (uint8_t)(reg + 1);
}

static void select_chip(nh_part *p, kth7812 *m, bool high) {
    nh_time now = nh_now(p);
    if (high) {
        nh_drive(p, PIN_MISO, NH_Z);
        if (m->selected && m->bits && now - m->rise_at < CLOCK_TO_SELECT)
            nh_fault(p, "CS rises %.0f ns after SCLK, at least 120 ns are needed", (double)(now - m->rise_at) / NH_NS);
        /* An angle may be cut short, the leading bits come first: 5.4. */
        if (m->selected && m->bits && m->bits < 16 && m->in)
            nh_fault(p, "an SPI frame of %u bits: a command has 16", m->bits);
        m->selected = false;
        m->select_at = now;
        return;
    }
    if (nh_now(p) < m->ready_at)
        return;
    if (m->select_at && now - m->select_at < PAUSE)
        nh_fault(p, "CS was high for %.0f ns, at least 150 ns are needed", (double)(now - m->select_at) / NH_NS);
    if (!nh_level(p, PIN_SCLK))
        nh_fault(p, "SCLK is low when CS falls: this chip wants SPI mode 3");
    m->selected = true;
    m->bits = 0;
    m->in = 0;
    m->fall_at = 0;
    if (m->reply)
        m->out = (uint16_t)(m->own[m->reply - 1] << 8);
    else
        m->out = (uint16_t)magnet_code(seen(p, m) + NOISE * magnet_noise(&m->magnet), 16);
    m->reply = 0;
}

static void take(nh_part *p, kth7812 *m, bool bit) {
    if (m->bits < 16)
        m->in = (uint16_t)(m->in << 1 | bit);
    m->bits++;
    if (m->bits == 16)
        command(p, m);
}

/* The same word again and again, as long as the clock runs. */
static bool give(const kth7812 *m) {
    return m->out >> (15 - m->bits % 16) & 1;
}

static void clock(nh_part *p, kth7812 *m, bool high) {
    nh_time now = nh_now(p);
    if (!m->selected)
        return;
    if (high) {
        m->rise_at = now;
        take(p, m, nh_level(p, PIN_MOSI));
        return;
    }
    if (m->fall_at && now - m->fall_at < CLOCK_PERIOD * 95 / 100)
        nh_fault(p, "SCLK has a period of %.0f ns, at least 100 ns are needed", (double)(now - m->fall_at) / NH_NS);
    m->fall_at = now;
    nh_drive(p, PIN_MISO, give(m) ? NH_HIGH : NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    static const uint8_t MAKERS[REGISTERS] = {
        [GAIN] = 2, [TRIM] = 2, [PULSES_LOW] = 0xc0, [PULSES] = 0xff, [FIELD] = 7 << 5, [TURNING] = 0x80};
    kth7812 *m = state;
    if (!on)
        return;
    kth7812 fresh = {.ready_at = nh_now(p) + START, .written_at = NH_NEVER, .delivered = true};
    for (int i = 0; i < REGISTERS; i++)
        fresh.own[i] = m->delivered ? m->own[i] : MAKERS[i];
    *m = fresh;
    magnet_start(p, &m->magnet);
    grounded(p, PIN_TEST, "TEST");
    nh_pull(p, PIN_MOSI, NH_HIGH);
    nh_pull(p, PIN_CS, NH_HIGH);
    nh_pull(p, PIN_SCLK, NH_HIGH);
    /* Chapter 6: all three are high until it is awake. */
    nh_drive(p, PIN_A, NH_HIGH);
    nh_drive(p, PIN_B, NH_HIGH);
    nh_drive(p, PIN_Z, NH_HIGH);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPOL | NH_CPHA});
    nh_wake_at(p, m->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_CS)
        select_chip(p, state, high);
    if (pin == PIN_SCLK)
        clock(p, state, high);
}

/* The bits of a transfer that comes as a message, one by one. When the first one came nobody says then: how
 * long after the select line that was is not looked at. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    kth7812 *m = state;
    if (!m->selected)
        return 1;
    if (bits) {
        /* In mode 3 the last edge is in the middle of the bit. */
        nh_word w = nh_word_of(p, port);
        m->rise_at = w.until - w.bit_ps / 2;
        take(p, m, in);
    }
    return give(m);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    kth7812 *m = state;
    magnet_stimulus(p, &m->magnet, index, value);
    go_on(p, m);
}

const nh_model kth7812_model = {
    .name = "kth7812",
    .state_size = sizeof(kth7812),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
