/* MagnTek (Novosense) MT6825GT-STD after datasheet Rev. 1.8 (March 2022).
 *
 * Models SPI Mode 3 single-register and burst reads of 18-bit angle registers 0x03..0x05 with
 * PC1/PC2 even parity, No_Mag_Warning (< 30 mT) and Over_Speed (> 25000 RPM) flags and ERROR pin,
 * factory-default ABZ (1 PPR), UVW (1 pole pair), and 971.1 Hz 12-bit PWM on OUT.
 *
 * Not modelled: 3-wire SPI mode, MTP programming over HVPP (register addresses are unpublished in
 * Rev. 1.8), and power-up AB burst. */
#include "encoder/magnetic/magnet.h"

#define START (16 * NH_MS)        /* p. 7: TPwrUp = 16 ms typ */
#define LAG 1e-6                  /* p. 7: TDelay = 1 us typ */
#define LIMIT 0.5                 /* p. 7: INL +/-0.5 deg typ at 25 C */
#define SLOPE (0.5 / 0.3)         /* p. 7: +/-1.0 deg max at 0.3 mm eccentricity */
#define NOISE (0.005 / 360.0)     /* p. 7: 0.005 deg RMS typ */
#define FASTEST (25000.0 / 60.0)  /* p. 5, 7: 25000 RPM max */
#define WEAKEST 30.0              /* p. 5, 9: 30 mT min AMR saturation */
#define PWM_TOTAL 4119u           /* p. 18: 16 start + 4095 data + 8 end */
#define PWM_CLOCK 250e-9          /* p. 18: 971.1 Hz default (250 ns clock) */
#define SELECT_TIME (100 * NH_NS) /* p. 21: TL >= 100 ns */
#define CLOCK_PERIOD (64 * NH_NS) /* p. 21: TSCK >= 64 ns (15.625 MHz) */

enum { REG_ANGLE_H = 0x03, REG_ANGLE_M = 0x04, REG_ANGLE_L = 0x05 };

typedef struct mt6825 {
    magnet magnet;
    steps abz, uvw;
    pulse pwm;
    nh_time ready_at;
    bool ready, pulses;

    uint8_t latched[3]; /* bytes for 0x03, 0x04, 0x05 latched on CSN fall or burst wrap */
    uint8_t cmd, reg;
    bool is_read;
    uint8_t out_byte;
    uint16_t bits;
    bool selected;
    nh_time select_at, edge_at;
} mt6825;

static bool parity_odd8(uint8_t x) {
    x ^= x >> 4;
    x ^= x >> 2;
    return ((x ^ (x >> 1)) & 1u) != 0;
}

/* MT6825GT-STD default ROT_DIR=0 increases CCW (p. 4), matching magnet.h directly. */
static double seen(nh_part *p, const mt6825 *m) {
    return magnet_seen(p, &m->magnet, LAG, LIMIT, SLOPE);
}

static bool no_mag(nh_part *p) {
    return nh_stimulus(p, STIM_FIELD) < WEAKEST;
}

static bool over_speed(nh_part *p, const mt6825 *m) {
    return fabs(magnet_speed(p, &m->magnet)) > FASTEST;
}

/* Page 24:
 * 0x03: Angle[17:10]
 * 0x04: Angle[9:4] << 2 | No_Mag << 1 | PC1 (even parity over 0x03[7:0] + 0x04[7:1])
 * 0x05: Angle[3:0] << 4 | Over_Speed << 3 | PC2 (even parity over 0x05[7:3]) << 2 */
static void latch_angle(nh_part *p, mt6825 *m) {
    unsigned code18 = m->ready ? magnet_code(seen(p, m) + NOISE * magnet_noise(&m->magnet), 18) : 0u;
    uint8_t b3 = (uint8_t)((code18 >> 10) & 0xffu);
    uint8_t b4 = (uint8_t)(((code18 >> 4) & 0x3fu) << 2 | (no_mag(p) ? 0x02u : 0u));
    if (parity_odd8(b3) != parity_odd8(b4))
        b4 |= 0x01u;
    uint8_t b5 = (uint8_t)(((code18 & 0x0fu) << 4) | (over_speed(p, m) ? 0x08u : 0u));
    if (parity_odd8(b5))
        b5 |= 0x04u;
    m->latched[0] = b3;
    m->latched[1] = b4;
    m->latched[2] = b5;
}

static void go_on(nh_part *p, mt6825 *m) {
    nh_time now = nh_now(p);
    if (now < m->ready_at) {
        nh_wake_at(p, m->ready_at);
        return;
    }
    m->ready = true;
    double turns = seen(p, m);
    double hertz = magnet_speed(p, &m->magnet);
    nh_drive(p, PIN_ERROR, (no_mag(p) || over_speed(p, m)) ? NH_HIGH : NH_LOW);

    /* Factory default MT6825GT-STD: AB = 1 PPR (4 edges/rev), UVW = 1 pole pair (6 states/rev). */
    if (!m->pulses) {
        m->abz.at = (long long)floor(turns * 4.0);
        m->uvw.at = (long long)floor(turns * 6.0);
    }
    steps_follow(p, &m->abz, turns, hertz, 4, 0.022 / 360.0 * 4.0);
    steps_show(p, &m->abz, PIN_A, PIN_B);
    nh_drive(p, PIN_Z, steps_within(&m->abz, 4) == 0 ? NH_HIGH : NH_LOW);

    steps_follow(p, &m->uvw, turns, hertz, 6, 0.0);
    int sixth = (int)steps_within(&m->uvw, 6);
    nh_drive(p, PIN_U, sixth < 3 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_V, (sixth >= 2 && sixth < 5) ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_W, (sixth < 1 || sixth >= 4) ? NH_HIGH : NH_LOW);
    m->pulses = true;

    unsigned code12 = magnet_code(turns, 12);
    if (pulse_turns(p, &m->pwm, 16u + (code12 > 4095u ? 4095u : code12), PWM_TOTAL))
        nh_drive(p, PIN_OUT, m->pwm.high ? NH_HIGH : NH_LOW);

    nh_time next = earlier(now + MAGNET_LOOK, m->pwm.next);
    next = earlier(next, earlier(m->abz.next, m->uvw.next));
    nh_wake_at(p, next);
}

/* ------------------------------------------------------------------------ SPI */

static uint8_t read_reg_byte(nh_part *p, mt6825 *m, uint8_t reg) {
    if (reg >= REG_ANGLE_H && reg <= REG_ANGLE_L)
        return m->latched[reg - REG_ANGLE_H];
    nh_fault(p, "MT6825 SPI read of unmodelled register 0x%02x (angle registers are 0x03..0x05)", reg);
    return 0;
}

static void select_chip(nh_part *p, mt6825 *m, bool high) {
    if (high) {
        if (m->selected && m->bits && (m->bits < 16 || (m->bits % 8) != 0))
            nh_fault(p, "MT6825 SPI transfer ended at %u bits: expected 16 bits or 8-bit burst multiples", m->bits);
        m->selected = false;
        nh_drive(p, PIN_MISO, NH_Z);
        return;
    }
    if (!nh_level(p, PIN_SCK))
        nh_fault(p, "SCK is low when CSN falls: MT6825 requires SPI mode 3 (CPOL=1, CPHA=1)");
    m->selected = true;
    m->bits = 0;
    m->cmd = 0;
    m->reg = 0;
    m->is_read = false;
    m->out_byte = 0;
    m->select_at = nh_now(p);
    m->edge_at = 0;
    latch_angle(p, m);
    nh_drive(p, PIN_MISO, NH_Z);
}

static void take(nh_part *p, mt6825 *m, bool bit) {
    if (m->bits < 8) {
        m->cmd = (uint8_t)((m->cmd << 1) | (bit ? 1u : 0u));
        m->bits++;
        if (m->bits == 8) {
            m->is_read = (m->cmd & 0x80u) != 0;
            m->reg = (uint8_t)(m->cmd & 0x7fu);
            if (!m->is_read)
                nh_fault(p, "MT6825 write to register 0x%02x: MTP configuration registers are not modelled", m->reg);
        }
        return;
    }
    m->bits++;
    if (m->is_read && m->bits > 8 && ((m->bits - 8) % 8) == 0) {
        /* Advance burst pointer across 0x03 -> 0x04 -> 0x05 -> 0x03 (p. 25 Fig. 20). */
        if (m->reg == REG_ANGLE_L) {
            m->reg = REG_ANGLE_H;
            latch_angle(p, m);
        } else if (m->reg >= REG_ANGLE_H && m->reg < REG_ANGLE_L) {
            m->reg++;
        }
    }
}

static bool give(nh_part *p, mt6825 *m) {
    if (m->bits < 8 || !m->is_read)
        return false;
    unsigned pos = (unsigned)((m->bits - 8) % 8);
    if (pos == 0)
        m->out_byte = read_reg_byte(p, m, m->reg);
    return ((m->out_byte >> (7 - pos)) & 1u) != 0;
}

static void clock(nh_part *p, mt6825 *m, bool high) {
    nh_time now = nh_now(p);
    if (!m->selected)
        return;
    if (high) {
        take(p, m, nh_level(p, PIN_MOSI));
        return;
    }
    if (!m->edge_at && now - m->select_at < SELECT_TIME)
        nh_fault(p, "SCK falls %.0f ns after CSN, MT6825 needs at least 100 ns", (double)(now - m->select_at) / NH_NS);
    if (m->edge_at && now - m->edge_at < CLOCK_PERIOD * 95 / 100)
        nh_fault(p, "SCK period is %.0f ns, MT6825 needs at least 64 ns (15.625 MHz max)",
                 (double)(now - m->edge_at) / NH_NS);
    m->edge_at = now;
    bool bit = give(p, m);
    if (m->bits >= 8 && m->is_read)
        nh_drive(p, PIN_MISO, bit ? NH_HIGH : NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    mt6825 *m = state;
    if (!on)
        return;
    *m = (mt6825){
        .ready_at = nh_now(p) + START,
        .pwm = {nh_now(p) + START, PWM_CLOCK, 0, false},
    };
    magnet_start(p, &m->magnet);
    grounded(p, PIN_TEST, "TEST");
    nh_pull(p, PIN_HVPP, NH_LOW);
    nh_pull(p, PIN_CSN, NH_LOW);
    nh_drive(p, PIN_MISO, NH_Z);
    nh_drive(p, PIN_ERROR, NH_LOW);
    nh_drive(p, PIN_OUT, NH_LOW);
    nh_drive(p, PIN_A, NH_LOW);
    nh_drive(p, PIN_B, NH_LOW);
    nh_drive(p, PIN_Z, NH_LOW);
    nh_drive(p, PIN_U, NH_LOW);
    nh_drive(p, PIN_V, NH_LOW);
    nh_drive(p, PIN_W, NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPOL | NH_CPHA});
    nh_wake_at(p, m->ready_at);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_CSN)
        select_chip(p, state, high);
    else if (pin == PIN_SCK)
        clock(p, state, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    mt6825 *m = state;
    (void)port;
    if (!m->selected)
        return 0;
    if (bits)
        take(p, m, in != 0);
    return give(p, m);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    mt6825 *m = state;
    magnet_stimulus(p, &m->magnet, index, value);
    go_on(p, m);
}

const nh_model mt6825_model = {
    .name = "mt6825",
    .state_size = sizeof(mt6825),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
