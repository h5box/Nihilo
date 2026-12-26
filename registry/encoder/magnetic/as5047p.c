/* ams AS5047P after its datasheet v2-00 (21 July 2021). Numbers in brackets are its figures.
 *
 * Not in here: burning the OTP memory, which a device does once in its life (writes to it
 * hold until the supply goes, as in the chip); the temperature; the lag of the compensated
 * angle while the speed changes, at most 0.18 degree; noise of the lines A, B and I. */
#include "magnet.h"

#define START (10 * NH_MS)     /* [9] */
#define LAG 100e-6             /* [8] without compensation */
#define LAG_LEFT 1.7e-6        /* and with it */
#define LIMIT 0.8              /* [8] degrees, magnet in place */
#define SLOPE 0.8              /* 0.4 degree more at 0.5 mm */
#define NOISE (0.068 / 360)    /* [8] */
#define FASTEST (28000.0 / 60) /* [8] turns in a second */
#define WEAKEST 35.0           /* [7] mT */
#define STRONGEST 70.0
#define MAGNITUDE 4700.0 /* what the gain control keeps: not published, an estimate */
#define PWM_CLOCK 444e-9
#define DROPOUT 0.1
#define SELECT_TIME (350 * NH_NS) /* [12] */
#define PAUSE (350 * NH_NS)
#define CLOCK_PERIOD (100 * NH_NS)

enum {
    NOP = 0,
    ERRFL = 1,
    PROG = 3,
    ZPOSM = 0x16,
    ZPOSL,
    SETTINGS1,
    SETTINGS2,
    DIAAGC = 0x3ffc,
    MAG,
    ANGLEUNC,
    ANGLECOM
};
enum { PARERR = 4, INVCOMM = 2, FRERR = 1 };
enum { DIR = 1 << 2, UVW = 1 << 3, DAECDIS = 1 << 4, ABIBIN = 1 << 5, DATASELECT = 1 << 6, PWMON = 1 << 7 };
enum { NO_WRITE = 0xffff };

typedef struct as5047p {
    magnet magnet;
    steps abi;
    pulse pwm;
    nh_time ready_at;
    bool ready, frozen;

    uint16_t own[4]; /* from ZPOSM on */
    uint8_t errors;
    bool failed;     /* the last command had an error */
    uint16_t target; /* of the frame that comes next, or NO_WRITE */

    uint16_t in, out, word;
    uint8_t bits;
    bool selected;
    nh_time edge_at, select_at, release_at;
} as5047p;

static uint16_t setting(const as5047p *a, int reg) {
    return a->own[reg - ZPOSM];
}

/* Up to 4095 of the 14 bits are counted clockwise unless DIR says otherwise. */
static double seen(nh_part *p, as5047p *a, bool compensated) {
    double turns = magnet_seen(p, &a->magnet, compensated ? LAG_LEFT : LAG, LIMIT, SLOPE);
    double zero = (setting(a, ZPOSM) << 6 | (setting(a, ZPOSL) & 0x3f)) / 16384.0;
    return (setting(a, SETTINGS1) & DIR ? turns : -turns) - zero;
}

static uint16_t angle(nh_part *p, as5047p *a, bool compensated) {
    if (!a->ready)
        return 0;
    return (uint16_t)magnet_code(seen(p, a, compensated) + NOISE * magnet_noise(&a->magnet), 14);
}

static bool too_weak(nh_part *p) {
    return nh_stimulus(p, STIM_FIELD) < WEAKEST;
}
static bool too_strong(nh_part *p) {
    return nh_stimulus(p, STIM_FIELD) > STRONGEST;
}

static uint16_t gain(nh_part *p, const as5047p *a) {
    double field = nh_stimulus(p, STIM_FIELD);
    double share = (STRONGEST - field) / (STRONGEST - WEAKEST);
    unsigned agc = (unsigned)(share <= 0 ? 0 : share >= 1 ? 255 : 255 * share);
    return (uint16_t)(too_weak(p) << 11 | too_strong(p) << 10 | a->ready << 8 | agc);
}

static bool known(unsigned reg) {
    return reg == NOP || reg == ERRFL || reg == PROG || (reg >= ZPOSM && reg <= SETTINGS2) || reg >= DIAAGC;
}

static uint16_t read_register(nh_part *p, as5047p *a, unsigned reg) {
    double field = nh_stimulus(p, STIM_FIELD);
    uint16_t errors = a->errors;
    if (reg >= ZPOSM && reg <= SETTINGS2)
        return a->own[reg - ZPOSM];
    switch (reg) {
    case ERRFL:
        a->errors = 0;
        return errors;
    case DIAAGC:
        return gain(p, a);
    case MAG:
        return (uint16_t)(MAGNITUDE * (field < WEAKEST ? field / WEAKEST : 1));
    case ANGLEUNC:
        return angle(p, a, false);
    case ANGLECOM:
        return angle(p, a, !(setting(a, SETTINGS1) & (DAECDIS | DATASELECT)));
    default:
        return 0;
    }
}

/* ------------------------------------------------------------- lines that move */

static int steps_per_turn(const as5047p *a) {
    static const int DECIMAL[] = {4000, 2000, 1600, 1200, 800, 400, 200, 100};
    int code = setting(a, SETTINGS2) >> 5 & 7;
    return setting(a, SETTINGS1) & ABIBIN ? 4096 >> (code & 3) : DECIMAL[code];
}

static void show_pulses(nh_part *p, as5047p *a, double turns, double hertz) {
    int per_turn = steps_per_turn(a);
    double hysteresis = 3 - (setting(a, SETTINGS2) >> 3 & 3);
    steps_follow(p, &a->abi, turns, hertz, per_turn, hysteresis);
    steps_show(p, &a->abi, PIN_A, PIN_B);
    nh_drive(p, PIN_I, steps_within(&a->abi, per_turn) == 0 ? NH_HIGH : NH_LOW);
}

static void show_halls(nh_part *p, as5047p *a, double turns, double hertz) {
    int code = setting(a, SETTINGS2) & 7, pairs = code == 7 ? 7 : code + 1;
    steps_follow(p, &a->abi, turns, hertz, 6 * pairs, 6 * pairs / 16384.0);
    int sixth = (int)steps_within(&a->abi, 6);
    nh_drive(p, PIN_U, sixth < 3 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_V, sixth >= 2 && sixth < 5 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_W_PWM, sixth < 1 || sixth >= 4 ? NH_HIGH : NH_LOW);
}

/* The state in which nobody takes them for an angle. */
static void freeze(nh_part *p) {
    nh_drive(p, PIN_A, NH_HIGH);
    nh_drive(p, PIN_B, NH_HIGH);
    nh_drive(p, PIN_I, NH_HIGH);
    nh_drive(p, PIN_U, NH_LOW);
    nh_drive(p, PIN_V, NH_LOW);
    nh_drive(p, PIN_W_PWM, NH_LOW);
}

static bool refuses(nh_part *p, const as5047p *a) {
    return (too_strong(p) && setting(a, ZPOSL) & 1 << 6) || (too_weak(p) && setting(a, ZPOSL) & 1 << 7);
}

static void go_on(nh_part *p, as5047p *a) {
    nh_time next = NH_NEVER;
    if (!a->ready && nh_now(p) >= a->ready_at) {
        a->ready = true;
        a->frozen = true;
        if (nh_volts(p, PIN_VDD) < 4.5 && nh_volts(p, PIN_VDD) - nh_volts(p, PIN_VDD3V3) > DROPOUT)
            nh_fault(p,
                     "%.1f V at VDD are too little for the regulator inside: tie VDD3V3 to VDD at 3.3 V, or give 5 V",
                     nh_volts(p, PIN_VDD));
    }
    if (!a->ready) {
        nh_wake_at(p, a->ready_at);
        return;
    }
    bool halls = setting(a, SETTINGS1) & UVW, refused = refuses(p, a);
    double sign = setting(a, SETTINGS1) & DIR ? 1 : -1;
    if (refused) {
        freeze(p);
    } else {
        double turns = seen(p, a, true), hertz = sign * magnet_speed(p, &a->magnet);
        if (a->frozen) { /* they begin at where the shaft is */
            int code = setting(a, SETTINGS2) & 7;
            double per_turn = halls ? 6 * (code == 7 ? 7 : code + 1) : steps_per_turn(a);
            a->abi.at = (long long)floor(turns * per_turn);
        }
        if (halls)
            show_halls(p, a, turns, hertz);
        else
            show_pulses(p, a, turns, hertz);
        next = earlier(a->abi.next, nh_now(p) + MAGNET_LOOK);
    }
    a->frozen = refused;
    if (setting(a, SETTINGS1) & PWMON) {
        unsigned code = magnet_code(seen(p, a, false), 12);
        if (pulse_turns(p, &a->pwm, refused ? 12 : 16 + code, PWM_CLOCKS))
            nh_drive(p, halls ? PIN_I : PIN_W_PWM, a->pwm.high ? NH_HIGH : NH_LOW);
        next = earlier(next, a->pwm.next);
    }
    nh_wake_at(p, next);
}

/* ------------------------------------------------------------------------ SPI */

static void write_register(nh_part *p, as5047p *a, unsigned reg, uint16_t value) {
    if (reg == PROG) {
        if (value & 1 << 3)
            nh_fault(p, "the program burns the OTP memory: this model does not, and a chip does it only once");
        return;
    }
    a->own[reg - ZPOSM] = reg == SETTINGS1 ? (value & 0xfc) | 1 : value & 0xff;
    for (int pin = PIN_B; pin <= PIN_U; pin++) /* those that are not in use rest */
        nh_drive(p, pin, NH_LOW);
    nh_drive(p, PIN_I, NH_LOW);
    a->frozen = true;
    a->pwm = (pulse){nh_now(p), PWM_CLOCK, 0, false};
    go_on(p, a);
}

static bool odd(uint16_t word) {
    word ^= word >> 8;
    word ^= word >> 4;
    word ^= word >> 2;
    return (word ^ word >> 1) & 1;
}

/* One frame has come, `out` is what goes out during the next one. */
static uint16_t frame(nh_part *p, as5047p *a, uint16_t word) {
    unsigned reg = word & 0x3fff;
    uint16_t data = 0;
    a->failed = odd(word);
    if (a->failed) {
        a->errors |= PARERR;
        a->target = NO_WRITE;
    } else if (a->target != NO_WRITE) {
        reg = a->target;
        a->target = NO_WRITE;
        write_register(p, a, reg, word & 0x3fff);
        data = read_register(p, a, reg);
    } else if (!known(reg)) {
        a->errors |= INVCOMM;
        a->failed = true;
    } else {
        bool read = word & 1 << 14;
        if (!read && ((reg >= ZPOSM && reg <= SETTINGS2) || reg == PROG))
            a->target = (uint16_t)reg;
        data = read_register(p, a, reg);
    }
    data |= (uint16_t)(a->failed << 14);
    return (uint16_t)(data | odd(data) << 15);
}

static void select_chip(nh_part *p, as5047p *a, bool high) {
    nh_time now = nh_now(p);
    if (high) {
        if (a->selected && a->bits == 16) {
            a->out = frame(p, a, a->in);
        } else if (a->selected && a->bits) {
            a->errors |= FRERR;
            nh_fault(p, "an SPI frame of %u bits: they have 16", a->bits);
        }
        a->selected = false;
        a->release_at = now;
        nh_drive(p, PIN_MISO, NH_Z);
        return;
    }
    if (a->release_at && now - a->release_at < PAUSE)
        nh_fault(p, "CSn was high for %.0f ns between two frames, at least 350 ns are needed",
                 (double)(now - a->release_at) / NH_NS);
    if (nh_level(p, PIN_CLK))
        nh_fault(p, "CLK is high when CSn falls: this chip wants SPI mode 1");
    a->selected = true;
    a->select_at = now;
    a->edge_at = 0;
    a->bits = 0;
    a->in = 0;
    a->word = a->out;
    nh_drive(p, PIN_MISO, NH_LOW);
}

static void take(nh_part *p, as5047p *a, bool bit) {
    (void)p;
    a->in = (uint16_t)(a->in << 1 | bit);
    a->bits = a->bits < 255 ? a->bits + 1 : 255;
}

static bool give(nh_part *p, as5047p *a) {
    (void)p;
    return a->bits < 16 && a->word >> (15 - a->bits) & 1;
}

/* The first edge of the clock in a frame. */
static void begins(nh_part *p, const as5047p *a, nh_time now) {
    if (!a->edge_at && now - a->select_at < SELECT_TIME)
        nh_fault(p, "CLK rises %.0f ns after CSn has fallen, at least 350 ns are needed",
                 (double)(now - a->select_at) / NH_NS);
}

static void clock(nh_part *p, as5047p *a, bool high) {
    nh_time now = nh_now(p);
    if (!a->selected)
        return;
    if (!high) {
        take(p, a, nh_level(p, PIN_MOSI));
        return;
    }
    begins(p, a, now);
    if (a->edge_at && now - a->edge_at < CLOCK_PERIOD * 95 / 100)
        nh_fault(p, "CLK has a period of %.0f ns, at least 100 ns are needed", (double)(now - a->edge_at) / NH_NS);
    a->edge_at = now;
    nh_drive(p, PIN_MISO, give(p, a) ? NH_HIGH : NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    as5047p *a = state;
    if (!on)
        return;
    magnet_start(p, &a->magnet);
    grounded(p, PIN_TEST, "Test");
    a->own[SETTINGS1 - ZPOSM] = 1;
    a->target = NO_WRITE;
    a->ready_at = nh_now(p) + START;
    a->pwm.clock = PWM_CLOCK;
    freeze(p);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA});
    nh_wake_at(p, a->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    as5047p *a = state;
    if (pin == PIN_CSN)
        select_chip(p, a, high);
    if (pin == PIN_CLK)
        clock(p, a, high);
}

/* The bits of a transfer that comes as a message, one by one. As everywhere in the runtime the first edge of the
 * clock comes half a bit after the start. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    as5047p *a = state;
    if (bits) {
        nh_when w = nh_when_of(p, port);
        nh_time first = w.from + w.bit_ps / 2;
        begins(p, a, first);
        a->edge_at = first;
        take(p, a, in);
    }
    return give(p, a);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    as5047p *a = state;
    magnet_stimulus(p, &a->magnet, index, value);
    if (fabs(a->magnet.hertz) > FASTEST)
        nh_fault(p, "the shaft turns with %.0f rpm, this chip follows up to 28000", 60 * fabs(a->magnet.hertz));
    go_on(p, a);
}

const nh_model as5047p_model = {
    .name = "as5047p",
    .state_size = sizeof(as5047p),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
