/* TI ADS124S08 after datasheet SBAS660C (June 2017).
 *
 * Models SPI Mode 1 (CPOL=0, CPHA=1) command parser (NOP, WAKEUP, POWERDOWN, RESET, START, STOP,
 * RDATA, RREG, WREG), full 18-register file with Table 25 reset defaults, 12-channel + AINCOM MUX,
 * PGA gain 1..128 (or bypassed), 14 data rates (2.5..4000 SPS), internal 2.5 V reference, dual
 * matched IDAC current sources (10 uA..2000 uA) routed to any AIN0..11/AINCOM, and 24-bit signed
 * conversion output with optional STATUS and CRC-8-ATM (0x07). */
#include "nh_model.h"

#include <math.h>
#include <string.h>

#define FULL 8388608.0         /* 2^23 steps (p. 64: 1 LSB = (2*VREF/G)/2^24) */
#define RESET_TIME (1 * NH_MS) /* p. 65: 4096 * tCLK = 1.0 ms at 4.096 MHz */
#define SCLK_MIN (100 * NH_NS) /* p. 14: 10 MHz max */
#define NUM_REGS 18

enum {
    REG_ID = 0x00,
    REG_STATUS = 0x01,
    REG_INPMUX = 0x02,
    REG_PGA = 0x03,
    REG_DATARATE = 0x04,
    REG_REF = 0x05,
    REG_IDACMAG = 0x06,
    REG_IDACMUX = 0x07,
    REG_VBIAS = 0x08,
    REG_SYS = 0x09,
    REG_FSCAL2 = 0x0f,
};

enum {
    CMD_NOP = 0x00,
    CMD_WAKEUP = 0x02,
    CMD_POWERDOWN = 0x04,
    CMD_RESET = 0x06,
    CMD_START = 0x08,
    CMD_STOP = 0x0a,
    CMD_RDATA = 0x12,
};

enum { ST_IDLE = 0, ST_RREG_CNT, ST_RREG_DATA, ST_WREG_CNT, ST_WREG_DATA, ST_RDATA };

static const double RATES[16] = {2.5,   5.0,   10.0,  16.6,   20.0,   50.0,   60.0,   100.0,
                                 200.0, 400.0, 800.0, 1000.0, 2000.0, 4000.0, 4000.0, 4000.0};
static const double IDAC_AMPS[16] = {0,       10e-6,   50e-6, 100e-6, 250e-6, 500e-6, 750e-6, 1000e-6,
                                     1500e-6, 2000e-6, 0,     0,      0,      0,      0,      0};
static const int AIN_PINS[13] = {PIN_AIN0, PIN_AIN1, PIN_AIN2, PIN_AIN3,  PIN_AIN4,  PIN_AIN5,  PIN_AIN6,
                                 PIN_AIN7, PIN_AIN8, PIN_AIN9, PIN_AIN10, PIN_AIN11, PIN_AINCOM};
static const int IDAC_ELEMS[13] = {
    ELEM_INTO_AIN0_AMPS,  ELEM_INTO_AIN1_AMPS,  ELEM_INTO_AIN2_AMPS,  ELEM_INTO_AIN3_AMPS, ELEM_INTO_AIN4_AMPS,
    ELEM_INTO_AIN5_AMPS,  ELEM_INTO_AIN6_AMPS,  ELEM_INTO_AIN7_AMPS,  ELEM_INTO_AIN8_AMPS, ELEM_INTO_AIN9_AMPS,
    ELEM_INTO_AIN10_AMPS, ELEM_INTO_AIN11_AMPS, ELEM_INTO_AINCOM_AMPS};

typedef struct ads124 {
    uint8_t reg[NUM_REGS];
    int32_t data;
    bool running, ready, down;
    bool told_ref, told_cm;
    nh_time due, ready_at, sclk_at;

    bool selected;
    uint8_t state, addr, count;
    uint8_t rdata_buf[5], rdata_idx, rdata_len;
    uint8_t in_byte, out_byte, bit_idx;
} ads124;

static uint8_t crc8_atm(const uint8_t *buf, int n) {
    uint8_t crc = 0;
    for (int i = 0; i < n; i++) {
        crc ^= buf[i];
        for (int b = 0; b < 8; b++)
            crc = (crc & 0x80u) ? (uint8_t)((crc << 1) ^ 0x07u) : (uint8_t)(crc << 1);
    }
    return crc;
}

static bool pga_enabled(const ads124 *c) {
    return ((c->reg[REG_PGA] >> 3) & 3u) == 1u;
}

static int pga_gain(const ads124 *c) {
    return pga_enabled(c) ? (1 << (c->reg[REG_PGA] & 7u)) : 1;
}

static bool int_ref_on(const ads124 *c) {
    unsigned refcon = c->reg[REG_REF] & 3u;
    if (refcon == 2u)
        return true;
    return refcon == 1u && !c->down;
}

static void update_analog(nh_part *p, const ads124 *c) {
    bool ref_on = int_ref_on(c);
    nh_tune(p, ELEM_REF_SRC_VOLTS, ref_on ? 2.5 : 0.0);
    double amps[13] = {0};
    double imag = (ref_on && !c->down) ? IDAC_AMPS[c->reg[REG_IDACMAG] & 0x0fu] : 0.0;
    if (imag > 0.0) {
        unsigned m1 = c->reg[REG_IDACMUX] & 0x0fu;
        unsigned m2 = (c->reg[REG_IDACMUX] >> 4) & 0x0fu;
        if (m1 < 13u)
            amps[m1] += imag;
        if (m2 < 13u)
            amps[m2] += imag;
    }
    for (int i = 0; i < 13; i++)
        nh_tune(p, IDAC_ELEMS[i], amps[i]);

    double iavdd = 0.1e-6, idvdd = 0.1e-6;
    if (!c->down) {
        iavdd = c->running ? (pga_enabled(c) ? 180e-6 : 85e-6) : 5e-6;
        if (ref_on)
            iavdd += 185e-6;
        if (imag > 0.0)
            iavdd += 40e-6;
        idvdd = c->running ? 225e-6 : 185e-6;
    }
    nh_load(p, PIN_AVDD, iavdd);
    nh_load(p, PIN_DVDD, idvdd);
}

static void set_drdy(nh_part *p, ads124 *c, bool ready) {
    c->ready = ready;
    nh_drive(p, PIN_DRDY, ready ? NH_LOW : NH_HIGH);
}

static void schedule(nh_part *p, const ads124 *c) {
    nh_time next = c->due < c->ready_at ? c->due : c->ready_at;
    nh_wake_at(p, next);
}

static void start_conversion(nh_part *p, ads124 *c) {
    if (c->down)
        return;
    double rate = RATES[c->reg[REG_DATARATE] & 0x0fu];
    nh_time per = (nh_time)((double)NH_S / rate + 0.5);
    c->running = true;
    c->due = nh_now(p) + per;
    set_drdy(p, c, false);
    update_analog(p, c);
    schedule(p, c);
}

static int32_t sample_adc(nh_part *p, ads124 *c) {
    double avdd = nh_volts(p, PIN_AVDD);
    unsigned refsel = (c->reg[REG_REF] >> 2) & 3u;
    double vref = 0.0;
    if (refsel == 0u)
        vref = nh_volts(p, PIN_REFP0) - nh_volts(p, PIN_REFN0);
    else if (refsel == 1u)
        vref = nh_volts(p, PIN_AIN6) - nh_volts(p, PIN_AIN7);
    else if (refsel == 2u)
        vref = int_ref_on(c) ? 2.5 : 0.0;
    if (vref < 0.49) {
        if (!c->told_ref) {
            c->told_ref = true;
            nh_fault(p, "ADS124S08 reference voltage is %.2f V: needs >= 0.5 V (enable REFCON=1/2 for internal 2.5 V)",
                     vref);
        }
        return (int32_t)(FULL - 1.0);
    }
    unsigned mp = (c->reg[REG_INPMUX] >> 4) & 0x0fu;
    unsigned mn = c->reg[REG_INPMUX] & 0x0fu;
    double vp = mp < 13u ? nh_volts(p, AIN_PINS[mp]) : 0.0;
    double vn = mn < 13u ? nh_volts(p, AIN_PINS[mn]) : 0.0;
    int g = pga_gain(c);
    if (pga_enabled(c)) {
        double margin = 0.15 + fabs(vp - vn) * (g <= 16 ? 0.5 * (double)(g - 1) : 15.5);
        if ((vp < margin - 0.02 || vp > avdd - margin + 0.02 || vn < margin - 0.02 || vn > avdd - margin + 0.02) &&
            !c->told_cm) {
            c->told_cm = true;
            nh_fault(p, "ADS124S08 inputs (%.2f V, %.2f V) saturate PGA at gain %d (SBAS660C p. 8)", vp, vn, g);
        }
    }
    double vin = ((vp - vn) + nh_stimulus(p, STIM_OFFSET)) * (1.0 + nh_stimulus(p, STIM_GAIN_ERROR));
    double code = floor(vin * (double)g / vref * FULL + 0.5);
    if (code > FULL - 1.0)
        code = FULL - 1.0;
    if (code < -FULL)
        code = -FULL;
    return (int32_t)code;
}

static void prepare_rdata(ads124 *c) {
    uint8_t idx = 0;
    if (c->reg[REG_SYS] & 0x01u)
        c->rdata_buf[idx++] = c->reg[REG_STATUS];
    c->rdata_buf[idx++] = (uint8_t)(((uint32_t)c->data >> 16) & 0xffu);
    c->rdata_buf[idx++] = (uint8_t)(((uint32_t)c->data >> 8) & 0xffu);
    c->rdata_buf[idx++] = (uint8_t)((uint32_t)c->data & 0xffu);
    if (c->reg[REG_SYS] & 0x02u)
        c->rdata_buf[idx] = crc8_atm(c->rdata_buf, idx), idx++;
    c->rdata_len = idx;
    c->rdata_idx = 0;
}

static void reset_chip(nh_part *p, ads124 *c) {
    memset(c, 0, sizeof *c);
    /* Page 72 Table 25 reset defaults (DEV_ID=0x00 for ADS124S08). */
    c->reg[REG_ID] = 0x00;
    c->reg[REG_STATUS] = 0x80; /* FL_POR = 1, RDY = 0 after reset time */
    c->reg[REG_INPMUX] = 0x01;
    c->reg[REG_PGA] = 0x00;
    c->reg[REG_DATARATE] = 0x14;
    c->reg[REG_REF] = 0x10;
    c->reg[REG_IDACMAG] = 0x00;
    c->reg[REG_IDACMUX] = 0xff;
    c->reg[REG_SYS] = 0x10;
    c->reg[REG_FSCAL2] = 0x40;
    c->due = NH_NEVER;
    c->ready_at = nh_now(p) + RESET_TIME;
    set_drdy(p, c, false);
    nh_drive(p, PIN_DOUT, NH_Z);
    update_analog(p, c);
    schedule(p, c);
}

/* ------------------------------------------------------------------------ SPI */

static void on_byte(nh_part *p, ads124 *c, uint8_t b) {
    if (c->state == ST_RREG_CNT) {
        c->count = (uint8_t)((b & 0x1fu) + 1u);
        c->state = ST_RREG_DATA;
        c->out_byte = c->addr < NUM_REGS ? c->reg[c->addr] : 0;
        return;
    }
    if (c->state == ST_RREG_DATA) {
        c->addr++;
        if (--c->count == 0) {
            c->state = ST_IDLE;
            c->out_byte = 0;
        } else {
            c->out_byte = c->addr < NUM_REGS ? c->reg[c->addr] : 0;
        }
        return;
    }
    if (c->state == ST_WREG_CNT) {
        c->count = (uint8_t)((b & 0x1fu) + 1u);
        c->state = ST_WREG_DATA;
        c->out_byte = 0;
        return;
    }
    if (c->state == ST_WREG_DATA) {
        if (c->addr == REG_STATUS)
            c->reg[REG_STATUS] = (uint8_t)((c->reg[REG_STATUS] & 0x7fu) | (b & 0x80u));
        else if (c->addr > REG_STATUS && c->addr < NUM_REGS)
            c->reg[c->addr] = b;
        c->addr++;
        update_analog(p, c);
        if (--c->count == 0)
            c->state = ST_IDLE;
        c->out_byte = 0;
        return;
    }
    if (c->state == ST_RDATA) {
        c->rdata_idx++;
        if (c->rdata_idx >= c->rdata_len) {
            c->state = ST_IDLE;
            c->out_byte = 0;
        } else {
            c->out_byte = c->rdata_buf[c->rdata_idx];
        }
        return;
    }
    /* ST_IDLE: decode command opcode (Table 24, p. 65). */
    c->out_byte = 0;
    if ((b & 0xe0u) == 0x20u) {
        c->addr = b & 0x1fu;
        c->state = ST_RREG_CNT;
        return;
    }
    if ((b & 0xe0u) == 0x40u) {
        c->addr = b & 0x1fu;
        c->state = ST_WREG_CNT;
        return;
    }
    switch (b & 0xfeu) {
    case CMD_NOP:
        break;
    case CMD_WAKEUP:
        c->down = false;
        update_analog(p, c);
        break;
    case CMD_POWERDOWN:
        c->down = true;
        c->running = false;
        c->due = NH_NEVER;
        set_drdy(p, c, false);
        update_analog(p, c);
        schedule(p, c);
        break;
    case CMD_RESET:
        reset_chip(p, c);
        break;
    case CMD_START:
        start_conversion(p, c);
        break;
    case CMD_STOP:
        c->running = false;
        c->due = NH_NEVER;
        update_analog(p, c);
        schedule(p, c);
        break;
    case CMD_RDATA:
        set_drdy(p, c, false);
        prepare_rdata(c);
        c->state = ST_RDATA;
        c->out_byte = c->rdata_buf[0];
        break;
    default:
        break;
    }
}

static void take_bit(nh_part *p, ads124 *c, bool bit) {
    c->in_byte = (uint8_t)((c->in_byte << 1) | (bit ? 1u : 0u));
    c->bit_idx++;
    if (c->bit_idx == 8) {
        uint8_t b = c->in_byte;
        c->in_byte = 0;
        c->bit_idx = 0;
        on_byte(p, c, b);
    }
}

static bool give_bit(const ads124 *c) {
    return ((c->out_byte >> (7 - c->bit_idx)) & 1u) != 0;
}

static void select_chip(nh_part *p, ads124 *c, bool high) {
    if (high) {
        c->selected = false;
        c->state = ST_IDLE;
        c->bit_idx = 0;
        c->in_byte = 0;
        c->out_byte = 0;
        nh_drive(p, PIN_DOUT, NH_Z);
        return;
    }
    if (nh_level(p, PIN_SCLK))
        nh_fault(p, "SCLK is high when CS falls: ADS124S08 requires SPI mode 1 (CPOL=0, CPHA=1)");
    c->selected = true;
    c->state = ST_IDLE;
    c->bit_idx = 0;
    c->in_byte = 0;
    c->out_byte = 0;
    c->sclk_at = 0;
    nh_drive(p, PIN_DOUT, NH_LOW);
}

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    ads124 *c = state;
    if (!on)
        return;
    reset_chip(p, c);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA});
}

static void wake(nh_part *p, void *state) {
    ads124 *c = state;
    nh_time now = nh_now(p);
    if (now >= c->ready_at) {
        c->ready_at = NH_NEVER;
        c->reg[REG_STATUS] &= (uint8_t)~0x40u; /* RDY = 0 (device ready) */
        if (nh_level(p, PIN_START))
            start_conversion(p, c);
    }
    if (now >= c->due) {
        c->due = NH_NEVER;
        c->data = sample_adc(p, c);
        set_drdy(p, c, true);
        bool single = (c->reg[REG_DATARATE] & 0x20u) != 0;
        if (!single && !c->down) {
            double rate = RATES[c->reg[REG_DATARATE] & 0x0fu];
            c->due = now + (nh_time)((double)NH_S / rate + 0.5);
        } else {
            c->running = false;
            update_analog(p, c);
        }
    }
    schedule(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    ads124 *c = state;
    if (pin == PIN_RESET && !high) {
        reset_chip(p, c);
        return;
    }
    if (pin == PIN_START) {
        if (high)
            start_conversion(p, c);
        else {
            c->running = false;
            c->due = NH_NEVER;
            update_analog(p, c);
            schedule(p, c);
        }
        return;
    }
    if (pin == PIN_CS) {
        select_chip(p, c, high);
        return;
    }
    if (pin == PIN_SCLK && c->selected) {
        nh_time now = nh_now(p);
        if (!high) {
            take_bit(p, c, nh_level(p, PIN_DIN));
            return;
        }
        if (c->sclk_at && now - c->sclk_at < SCLK_MIN * 95 / 100)
            nh_fault(p, "ADS124S08 SCLK period is %.0f ns: minimum is 100 ns (10 MHz max)",
                     (double)(now - c->sclk_at) / NH_NS);
        c->sclk_at = now;
        nh_drive(p, PIN_DOUT, give_bit(c) ? NH_HIGH : NH_LOW);
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    ads124 *c = state;
    (void)port;
    if (!c->selected)
        return 0;
    if (bits)
        take_bit(p, c, in != 0);
    return give_bit(c);
}

const nh_model ads124s08_model = {
    .name = "ads124s08",
    .state_size = sizeof(ads124),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
};
