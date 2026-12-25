/* Monolithic Power Systems MA702, after datasheet Rev. 1.2 (8/8/2022).
 *
 * Models SPI Mode 0 and Mode 3 (angle read, register read, NVM register write with 20 ms burn time),
 * incremental ABZ quadrature output, 240 Hz 12-bit PWM output, and programmable MGL/MGH field
 * strength flags (both pins and register 27).
 *
 * Not modelled: the 2-wire SSI interface (SSCK/SSD), side-shaft BCT/ETX/ETY elliptical compensation
 * (the registers store values), custom ILIP index pulse shapes beyond ILIP=0, and the 1.3 us MGL
 * errata glitches described on page 22. */
#include "encoder/magnetic/magnet.h"

#define START (12 * NH_MS)       /* p. 5: power-up time 12 ms max */
#define LAG 8e-6                 /* p. 5: constant speed propagation delay 8 us typ */
#define LIMIT 0.7                /* p. 5: INL 0.7 deg typ at 25 C */
#define SLOPE 0.8                /* estimate from p. 10 positioning tolerance (0.5 mm) */
#define NOISE (0.02 / 360.0)     /* p. 5: 0.02 deg RMS typ */
#define WRITE_TIME (20 * NH_MS)  /* p. 12: tnvm = 20 ms min */
#define IDLE_ANGLE (150 * NH_NS) /* p. 12: tidleAngle = 150 ns min */
#define IDLE_REG (750 * NH_NS)   /* p. 12: tidleReg = 750 ns min */
#define CLOCK_MIN (40 * NH_NS)   /* p. 12: tsclk = 40 ns min (25 MHz) */
#define CS_HOLD (25 * NH_NS)     /* p. 12: tcsH = 25 ns min */
#define PWM_FREQ 240.0           /* p. 5: 240 Hz typ */
#define PWM_TOTAL 4160u          /* 130 * 32 ticks: duty 1/130 at 0 deg to ~129/130 at full scale */

enum {
    REG_Z_LOW = 0,
    REG_Z_HIGH = 1,
    REG_BCT = 2,
    REG_ET = 3,
    REG_PPT_ILIP = 4,
    REG_PPT_HIGH = 5,
    REG_MAG_TH = 6,
    REG_RD = 9,
    REG_STATUS = 27,
    REG_SLOTS = 28,
};

enum { CMD_ANGLE = 0, CMD_READ = 2, CMD_WRITE = 4 };

typedef struct ma702 {
    magnet magnet;
    steps abz;
    pulse pwm;
    nh_time ready_at;
    bool ready, pulses, weak, strong;

    uint8_t own[REG_SLOTS];
    bool delivered; /* NVM registers survive power cycles */
    uint8_t writing, value;
    nh_time written_at;

    uint16_t in, out;
    uint8_t reply;     /* 0: angle, else 1 + register address to return on next frame */
    bool need_reg_gap; /* last or next frame is a register transfer (750 ns idle) */
    uint16_t bits;
    bool selected, mode3;
    nh_time release_at, fall_at, rise_at;
} ma702;

static bool valid_writable(unsigned reg) {
    return reg <= REG_MAG_TH || reg == REG_RD;
}

static bool valid_readable(unsigned reg) {
    return valid_writable(reg) || reg == REG_STATUS;
}

static uint8_t reg_mask(unsigned reg) {
    switch (reg) {
    case REG_Z_LOW:
    case REG_Z_HIGH:
    case REG_BCT:
        return 0xff;
    case REG_ET:
        return 0x03;
    case REG_PPT_ILIP:
    case REG_MAG_TH:
        return 0xfc;
    case REG_PPT_HIGH:
        return 0x3f;
    case REG_RD:
        return 0x80;
    default:
        return 0;
    }
}

static bool ccw_positive(const ma702 *m) {
    return (m->own[REG_RD] >> 7) != 0;
}

/* magnet.h counts CCW positive. By default (RD=0), MA702 increases CW (p. 19 Table 12).
 * Equation 2-3 (p. 19): aOUT = aRAW - (65536 - Z) = aRAW + Z (mod 65536). */
static double seen(nh_part *p, const ma702 *m) {
    double turns = magnet_seen(p, &m->magnet, LAG, LIMIT, SLOPE);
    double raw = ccw_positive(m) ? turns : -turns;
    double z = (double)((unsigned)m->own[REG_Z_HIGH] << 8 | m->own[REG_Z_LOW]) / 65536.0;
    return raw + z;
}

/* Table 16 (p. 21): thresholds at VDD = 3.3 V, scaled by VDD / 3.3 V (note 7). */
static void show_field(nh_part *p, ma702 *m) {
    static const uint8_t RISE[8] = {26, 41, 56, 70, 84, 98, 112, 126};
    static const uint8_t FALL[8] = {20, 35, 50, 64, 78, 92, 106, 120};
    double scale = nh_volts(p, PIN_VDD) / 3.3;
    double field = nh_stimulus(p, STIM_FIELD);
    unsigned mglt = (m->own[REG_MAG_TH] >> 5) & 7u;
    unsigned mght = (m->own[REG_MAG_TH] >> 2) & 7u;
    m->weak = field < (m->weak ? RISE[mglt] : FALL[mglt]) * scale;
    m->strong = field > (m->strong ? FALL[mght] : RISE[mght]) * scale;
    nh_drive(p, PIN_MGL, m->weak ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_MGH, m->strong ? NH_HIGH : NH_LOW);
}

static uint8_t read_reg_value(nh_part *p, ma702 *m, unsigned reg) {
    if (reg == REG_STATUS) {
        show_field(p, m);
        uint8_t low_ok = m->weak ? 0u : 1u;
        return (uint8_t)((m->strong ? 0x80u : 0u) | (m->weak ? 0x40u : 0u) | (low_ok << 3) | (low_ok << 2));
    }
    return m->own[reg];
}

static void show_abz(nh_part *p, ma702 *m, double turns, double hertz) {
    unsigned ppt = ((unsigned)(m->own[REG_PPT_HIGH] & 0x3fu) << 2) | (unsigned)(m->own[REG_PPT_ILIP] >> 6);
    int per_turn = (int)(4u * (ppt + 1u));
    if (!m->pulses)
        m->abz.at = (long long)floor(turns * per_turn);
    /* Page 5: ABZ hysteresis up to 0.7 deg; modelled as 0.15 steps at full resolution. */
    steps_follow(p, &m->abz, turns, hertz, per_turn, 0.15);
    steps_show(p, &m->abz, PIN_A, PIN_B);
    nh_drive(p, PIN_Z, steps_within(&m->abz, per_turn) == 0 ? NH_HIGH : NH_LOW);
}

static void go_on(nh_part *p, ma702 *m) {
    nh_time now = nh_now(p);
    if (now < m->ready_at) {
        nh_wake_at(p, m->ready_at);
        return;
    }
    m->ready = true;
    if (now >= m->written_at) {
        m->own[m->writing] = m->value;
        m->written_at = NH_NEVER;
        m->pulses = false;
    }
    double turns = seen(p, m);
    double hertz = (ccw_positive(m) ? 1.0 : -1.0) * magnet_speed(p, &m->magnet);
    show_field(p, m);
    show_abz(p, m, turns, hertz);
    m->pulses = true;
    unsigned code12 = magnet_code(turns, 12);
    if (pulse_turns(p, &m->pwm, 32u + code12, PWM_TOTAL))
        nh_drive(p, PIN_PWM, m->pwm.high ? NH_HIGH : NH_LOW);
    nh_time next = earlier(now + MAGNET_LOOK, m->written_at);
    next = earlier(next, earlier(m->abz.next, m->pwm.next));
    nh_wake_at(p, next);
}

/* ------------------------------------------------------------------------ SPI */

static void command(nh_part *p, ma702 *m) {
    unsigned cmd = m->in >> 13;
    unsigned reg = (m->in >> 8) & 0x1fu;
    if (cmd == CMD_ANGLE)
        return;
    if (cmd == CMD_READ) {
        if (!valid_readable(reg)) {
            nh_fault(p, "SPI read of unknown MA702 register %u (0x%02x)", reg, reg);
            return;
        }
        m->reply = (uint8_t)(reg + 1u);
        m->need_reg_gap = true;
        return;
    }
    if (cmd == CMD_WRITE) {
        if (!valid_writable(reg)) {
            nh_fault(p, "SPI write to read-only or unknown MA702 register %u (0x%02x)", reg, reg);
            return;
        }
        if (m->written_at != NH_NEVER) {
            nh_fault(p, "register 0x%02x written while previous NVM write is still burning (needs 20 ms)", reg);
            return;
        }
        m->writing = (uint8_t)reg;
        m->value = (uint8_t)(m->in & reg_mask(reg));
        m->written_at = nh_now(p) + WRITE_TIME;
        m->reply = (uint8_t)(reg + 1u);
        m->need_reg_gap = true;
        nh_wake_at(p, m->written_at);
        return;
    }
    nh_fault(p, "unknown MA702 SPI command 0x%04x", m->in);
}

static bool give(const ma702 *m) {
    return (m->out >> (15 - (m->bits & 15))) & 1u;
}

static void select_chip(nh_part *p, ma702 *m, bool high) {
    nh_time now = nh_now(p);
    if (high) {
        nh_drive(p, PIN_MISO, NH_Z);
        if (m->selected && m->bits && m->rise_at && now - m->rise_at < CS_HOLD)
            nh_fault(p, "CS rises %.0f ns after SCLK, MA702 needs at least 25 ns", (double)(now - m->rise_at) / NH_NS);
        if (m->selected && m->bits && m->bits < 16 && (m->in >> (m->bits > 3 ? m->bits - 3 : 0)))
            nh_fault(p, "register SPI frame cut short at %u bits: MA702 commands require 16 bits", m->bits);
        m->selected = false;
        m->release_at = now;
        return;
    }
    if (now < m->ready_at)
        return;
    if (now >= m->written_at) {
        m->own[m->writing] = m->value;
        m->written_at = NH_NEVER;
        m->pulses = false;
    }
    nh_time gap = m->need_reg_gap ? IDLE_REG : IDLE_ANGLE;
    if (m->release_at && now - m->release_at < gap)
        nh_fault(p, "CS was high for %.0f ns, MA702 needs at least %.0f ns", (double)(now - m->release_at) / NH_NS,
                 (double)gap / NH_NS);
    m->selected = true;
    m->mode3 = nh_level(p, PIN_SCLK);
    m->bits = 0;
    m->in = 0;
    m->fall_at = 0;
    m->rise_at = 0;
    if (m->reply) {
        m->out = (uint16_t)((unsigned)read_reg_value(p, m, m->reply - 1u) << 8);
        m->reply = 0;
        m->need_reg_gap = true;
    } else {
        /* Page 5: data output length = 14 bits, padded with two trailing zeros in 16-bit frame. */
        unsigned code14 = magnet_code(seen(p, m) + NOISE * magnet_noise(&m->magnet), 14);
        m->out = (uint16_t)(code14 << 2);
        m->need_reg_gap = false;
    }
    nh_drive(p, PIN_MISO, give(m) ? NH_HIGH : NH_LOW);
}

static void take(nh_part *p, ma702 *m, bool bit) {
    if (m->bits < 16)
        m->in = (uint16_t)(m->in << 1 | (bit ? 1u : 0u));
    m->bits++;
    if (m->bits == 16)
        command(p, m);
}

static void clock(nh_part *p, ma702 *m, bool high) {
    nh_time now = nh_now(p);
    if (!m->selected)
        return;
    if (high) {
        m->rise_at = now;
        take(p, m, nh_level(p, PIN_MOSI));
        return;
    }
    if (m->fall_at && now - m->fall_at < CLOCK_MIN * 95 / 100)
        nh_fault(p, "SCLK period is %.0f ns, MA702 needs at least 40 ns (25 MHz max)",
                 (double)(now - m->fall_at) / NH_NS);
    m->fall_at = now;
    nh_drive(p, PIN_MISO, give(m) ? NH_HIGH : NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    /* Table 8 (p. 18): factory defaults. */
    static const uint8_t DEFAULTS[REG_SLOTS] = {
        [REG_PPT_ILIP] = 0xc0,
        [REG_PPT_HIGH] = 0x3f,
        [REG_MAG_TH] = 0x1c,
    };
    ma702 *m = state;
    if (!on)
        return;
    ma702 fresh = {
        .ready_at = nh_now(p) + START,
        .written_at = NH_NEVER,
        .delivered = true,
        .pwm = {nh_now(p) + START, 1.0 / (PWM_FREQ * PWM_TOTAL), 0, false},
    };
    for (int i = 0; i < REG_SLOTS; i++)
        fresh.own[i] = m->delivered ? m->own[i] : DEFAULTS[i];
    *m = fresh;
    magnet_start(p, &m->magnet);
    grounded(p, PIN_TEST, "TEST");
    /* Page 8: CS internal pull-up; MOSI, SCLK, SSCK, MISO (Hi-Z) internal pull-downs. */
    nh_pull(p, PIN_CS, NH_HIGH);
    nh_pull(p, PIN_MOSI, NH_LOW);
    nh_pull(p, PIN_SCLK, NH_LOW);
    nh_pull(p, PIN_SSCK, NH_LOW);
    nh_pull(p, PIN_MISO, NH_LOW);
    nh_drive(p, PIN_MISO, NH_Z);
    nh_drive(p, PIN_SSD, NH_LOW);
    nh_drive(p, PIN_A, NH_LOW);
    nh_drive(p, PIN_B, NH_LOW);
    nh_drive(p, PIN_Z, NH_LOW);
    nh_drive(p, PIN_PWM, NH_LOW);
    nh_drive(p, PIN_MGL, NH_LOW);
    nh_drive(p, PIN_MGH, NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPOL | NH_CPHA});
    nh_wake_at(p, m->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_CS)
        select_chip(p, state, high);
    else if (pin == PIN_SCLK)
        clock(p, state, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    ma702 *m = state;
    (void)port;
    if (!m->selected)
        return 0;
    if (bits)
        take(p, m, in != 0);
    return give(m);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    ma702 *m = state;
    magnet_stimulus(p, &m->magnet, index, value);
    go_on(p, m);
}

const nh_model ma702_model = {
    .name = "ma702",
    .state_size = sizeof(ma702),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
