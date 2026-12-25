/* Monolithic Power Systems MA732, after datasheet Rev. 1.0 (4/23/2019).
 *
 * Models SPI Mode 0 and Mode 3 (16-bit angle read, register read, NVM register write with 20 ms
 * burn time), BCT/ETX/ETY side-shaft elliptical Hall gain trim, FW noise bandwidth scaling,
 * incremental ABZ quadrature output (1..1024 PPR), 970 Hz 14-bit PWM output, and programmable
 * MGL/MGH magnetic field strength flags (both pins and register 27).
 *
 * Not modelled: the 2-wire SSI interface (SSCK/SSD), custom ILIP index pulse shapes beyond ILIP=0,
 * and dynamic filter-window step response beyond steady-state latency and RMS noise scaling. */
#include "encoder/magnetic/magnet.h"

#define START (12 * NH_MS)       /* p. 5: power-up time 12 ms typ/max at default FW=119 */
#define LAG 10e-6                /* p. 5: constant-speed latency 10 us typ */
#define LIMIT 0.7                /* p. 5: INL 0.7 deg typ at 25 C */
#define SLOPE 0.8                /* estimate from p. 9 positioning tolerance */
#define WRITE_TIME (20 * NH_MS)  /* p. 11: tnvm = 20 ms min */
#define IDLE_ANGLE (150 * NH_NS) /* p. 11: tidleAngle = 150 ns min */
#define IDLE_REG (750 * NH_NS)   /* p. 11: tidleReg = 750 ns min */
#define CLOCK_MIN (40 * NH_NS)   /* p. 11: tsclk = 40 ns min (25 MHz) */
#define CS_HOLD (25 * NH_NS)     /* p. 11: tcsH = 25 ns min */
#define PWM_FREQ 970.0           /* p. 5: 970 Hz typ */
#define PWM_TOTAL 16448u         /* 514 * 32 ticks: duty 1/514 at 0 deg to 513/514 at full scale */

enum {
    REG_Z_LOW = 0,
    REG_Z_HIGH = 1,
    REG_BCT = 2,
    REG_ET = 3,
    REG_PPT_ILIP = 4,
    REG_PPT_HIGH = 5,
    REG_MAG_TH = 6,
    REG_RD = 9,
    REG_FW = 14,
    REG_HYS = 16,
    REG_STATUS = 27,
    REG_SLOTS = 28,
};

enum { CMD_ANGLE = 0, CMD_READ = 2, CMD_WRITE = 4 };

typedef struct ma732 {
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
} ma732;

static bool valid_writable(unsigned reg) {
    return reg <= REG_MAG_TH || reg == REG_RD || reg == REG_FW || reg == REG_HYS;
}

static bool valid_readable(unsigned reg) {
    return valid_writable(reg) || reg == REG_STATUS;
}

static uint8_t reg_mask(unsigned reg) {
    switch (reg) {
    case REG_Z_LOW:
    case REG_Z_HIGH:
    case REG_BCT:
    case REG_PPT_HIGH:
    case REG_FW:
    case REG_HYS:
        return 0xff;
    case REG_ET:
        return 0x03;
    case REG_PPT_ILIP:
    case REG_MAG_TH:
        return 0xfc;
    case REG_RD:
        return 0x80;
    default:
        return 0;
    }
}

static bool ccw_positive(const ma732 *m) {
    return (m->own[REG_RD] >> 7) != 0;
}

/* Page 22 Table 19: RMS noise decreases as filter window FW increases (51..187). */
static double noise_turns(const ma732 *m) {
    double deg = 0.017;
    if (m->own[REG_FW] <= 51)
        deg = 0.070;
    else if (m->own[REG_FW] <= 68)
        deg = 0.048;
    else if (m->own[REG_FW] <= 85)
        deg = 0.034;
    else if (m->own[REG_FW] <= 102)
        deg = 0.024;
    else if (m->own[REG_FW] <= 119)
        deg = 0.017;
    else if (m->own[REG_FW] <= 136)
        deg = 0.012;
    else if (m->own[REG_FW] <= 153)
        deg = 0.0085;
    else if (m->own[REG_FW] <= 170)
        deg = 0.006;
    else
        deg = 0.004;
    return deg / 360.0;
}

/* magnet.h counts CCW positive. By default (RD=0), MA732 increases CW (p. 21).
 * BCT/ETX/ETY (pp. 19-21): trims X or Y Hall channel gain by (1 - BCT / 258) to linearize
 * off-axis / side-shaft elliptical fields. Zero offset: aOUT = aRAW + Z (mod 2^16). */
static double seen(nh_part *p, const ma732 *m) {
    double turns = magnet_seen(p, &m->magnet, LAG, LIMIT, SLOPE);
    double raw = ccw_positive(m) ? turns : -turns;
    unsigned et = m->own[REG_ET] & 3u;
    if (et != 0 && m->own[REG_BCT] != 0) {
        const double two_pi = 6.28318530717958647692;
        double rad = raw * two_pi;
        double gain = 1.0 - (double)m->own[REG_BCT] / 258.0;
        double x = cos(rad) * ((et & 1u) ? gain : 1.0);
        double y = sin(rad) * ((et & 2u) ? gain : 1.0);
        raw = atan2(y, x) / two_pi;
    }
    double z = (double)((unsigned)m->own[REG_Z_HIGH] << 8 | m->own[REG_Z_LOW]) / 65536.0;
    return raw + z;
}

/* Page 21 Table 17: thresholds at VDD = 3.3 V, scaled by VDD / 3.3 V. */
static void show_field(nh_part *p, ma732 *m) {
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

static uint8_t read_reg_value(nh_part *p, ma732 *m, unsigned reg) {
    if (reg == REG_STATUS) {
        show_field(p, m);
        return (uint8_t)((m->strong ? 0x80u : 0u) | (m->weak ? 0x40u : 0u));
    }
    return m->own[reg];
}

static void show_abz(nh_part *p, ma732 *m, double turns, double hertz) {
    unsigned ppt = ((unsigned)m->own[REG_PPT_HIGH] << 2) | (unsigned)(m->own[REG_PPT_ILIP] >> 6);
    int per_turn = (int)(4u * (ppt + 1u));
    if (!m->pulses)
        m->abz.at = (long long)floor(turns * per_turn);
    /* Page 23 Table 20: default HYS=156 gives 0.52 deg hysteresis (~5.9 edges at 4096/rev). */
    double hys_deg = (m->own[REG_HYS] <= 84) ? 0.08 : (m->own[REG_HYS] >= 200 ? 2.8 : 0.52);
    steps_follow(p, &m->abz, turns, hertz, per_turn, hys_deg / 360.0 * per_turn);
    steps_show(p, &m->abz, PIN_A, PIN_B);
    nh_drive(p, PIN_Z, steps_within(&m->abz, per_turn) == 0 ? NH_HIGH : NH_LOW);
}

static void go_on(nh_part *p, ma732 *m) {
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
    /* Page 23-24: duty = (1 + 512 * turns) / 514 = (32 + code14) / 16448. */
    unsigned code14 = magnet_code(turns, 14);
    if (pulse_turns(p, &m->pwm, 32u + code14, PWM_TOTAL))
        nh_drive(p, PIN_PWM, m->pwm.high ? NH_HIGH : NH_LOW);
    nh_time next = earlier(now + MAGNET_LOOK, m->written_at);
    next = earlier(next, earlier(m->abz.next, m->pwm.next));
    nh_wake_at(p, next);
}

/* ------------------------------------------------------------------------ SPI */

static void command(nh_part *p, ma732 *m) {
    unsigned cmd = m->in >> 13;
    unsigned reg = (m->in >> 8) & 0x1fu;
    if (cmd == CMD_ANGLE)
        return;
    if (cmd == CMD_READ) {
        if (!valid_readable(reg)) {
            nh_fault(p, "SPI read of unknown MA732 register %u (0x%02x)", reg, reg);
            return;
        }
        m->reply = (uint8_t)(reg + 1u);
        m->need_reg_gap = true;
        return;
    }
    if (cmd == CMD_WRITE) {
        if (!valid_writable(reg)) {
            nh_fault(p, "SPI write to read-only or unknown MA732 register %u (0x%02x)", reg, reg);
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
    nh_fault(p, "unknown MA732 SPI command 0x%04x", m->in);
}

static bool give(const ma732 *m) {
    return (m->out >> (15 - (m->bits & 15))) & 1u;
}

static void select_chip(nh_part *p, ma732 *m, bool high) {
    nh_time now = nh_now(p);
    if (high) {
        nh_drive(p, PIN_MISO, NH_Z);
        if (m->selected && m->bits && m->rise_at && now - m->rise_at < CS_HOLD)
            nh_fault(p, "CS rises %.0f ns after SCLK, MA732 needs at least 25 ns", (double)(now - m->rise_at) / NH_NS);
        if (m->selected && m->bits && m->bits < 16 && (m->in >> (m->bits > 3 ? m->bits - 3 : 0)))
            nh_fault(p, "register SPI frame cut short at %u bits: MA732 commands require 16 bits", m->bits);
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
        nh_fault(p, "CS was high for %.0f ns, MA732 needs at least %.0f ns", (double)(now - m->release_at) / NH_NS,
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
        /* Page 12: 16-bit serial output word Angle(15:0), MSB first. */
        unsigned code16 = magnet_code(seen(p, m) + noise_turns(m) * magnet_noise(&m->magnet), 16);
        m->out = (uint16_t)code16;
        m->need_reg_gap = false;
    }
    nh_drive(p, PIN_MISO, give(m) ? NH_HIGH : NH_LOW);
}

static void take(nh_part *p, ma732 *m, bool bit) {
    if (m->bits < 16)
        m->in = (uint16_t)(m->in << 1 | (bit ? 1u : 0u));
    m->bits++;
    if (m->bits == 16)
        command(p, m);
}

static void clock(nh_part *p, ma732 *m, bool high) {
    nh_time now = nh_now(p);
    if (!m->selected)
        return;
    if (high) {
        m->rise_at = now;
        take(p, m, nh_level(p, PIN_MOSI));
        return;
    }
    if (m->fall_at && now - m->fall_at < CLOCK_MIN * 95 / 100)
        nh_fault(p, "SCLK period is %.0f ns, MA732 needs at least 40 ns (25 MHz max)",
                 (double)(now - m->fall_at) / NH_NS);
    m->fall_at = now;
    nh_drive(p, PIN_MISO, give(m) ? NH_HIGH : NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    /* Page 17 Table 8: factory defaults. */
    static const uint8_t DEFAULTS[REG_SLOTS] = {
        [REG_PPT_ILIP] = 0xc0, [REG_PPT_HIGH] = 0xff, [REG_MAG_TH] = 0x1c, [REG_FW] = 0x77, [REG_HYS] = 0x9c,
    };
    ma732 *m = state;
    if (!on)
        return;
    ma732 fresh = {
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
    /* Page 3, 6: CS internal pull-up; MOSI, SCLK, SSCK, MISO (Hi-Z) internal pull-downs. */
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
    ma732 *m = state;
    (void)port;
    if (!m->selected)
        return 0;
    if (bits)
        take(p, m, in != 0);
    return give(m);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    ma732 *m = state;
    magnet_stimulus(p, &m->magnet, index, value);
    go_on(p, m);
}

const nh_model ma732_model = {
    .name = "ma732",
    .state_size = sizeof(ma732),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
