/* ams-OSRAM AS5048A after datasheet [v1-11] (2018-Jan-29).
 *
 * Models pipelined 16-bit SPI Mode 1 with even parity (NOP, Clear Error Flag, OTP Zero Position
 * Hi/Lo, Programming Control, Diagnostics+AGC, Magnitude, 14-bit Angle), 1 kHz 4119-clock PWM
 * output with error signaling, and 3.3 V / 5 V LDO wiring verification.
 *
 * Not modelled: permanent OTP burning (writes to ZPOSM/ZPOSL hold until power-off), daisy-chain
 * multi-chip shift-through timing, and temperature drift of INL. */
#include "encoder/magnetic/magnet.h"

#define START (10 * NH_MS)        /* p. 8: tstartup = 10 ms max */
#define LAG 100e-6                /* p. 8: propagation delay 100 us typ */
#define LIMIT 0.8                 /* p. 8: INL +/-0.8 deg max optimal at 25 C */
#define SLOPE 0.8                 /* p. 8: +0.4 deg at 0.5 mm displacement */
#define NOISE (0.06 / 360.0)      /* p. 8: 0.06 deg RMS typ */
#define WEAKEST 30.0              /* p. 8: Bz min 30 mT */
#define STRONGEST 70.0            /* p. 8: Bz max 70 mT */
#define MAGNITUDE 4700.0          /* CORDIC magnitude at nominal AGC (not published, estimate) */
#define PWM_TOTAL 4119u           /* p. 27: 12 init + 4 error + 4095 data + 8 exit */
#define PWM_CLOCK (1.0 / 4.119e6) /* 1.0 kHz typ PWM period = 4119 clocks */
#define DROPOUT 0.1
#define SELECT_TIME (350 * NH_NS)  /* p. 12: tL >= 350 ns */
#define PAUSE (350 * NH_NS)        /* p. 12: TCSnH >= 350 ns */
#define CLOCK_PERIOD (100 * NH_NS) /* p. 12: TCLK >= 100 ns (10 MHz) */

enum {
    REG_NOP = 0x0000,
    REG_ERRFL = 0x0001,
    REG_PROG = 0x0003,
    REG_ZPOSM = 0x0016,
    REG_ZPOSL = 0x0017,
    REG_DIAAGC = 0x3ffd,
    REG_MAG = 0x3ffe,
    REG_ANGLE = 0x3fff,
};

enum { ERR_FRAME = 1 << 0, ERR_CMD = 1 << 1, ERR_PARITY = 1 << 2 };
enum { NO_WRITE = 0xffff };

typedef struct as5048a {
    magnet magnet;
    pulse pwm;
    nh_time ready_at;
    bool ready;

    uint8_t zposm, zposl;
    uint8_t errors;
    bool failed;
    uint16_t target;

    uint16_t in, out, word;
    uint8_t bits;
    bool selected;
    nh_time edge_at, select_at, release_at;
} as5048a;

/* magnet.h counts CCW positive. AS5048A counts CW positive minus OTP zero position (pp. 17, 25). */
static double seen(nh_part *p, const as5048a *a) {
    double turns = magnet_seen(p, &a->magnet, LAG, LIMIT, SLOPE);
    double zero = (double)(((unsigned)a->zposm << 6) | (a->zposl & 0x3fu)) / 16384.0;
    return -turns - zero;
}

static uint16_t angle14(nh_part *p, as5048a *a) {
    if (!a->ready)
        return 0;
    return (uint16_t)magnet_code(seen(p, a) + NOISE * magnet_noise(&a->magnet), 14);
}

static bool too_weak(nh_part *p) {
    return nh_stimulus(p, STIM_FIELD) < WEAKEST;
}

static bool too_strong(nh_part *p) {
    return nh_stimulus(p, STIM_FIELD) > STRONGEST;
}

/* Page 17 Fig. 22: [11]=Comp High (weak), [10]=Comp Low (strong), [9]=COF, [8]=OCF, [7:0]=AGC. */
static uint16_t diag_agc(nh_part *p, const as5048a *a) {
    double field = nh_stimulus(p, STIM_FIELD);
    double share = (STRONGEST - field) / (STRONGEST - WEAKEST);
    unsigned agc = (unsigned)(share <= 0.0 ? 0.0 : share >= 1.0 ? 255.0 : 255.0 * share);
    return (uint16_t)((too_weak(p) ? 1u << 11 : 0u) | (too_strong(p) ? 1u << 10 : 0u) | (a->ready ? 1u << 8 : 0u) |
                      agc);
}

static bool known_reg(unsigned reg) {
    return reg == REG_NOP || reg == REG_ERRFL || reg == REG_PROG || reg == REG_ZPOSM || reg == REG_ZPOSL ||
           reg == REG_DIAAGC || reg == REG_MAG || reg == REG_ANGLE;
}

static uint16_t read_register(nh_part *p, as5048a *a, unsigned reg) {
    double field = nh_stimulus(p, STIM_FIELD);
    uint16_t errs = a->errors;
    switch (reg) {
    case REG_NOP:
        return 0;
    case REG_ERRFL:
        a->errors = 0;
        return errs;
    case REG_ZPOSM:
        return a->zposm;
    case REG_ZPOSL:
        return a->zposl;
    case REG_DIAAGC:
        return diag_agc(p, a);
    case REG_MAG:
        return (uint16_t)(MAGNITUDE * (field < WEAKEST ? field / WEAKEST : 1.0));
    case REG_ANGLE:
        return angle14(p, a);
    default:
        return 0;
    }
}

static void write_register(nh_part *p, as5048a *a, unsigned reg, uint16_t value) {
    if (reg == REG_PROG) {
        if (value & (1u << 3))
            nh_fault(p, "AS5048A OTP burn requested: this model does not burn one-time memory");
        return;
    }
    if (reg == REG_ZPOSM)
        a->zposm = (uint8_t)(value & 0xffu);
    else if (reg == REG_ZPOSL)
        a->zposl = (uint8_t)(value & 0x3fu);
}

static void go_on(nh_part *p, as5048a *a) {
    nh_time now = nh_now(p);
    if (!a->ready && now >= a->ready_at) {
        a->ready = true;
        double v5 = nh_volts(p, PIN_VDD5V);
        double v3 = nh_volts(p, PIN_VDD3V);
        if (v5 < 4.5 && v5 - v3 > DROPOUT)
            nh_fault(
                p, "%.2f V at VDD5V is too low for the internal LDO: tie VDD3V to VDD5V for 3.3 V mode, or supply 5 V",
                v5);
        if (v5 < 4.5 && nh_ambient(p) > 125.0)
            nh_fault(p, "ambient %.1f C exceeds AS5048A 125 C maximum in 3.3 V mode (p. 7)", nh_ambient(p));
    }
    if (!a->ready) {
        nh_wake_at(p, a->ready_at);
        return;
    }
    /* Page 27: 12 init + 4 error_n (HIGH if OK, LOW if error) + 0..4095 data + 8 exit = 4119 clocks. */
    bool bad = too_weak(p) || too_strong(p);
    unsigned code12 = magnet_code(seen(p, a), 12);
    unsigned high_ticks = bad ? 12u : 16u + (code12 > 4095u ? 4095u : code12);
    if (pulse_turns(p, &a->pwm, high_ticks, PWM_TOTAL))
        nh_drive(p, PIN_PWM, a->pwm.high ? NH_HIGH : NH_LOW);
    nh_wake_at(p, earlier(now + MAGNET_LOOK, a->pwm.next));
}

/* ------------------------------------------------------------------------ SPI */

static bool odd_parity(uint16_t word) {
    word ^= word >> 8;
    word ^= word >> 4;
    word ^= word >> 2;
    return ((word ^ (word >> 1)) & 1u) != 0;
}

static uint16_t finish_frame(nh_part *p, as5048a *a, uint16_t word) {
    unsigned reg = word & 0x3fffu;
    uint16_t data = 0;
    a->failed = odd_parity(word);
    if (a->failed) {
        a->errors |= ERR_PARITY;
        a->target = NO_WRITE;
    } else if (a->target != NO_WRITE) {
        reg = a->target;
        a->target = NO_WRITE;
        write_register(p, a, reg, word & 0x3fffu);
        data = read_register(p, a, reg);
    } else if (!known_reg(reg)) {
        a->errors |= ERR_CMD;
        a->failed = true;
    } else {
        bool is_read = (word & (1u << 14)) != 0;
        if (!is_read && (reg == REG_ZPOSM || reg == REG_ZPOSL || reg == REG_PROG))
            a->target = (uint16_t)reg;
        data = read_register(p, a, reg);
    }
    data |= (uint16_t)(a->failed ? (1u << 14) : 0u);
    return (uint16_t)(data | (odd_parity(data) ? (1u << 15) : 0u));
}

static void select_chip(nh_part *p, as5048a *a, bool high) {
    nh_time now = nh_now(p);
    if (high) {
        if (a->selected && a->bits == 16) {
            a->out = finish_frame(p, a, a->in);
        } else if (a->selected && a->bits) {
            a->errors |= ERR_FRAME;
            nh_fault(p, "AS5048A SPI frame had %u bits: frames require 16 bits", a->bits);
        }
        a->selected = false;
        a->release_at = now;
        nh_drive(p, PIN_MISO, NH_Z);
        return;
    }
    if (a->release_at && now - a->release_at < PAUSE)
        nh_fault(p, "CSn was high for %.0f ns between frames, AS5048A needs at least 350 ns",
                 (double)(now - a->release_at) / NH_NS);
    if (nh_level(p, PIN_CLK))
        nh_fault(p, "CLK is high when CSn falls: AS5048A requires SPI mode 1 (CPOL=0, CPHA=1)");
    a->selected = true;
    a->select_at = now;
    a->edge_at = 0;
    a->bits = 0;
    a->in = 0;
    a->word = a->out;
    nh_drive(p, PIN_MISO, NH_LOW);
}

static void take(as5048a *a, bool bit) {
    a->in = (uint16_t)((a->in << 1) | (bit ? 1u : 0u));
    if (a->bits < 255)
        a->bits++;
}

static bool give(const as5048a *a) {
    return a->bits < 16 && ((a->word >> (15 - a->bits)) & 1u) != 0;
}

static void clock(nh_part *p, as5048a *a, bool high) {
    nh_time now = nh_now(p);
    if (!a->selected)
        return;
    if (!high) {
        take(a, nh_level(p, PIN_MOSI));
        return;
    }
    if (!a->edge_at && now - a->select_at < SELECT_TIME)
        nh_fault(p, "CLK rises %.0f ns after CSn falls, AS5048A needs at least 350 ns",
                 (double)(now - a->select_at) / NH_NS);
    if (a->edge_at && now - a->edge_at < CLOCK_PERIOD * 95 / 100)
        nh_fault(p, "CLK period is %.0f ns, AS5048A needs at least 100 ns (10 MHz max)",
                 (double)(now - a->edge_at) / NH_NS);
    a->edge_at = now;
    nh_drive(p, PIN_MISO, give(a) ? NH_HIGH : NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    as5048a *a = state;
    if (!on)
        return;
    *a = (as5048a){
        .ready_at = nh_now(p) + START,
        .target = NO_WRITE,
        .pwm = {nh_now(p) + START, PWM_CLOCK, 0, false},
    };
    magnet_start(p, &a->magnet);
    grounded(p, PIN_TEST, "TEST");
    nh_drive(p, PIN_MISO, NH_Z);
    nh_drive(p, PIN_PWM, NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA});
    nh_wake_at(p, a->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_CSN)
        select_chip(p, state, high);
    else if (pin == PIN_CLK)
        clock(p, state, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    as5048a *a = state;
    (void)p;
    (void)port;
    if (bits)
        take(a, in != 0);
    return give(a);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    as5048a *a = state;
    magnet_stimulus(p, &a->magnet, index, value);
    go_on(p, a);
}

const nh_model as5048a_model = {
    .name = "as5048a",
    .state_size = sizeof(as5048a),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
