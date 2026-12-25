/* Bosch Sensortec BMI323 behavioral model after BST-BMI323-DS000-13 Rev 1.7 (April 15, 2026).
 *
 * Models:
 *   - Native 16-bit word register map (LSB first, MSB second; single-byte writes discarded, Sec. 7.2)
 *   - Mandatory dummy bytes on every read: 2 dummy bytes on I2C, 1 dummy byte on SPI (pp. 195-204)
 *   - I2C boot default (0x68 when SDO=0, 0x69 when SDO=1) and CSB rising-edge switch to SPI Mode 0/3
 *   - CHIP_ID (0x00) = 0x0043, CMD (0x7E) = 0xDEAF soft reset, 0x8000 invalid sentinel before valid data
 *   - ACC_CONF (0x20) +/-2..+/-16 g & GYR_CONF (0x21) +/-125..+/-2000 dps, 0.78125..6400 Hz, 30 ms gyro start.
 */
#include "imu/six-axis/six.h"

enum {
    REG_CHIP_ID = 0x00,
    REG_ERR_REG = 0x01,
    REG_STATUS = 0x02,
    REG_ACC_X = 0x03,
    REG_ACC_Y = 0x04,
    REG_ACC_Z = 0x05,
    REG_GYR_X = 0x06,
    REG_GYR_Y = 0x07,
    REG_GYR_Z = 0x08,
    REG_TEMP = 0x09,
    REG_TIME_0 = 0x0A,
    REG_TIME_1 = 0x0B,
    REG_ACC_CONF = 0x20,
    REG_GYR_CONF = 0x21,
    REG_CMD = 0x7E,
};

#define START_UP (1500 * NH_US) /* Table 1 p. 8: 1.5 ms POR to serial IF */
#define ACC_START (2 * NH_MS)   /* Table 2 p. 9: 2 ms accel suspend->HP */
#define GYR_START (30 * NH_MS)  /* Table 5 p. 10: 30 ms gyro suspend->HP */
#define INVALID_WORD ((int16_t) - 32768)

typedef struct {
    bool powered;
    bool spi_mode;
    bool i2c_pointed;
    uint8_t reg;
    uint8_t byte_phase; /* 0 = LSB, 1 = MSB */
    uint8_t dummy_left;
    uint8_t wr_lsb;

    /* SPI bit shifter (Mode 0 / Mode 3). */
    bool spi_sel;
    bool spi_reads;
    uint8_t spi_in, spi_out, spi_bit;
    uint16_t spi_bytes;

    uint16_t regs[128];
    axes accel, gyro;
    int16_t temp_raw;
    nh_time ready_at;
    nh_time boot_at;
    uint64_t dice;
} bmi323_state;

static double bmi323_odr(unsigned code) {
    static const double ODR[15] = {
        0.0, 0.78125, 1.5625, 3.125, 6.25, 12.5, 25.0, 50.0, 100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0,
    };
    return code <= 14u ? ODR[code] : 0.0;
}

static void settle(nh_part *p, bmi323_state *s) {
    static const double SA[4] = {16384.0, 8192.0, 4096.0, 2048.0};
    static const double SG[5] = {262.144, 131.072, 65.536, 32.768, 16.384};

    uint16_t ac = s->regs[REG_ACC_CONF];
    uint16_t gc = s->regs[REG_GYR_CONF];
    unsigned a_mode = (ac >> 12) & 0x07u;
    unsigned g_mode = (gc >> 12) & 0x07u;

    double a_was = s->accel.hertz, g_was = s->gyro.hertz;
    s->accel.hertz = (a_mode == 3u || a_mode == 4u || a_mode == 7u) ? bmi323_odr(ac & 0x0Fu) : 0.0;
    s->gyro.hertz = (g_mode == 3u || g_mode == 4u || g_mode == 7u) ? bmi323_odr(gc & 0x0Fu) : 0.0;

    unsigned a_rng = (ac >> 4) & 0x07u;
    unsigned g_rng = (gc >> 4) & 0x07u;
    s->accel.per_unit = SA[a_rng < 4u ? a_rng : 3u];
    s->gyro.per_unit = SG[g_rng < 5u ? g_rng : 4u];
    s->accel.band = s->accel.hertz / 2.0;
    s->gyro.band = s->gyro.hertz / 2.0;
    for (int i = 0; i < 3; i++) {
        s->accel.density[i] = 180e-6; /* Table 2 p. 9: 180 ug/rtHz */
        s->gyro.density[i] = 7e-3;    /* Table 5 p. 10: 7 mdps/rtHz */
    }

    if (s->accel.hertz != a_was) {
        if (s->accel.hertz <= 0.0)
            s->accel.valid = false;
        axes_start(p, &s->accel, a_was > 0.0 ? 0 : ACC_START);
    }
    if (s->gyro.hertz != g_was) {
        if (s->gyro.hertz <= 0.0)
            s->gyro.valid = false;
        axes_start(p, &s->gyro, g_was > 0.0 ? 0 : GYR_START);
    }

    /* Table 1 p. 8: 790 uA combo HP, 145 uA accel HP, 15 uA suspend. */
    double idd = 15e-6;
    if (s->gyro.hertz > 0.0)
        idd = (g_mode == 7u) ? 790e-6 : (g_mode == 4u) ? 690e-6 : 390e-6;
    else if (s->accel.hertz > 0.0)
        idd = (a_mode == 7u) ? 145e-6 : 45e-6;
    nh_load(p, PIN_VDD, idd);
}

static void step_sensors(nh_part *p, bmi323_state *s) {
    bool a_new = axes_due(p, &s->accel, &s->dice);
    bool g_new = axes_due(p, &s->gyro, &s->dice);
    if (a_new)
        s->regs[REG_STATUS] |= (1u << 7); /* drdy_acc */
    if (g_new)
        s->regs[REG_STATUS] |= (1u << 6); /* drdy_gyr */
    if (a_new || g_new) {
        s->temp_raw = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 23.0) * 512.0);
        s->regs[REG_STATUS] |= (1u << 5); /* drdy_temp */
    }
    nh_wake_at(p, sooner(s->accel.next, s->gyro.next));
}

static void reset_chip(nh_part *p, bmi323_state *s) {
    uint64_t dice = s->dice;
    nh_time boot = s->boot_at;
    *s = (bmi323_state){
        .powered = true,
        .dice = dice,
        .boot_at = boot,
        .ready_at = nh_now(p) + START_UP,
        .temp_raw = INVALID_WORD,
    };
    s->regs[REG_CHIP_ID] = 0x0043u; /* Table 36 p. 61: CHIP_ID low byte 0x43 */
    s->regs[REG_STATUS] = 0x0001u;  /* por_detected */
    s->regs[REG_ACC_CONF] = 0x0028u;
    s->regs[REG_GYR_CONF] = 0x0048u;
    s->accel = (axes){.offset = 0.020, .next = NH_NEVER};
    s->gyro = (axes){.offset = 1.0, .gyro = true, .next = NH_NEVER};
    for (int i = 0; i < 3; i++) {
        s->accel.data[i] = INVALID_WORD;
        s->gyro.data[i] = INVALID_WORD;
    }
    settle(p, s);
}

static uint16_t read_word(nh_part *p, bmi323_state *s, uint8_t reg) {
    if (nh_now(p) < s->ready_at)
        return 0x0000u;
    switch (reg) {
    case REG_CHIP_ID:
        return 0x0043u;
    case REG_STATUS: {
        uint16_t v = s->regs[REG_STATUS];
        s->regs[REG_STATUS] &= (uint16_t)~0x0001u; /* clear por_detected on read */
        return v;
    }
    case REG_ACC_X:
    case REG_ACC_Y:
    case REG_ACC_Z:
        s->regs[REG_STATUS] &= (uint16_t) ~(1u << 7);
        return s->accel.valid ? (uint16_t)s->accel.data[reg - REG_ACC_X] : (uint16_t)INVALID_WORD;
    case REG_GYR_X:
    case REG_GYR_Y:
    case REG_GYR_Z:
        s->regs[REG_STATUS] &= (uint16_t) ~(1u << 6);
        return s->gyro.valid ? (uint16_t)s->gyro.data[reg - REG_GYR_X] : (uint16_t)INVALID_WORD;
    case REG_TEMP:
        s->regs[REG_STATUS] &= (uint16_t) ~(1u << 5);
        return (uint16_t)s->temp_raw;
    case REG_TIME_0:
    case REG_TIME_1: {
        uint32_t ticks = (uint32_t)((double)(nh_now(p) - s->boot_at) / (39.0625 * (double)NH_US));
        return reg == REG_TIME_0 ? (uint16_t)(ticks & 0xFFFFu) : (uint16_t)(ticks >> 16);
    }
    default:
        return reg < 128u ? s->regs[reg] : 0u;
    }
}

static void write_word(nh_part *p, bmi323_state *s, uint8_t reg, uint16_t val) {
    if (nh_now(p) < s->ready_at) {
        nh_fault(p, "BMI323 register 0x%02x written during 1.5 ms power-on/reset window", (unsigned)reg);
        return;
    }
    if (reg == REG_CMD && val == 0xDEAFu) {
        reset_chip(p, s);
        step_sensors(p, s);
        return;
    }
    if (reg < 0x20u || reg >= 128u)
        return;
    s->regs[reg] = val;
    settle(p, s);
    step_sensors(p, s);
}

static uint8_t next_read_byte(nh_part *p, bmi323_state *s) {
    if (s->dummy_left > 0u) {
        s->dummy_left--;
        return 0x00u; /* Mandatory dummy bytes: 2 on I2C, 1 on SPI */
    }
    uint16_t w = read_word(p, s, s->reg);
    if (s->byte_phase == 0u) {
        s->byte_phase = 1u;
        return (uint8_t)(w & 0xFFu);
    }
    s->byte_phase = 0u;
    s->reg = (uint8_t)((s->reg + 1u) & 0x7Fu);
    return (uint8_t)((w >> 8) & 0xFFu);
}

static void power(nh_part *p, void *state, bool on) {
    bmi323_state *s = state;
    if (!on) {
        s->powered = false;
        nh_drive(p, PIN_INT1, NH_Z);
        nh_drive(p, PIN_INT2, NH_Z);
        nh_drive(p, PIN_SDO, NH_Z);
        return;
    }
    nh_pull(p, PIN_CSB, NH_HIGH);
    s->dice = 0xb3230001ULL;
    s->boot_at = nh_now(p);
    reset_chip(p, s);
    step_sensors(p, s);
}

static void wake(nh_part *p, void *state) {
    step_sensors(p, state);
}

static void spi_select(nh_part *p, bmi323_state *s, bool high) {
    if (high && s->spi_sel && s->spi_bit != 0u)
        nh_fault(p, "BMI323 SPI frame ended mid-byte (%u bits)", (unsigned)s->spi_bit);
    if (high && s->spi_sel)
        s->spi_mode = true; /* Sec. 7.2.1 p. 194: CSB rising edge switches permanently to SPI until reset */
    s->spi_sel = !high;
    s->spi_bit = 0u;
    s->spi_bytes = 0u;
    s->byte_phase = 0u;
    nh_drive(p, PIN_SDO, NH_Z);
}

static bool spi_give(nh_part *p, bmi323_state *s) {
    if (!s->spi_bytes || !s->spi_reads)
        return true;
    if (s->spi_bit == 0u)
        s->spi_out = next_read_byte(p, s);
    return ((s->spi_out >> (7u - s->spi_bit)) & 1u) != 0u;
}

static void spi_take(nh_part *p, bmi323_state *s, bool bit) {
    s->spi_in = (uint8_t)((s->spi_in << 1) | (bit ? 1u : 0u));
    s->spi_bit = (uint8_t)((s->spi_bit + 1u) & 7u);
    if (s->spi_bit != 0u)
        return;
    if (s->spi_bytes == 0u) {
        s->spi_reads = (s->spi_in & 0x80u) != 0u;
        s->reg = (uint8_t)(s->spi_in & 0x7Fu);
        s->dummy_left = s->spi_reads ? 1u : 0u; /* 1 dummy byte on SPI reads */
        s->byte_phase = 0u;
    } else if (!s->spi_reads) {
        if (s->byte_phase == 0u) {
            s->wr_lsb = s->spi_in;
            s->byte_phase = 1u;
        } else {
            uint16_t val = (uint16_t)s->wr_lsb | ((uint16_t)s->spi_in << 8);
            write_word(p, s, s->reg, val);
            s->reg = (uint8_t)((s->reg + 1u) & 0x7Fu);
            s->byte_phase = 0u;
        }
    }
    if (s->spi_bytes < 65535u)
        s->spi_bytes++;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    bmi323_state *s = state;
    if (!s->powered)
        return;
    if (pin == PIN_CSB) {
        spi_select(p, s, high);
    } else if (pin == PIN_SCX && s->spi_sel) {
        if (!high) {
            if (s->spi_bytes && s->spi_reads)
                nh_drive(p, PIN_SDO, spi_give(p, s) ? NH_HIGH : NH_LOW);
        } else {
            spi_take(p, s, nh_level(p, PIN_SDX));
        }
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    bmi323_state *s = state;
    if (!s->spi_sel)
        return 1u;
    if (bits)
        spi_take(p, s, in != 0u);
    else
        nh_listen(p, port, &(nh_msg){.bits = 1, .flags = nh_level(p, PIN_SCX) ? NH_CPOL | NH_CPHA : 0});
    return spi_give(p, s) ? 1u : 0u;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    bmi323_state *s = state;
    (void)port;
    if (!s->powered || s->spi_mode || !nh_level(p, PIN_CSB))
        return false;
    if (nh_level(p, PIN_SDO)) {
        nh_fault(p, "SDO is high: BMI323 answers at 0x69 then, while this part is described with 0x68");
        return false;
    }
    if (read) {
        s->dummy_left = 2u; /* Sec. 7.2.2 p. 199: 2 mandatory dummy bytes on I2C read */
        s->byte_phase = 0u;
    } else {
        s->i2c_pointed = false;
        s->byte_phase = 0u;
    }
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    bmi323_state *s = state;
    (void)port;
    if (!s->powered || s->spi_mode)
        return false;
    if (!s->i2c_pointed) {
        s->reg = (uint8_t)(byte & 0x7Fu);
        s->i2c_pointed = true;
        s->byte_phase = 0u;
    } else if (s->byte_phase == 0u) {
        s->wr_lsb = byte;
        s->byte_phase = 1u;
    } else {
        uint16_t val = (uint16_t)s->wr_lsb | ((uint16_t)byte << 8);
        write_word(p, s, s->reg, val);
        s->reg = (uint8_t)((s->reg + 1u) & 0x7Fu);
        s->byte_phase = 0u;
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    bmi323_state *s = state;
    (void)port;
    return next_read_byte(p, s);
}

const nh_model bmi323_model = {
    .name = "bmi323",
    .state_size = sizeof(bmi323_state),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
