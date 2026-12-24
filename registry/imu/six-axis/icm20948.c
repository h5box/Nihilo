/* TDK InvenSense ICM-20948 after its datasheet DS-000189, revision 1.3 (June 2017): two chips in one case, a sensor of
 * motion and the magnetometer AK09916, which stands on the auxiliary bus of the first. A program reaches it through the
 * bypass, or has the first chip read it as a master. How often the AK09916 measures and how it changes its mode is in
 * AKM's own datasheet, 015007392-E-02 of December 2015.
 *
 * Not in here: the FIFO, the self-tests, the motion processor, wake on motion, FSYNC, the offsets that a program may
 * write, sensors at AUX_DA and AUX_CL, the time that the master takes, the lag of the filters, the tolerance of the
 * clock, how offset and gain follow the temperature. What a program would miss of it is reported. */
#include "serial.h"
#include "six.h"

/* Bank 0 */
enum { WHO_AM_I = 0, USER_CTRL = 3, LP_CONFIG = 5, PWR_MGMT_1, PWR_MGMT_2, INT_PIN_CFG = 0x0f, INT_ENABLE };
enum { INT_ENABLE_1 = 0x11, INT_ENABLE_2, INT_ENABLE_3, I2C_MST_STATUS = 0x17, INT_STATUS = 0x19, INT_STATUS_1 };
enum { DATA = 0x2d, EXT = 0x3b, EXT_END = 0x53, FIFO_EN_1 = 0x66, FIFO_EN_2, FIFO_R_W = 0x72, FIFO_CFG = 0x76 };
enum { DATA_RDY_STATUS = 0x74, REG_BANK_SEL = 0x7f };
/* Bank 2 */
enum { GYRO_SMPLRT_DIV = 0, GYRO_CONFIG_1, GYRO_CONFIG_2, OFFSETS, OFFSETS_END = 9, ACCEL_SMPLRT_DIV_1 = 0x10 };
enum { ACCEL_INTEL_CTRL = 0x12, ACCEL_CONFIG = 0x14, ACCEL_CONFIG_2, FSYNC_CONFIG = 0x52, MOD_CTRL_USR = 0x54 };
/* Bank 3 */
enum { I2C_MST_ODR_CONFIG = 0, I2C_MST_CTRL, I2C_MST_DELAY_CTRL, SLV = 3, SLV4_ADDR = 0x13, SLV4_REG, SLV4_CTRL };
enum { SLV4_DO = 0x16, SLV4_DI };

enum { I2C_MST_EN = 32, I2C_IF_DIS = 16 };
enum { ACCEL_CYCLE = 32, GYRO_CYCLE = 16 };
enum { DEVICE_RESET = 128, SLEEP = 64, LP_EN = 32, TEMP_DIS = 8 };
enum { INT_LOW = 128, INT_OPEN = 64, INT_LATCH = 32, BYPASS_EN = 2 };
enum { READS = 128, ENABLED = 128 };

/* Table 5: 11 ms are typical and 100 ms the most from the supply to the first register. A program has to wait for the
 * slowest piece. How long a reset takes nobody says: the typical start, as an estimate. */
#define START_UP (100 * NH_MS)
#define RESET_TIME (11 * NH_MS)
#define GYRO_START (35 * NH_MS)
#define ACCEL_START (20 * NH_MS)
#define PULSE (50 * NH_US)

/* The magnetometer */
enum { MAG_ADDRESS = 0x0c, WIA1 = 0, WIA2, ST1 = 0x10, HXL, TMPS = 0x17, ST2, CNTL2 = 0x31, CNTL3 };
enum { DRDY = 1, DOR = 2, HOFL = 8, SINGLE = 1 };
#define PER_COUNT 0.15 /* microtesla */
#define MAG_MOST 32752
#define MAG_SUM 4912.0           /* microtesla on all three axes together */
#define MAG_BIAS 300.0           /* 2000 counts */
#define MAG_TAKES (7200 * NH_US) /* to measure, typical */
#define MAG_WAIT (100 * NH_US)   /* in power-down before another mode */

typedef struct magnetometer {
    uint8_t mode, status, over, reg;
    bool pointed, reading, rested;
    int16_t data[3];
    nh_time next, rests_from;
} magnetometer;

typedef struct icm20948 {
    serial line;
    uint8_t bank, own[4][128], shown[EXT - DATA], outside[EXT_END - EXT];
    axes accel, gyro;
    magnetometer mag;
    double hertz;
    int16_t temperature;
    bool ready, pulse, told;
    nh_time ready_at, pulse_ends, next, started;
    uint64_t dice;
} icm20948;

/* ------------------------------------------------------------- magnetometer */

static double mag_hertz(uint8_t mode) {
    return mode == 2 ? 10 : mode == 4 ? 20 : mode == 6 ? 50 : mode == 8 ? 100 : 0;
}

static void mag_measure(nh_part *p, magnetometer *m) {
    static const int FIELD[3] = {STIM_FIELD_X, STIM_FIELD_Y, STIM_FIELD_Z};
    static const double SIGN[3] = {1, -1, -1}; /* figure 13 against figure 12 */
    if (m->next > nh_now(p))
        return;
    m->next = m->mode == SINGLE ? NH_NEVER : m->next + motion_period(mag_hertz(m->mode));
    if (m->mode == SINGLE)
        m->mode = 0;
    if (m->status & DRDY || m->reading)
        m->status |= DOR;
    if (m->reading) /* 13.4: what is being read stays until somebody has read ST2 */
        return;
    m->status |= DRDY;
    double sum = 0;
    for (int i = 0; i < 3; i++) {
        double field = SIGN[i] * nh_stimulus(p, FIELD[i]) + MAG_BIAS * nh_stimulus(p, STIM_FIELD_BIAS);
        double counts = field / PER_COUNT;
        sum += fabs(field);
        m->data[i] = (int16_t)(counts > MAG_MOST ? MAG_MOST : counts < -MAG_MOST ? -MAG_MOST : lrint(counts));
    }
    m->over = sum < MAG_SUM ? 0 : HOFL;
}

static uint8_t mag_next(uint8_t reg) {
    return reg == 3 ? ST1 : reg == ST2 ? 0 : reg == CNTL3 ? 0x30 : (uint8_t)(reg + 1);
}

static uint8_t mag_read(magnetometer *m) {
    uint8_t reg = m->reg, byte = 0;
    m->reg = mag_next(reg);
    if (reg == WIA1)
        return 0x48;
    if (reg == WIA2)
        return 0x09;
    if (reg == ST1)
        return m->status;
    if (reg == CNTL2)
        return m->mode;
    if (reg >= HXL && reg < TMPS)
        byte = (uint8_t)((uint16_t)m->data[(reg - HXL) / 2] >> ((reg - HXL) % 2 * 8));
    if (reg >= HXL && reg <= ST2) {
        m->reading = reg != ST2 && mag_hertz(m->mode) > 0;
        m->status = 0;
    }
    return reg == ST2 ? m->over : byte;
}

static void mag_write(nh_part *p, magnetometer *m, uint8_t byte) {
    uint8_t reg = m->reg;
    m->reg = mag_next(reg);
    if (reg == CNTL3 && byte & 1)
        *m = (magnetometer){.reg = m->reg, .pointed = m->pointed, .next = NH_NEVER};
    if (reg == 0x33 || reg == 0x34)
        nh_fault(p, "the program writes a test register of the magnetometer, which its datasheet forbids");
    if (reg != CNTL2)
        return;
    if (byte == 16)
        nh_fault(p, "the program starts the self-test of the magnetometer: this model has none");
    else if (byte && byte != SINGLE && mag_hertz(byte) == 0)
        nh_fault(p, "CNTL2 gets 0x%02x: the magnetometer has no such mode", byte);
    else if (byte && m->mode && byte != m->mode)
        nh_fault(p, "the magnetometer goes from mode %u to mode %u: it has to power down between them", m->mode, byte);
    else if (byte && !m->mode && m->rested && nh_now(p) - m->rests_from < MAG_WAIT)
        nh_fault(p, "the magnetometer gets a mode %.0f us after it has powered down, it needs 100 us",
                 (double)(nh_now(p) - m->rests_from) / NH_US);
    if (m->mode && !byte) {
        m->rests_from = nh_now(p);
        m->rested = true;
    }
    m->mode = byte == SINGLE || mag_hertz(byte) > 0 ? byte : 0;
    /* The same mode again begins anew. */
    m->next = m->mode ? nh_now(p) + MAG_TAKES : NH_NEVER;
}

/* What the first chip does as a master, once for each sample. */
static void master(nh_part *p, icm20948 *b) {
    uint8_t *own = b->own[3], clock = own[I2C_MST_CTRL] & 15, at = 0;
    if (!(b->own[0][USER_CTRL] & I2C_MST_EN))
        return;
    bool fast = clock == 3 || (clock >= 9 && clock <= 13);
    for (int i = 0; i < 5; i++) {
        const uint8_t *slave = own + (i < 4 ? SLV + 4 * i : SLV4_ADDR);
        uint8_t count = i < 4 ? slave[2] & 15 : 1;
        if (!(slave[2] & ENABLED))
            continue;
        if (fast && !b->told) {
            nh_fault(p, "I2C_MST_CLK %u makes more than the 400 kHz that the magnetometer allows: 7 is recommended",
                     clock);
            b->told = true;
        }
        bool answers = (slave[0] & 127) == MAG_ADDRESS;
        if (!answers) {
            if (!b->told)
                nh_fault(p,
                         "the program asks for a sensor at 0x%02x behind AUX_DA: this model has the magnetometer alone",
                         slave[0] & 127);
            b->told = true;
            b->own[0][I2C_MST_STATUS] |= (uint8_t)(1 << i);
        }
        b->mag.reg = slave[1];
        if (!(slave[0] & READS) && answers && count)
            mag_write(p, &b->mag, slave[3]);
        for (int n = 0; slave[0] & READS && n < count && at < sizeof b->outside; n++) {
            uint8_t byte = answers ? mag_read(&b->mag) : 0xff;
            if (i == 4)
                own[SLV4_DI] = byte;
            else
                b->outside[at++] = byte;
        }
        if (i == 4) {
            own[SLV4_CTRL] &= 127;
            b->own[0][I2C_MST_STATUS] |= 64;
        }
    }
}

/* ------------------------------------------------------------------- motion */

static void pins(nh_part *p, icm20948 *b) {
    uint8_t how = b->own[0][INT_PIN_CFG];
    bool on = b->own[0][INT_ENABLE_1] & 1 && (how & INT_LATCH ? b->ready : b->pulse);
    drive_interrupt(p, PIN_INT1, on, !(how & INT_LOW), !(how & INT_OPEN));
}

/* What a burst reads is from one instant. */
static void show(icm20948 *b) {
    for (int i = 0; i < 7; i++) {
        int16_t word = i < 3 ? b->accel.data[i] : i < 6 ? b->gyro.data[i - 3] : b->temperature;
        b->shown[2 * i] = (uint8_t)(word >> 8);
        b->shown[2 * i + 1] = (uint8_t)word;
    }
}

static void go_on(nh_part *p, icm20948 *b) {
    nh_time now = nh_now(p);
    mag_measure(p, &b->mag);
    if (b->pulse_ends <= now) {
        b->pulse_ends = NH_NEVER;
        b->pulse = false;
    }
    if (b->next <= now) {
        b->next += motion_period(b->hertz);
        b->accel.next = b->accel.hertz > 0 ? now : NH_NEVER;
        b->gyro.next = b->gyro.hertz > 0 ? now : NH_NEVER;
        bool fresh = axes_due(p, &b->accel, &b->dice);
        fresh = axes_due(p, &b->gyro, &b->dice) || fresh;
        master(p, b);
        if (fresh) {
            if (!(b->own[0][PWR_MGMT_1] & TEMP_DIS)) /* 21 degrees read 0 */
                b->temperature = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 21) * 333.87);
            b->ready = b->pulse = true;
            b->pulse_ends = now + PULSE;
        }
    }
    pins(p, b);
    nh_wake_at(p, sooner(b->mag.next, sooner(b->pulse_ends, b->next)));
}

static double draws(const icm20948 *b, bool awake) {
    static const double G_ON[8] = {1.15, 1.59, 2.48, 4.26, 7.82, 14.93, 29.15, 57.59};
    static const double A_ON[5] = {0.821, 1.488, 2.377, 4.154, 7.71};
    const uint8_t *own = b->own[2];
    double mag = 11.25e-6 * mag_hertz(b->mag.mode), g = 0, a = 0; /* table 4: 90 uA at 8 Hz */
    if (!awake)
        return 8e-6 + mag;
    /* Tables 17 and 19 are straight lines over the share of the time that a sensor is on; where it is always on
     * they are taken to their ends, and both at once draw what table 4 has for all three. */
    if (b->gyro.hertz > 0) {
        double share = b->hertz * G_ON[own[GYRO_CONFIG_2] & 7] / 1000;
        g = 1.03e-3 + 1.62e-3 * (b->own[0][LP_CONFIG] & GYRO_CYCLE ? fmin(share, 1) : 1);
    }
    if (b->accel.hertz > 0) {
        int averages = own[ACCEL_CONFIG] & 1 ? 1 + (own[ACCEL_CONFIG_2] & 3) : 0;
        double share = b->hertz * A_ON[averages] / 1000;
        a = 6e-6 + 749e-6 * (b->own[0][LP_CONFIG] & ACCEL_CYCLE ? fmin(share, 1) : 1);
    }
    return fmin(fmax(g + a, 8e-6), 3.02e-3) + mag;
}

static void settle(nh_part *p, icm20948 *b) {
    static const double G_BAND[8] = {229.8, 187.6, 154.3, 73.3, 35.9, 17.8, 8.9, 376.5};
    static const double G_CYCLE[8] = {773.5, 469.8, 257.8, 134.8, 68.9, 34.8, 17.5, 8.8};
    static const double A_BAND[8] = {265, 265, 136, 68.8, 34.4, 17, 8.3, 499};
    static const double A_CYCLE[4] = {496.8, 264.8, 136.5, 69.2};
    static const double PER_DEGREE[4] = {131, 65.5, 32.8, 16.4};
    const uint8_t *own = b->own[0], *two = b->own[2];
    axes *a = &b->accel, *g = &b->gyro;
    uint8_t gyro = two[GYRO_CONFIG_1], accel = two[ACCEL_CONFIG];
    bool awake = !(own[PWR_MGMT_1] & SLEEP) && (own[PWR_MGMT_1] & 7) != 7;
    bool a_cycles = own[LP_CONFIG] & ACCEL_CYCLE, g_cycles = own[LP_CONFIG] & GYRO_CYCLE;
    double was = b->hertz, g_was = g->hertz;

    a->hertz = 1125.0 / (1 + ((two[ACCEL_SMPLRT_DIV_1] & 15) << 8 | two[ACCEL_SMPLRT_DIV_1 + 1]));
    g->hertz = 1125.0 / (1 + two[GYRO_SMPLRT_DIV]);
    a->band = a_cycles ? A_CYCLE[two[ACCEL_CONFIG_2] & 3] : A_BAND[accel >> 3 & 7];
    g->band = g_cycles ? G_CYCLE[two[GYRO_CONFIG_2] & 7] : G_BAND[gyro >> 3 & 7];
    if (!(accel & 1)) { /* past the filter */
        a->hertz = a_cycles ? a->hertz : 4500;
        a->band = a_cycles ? 1237.5 : 1248;
    }
    if (!(gyro & 1) && !g_cycles) {
        g->hertz = 9000;
        g->band = 12316;
    }
    if (!awake || (own[PWR_MGMT_2] & 0x38) == 0x38)
        a->hertz = 0;
    if (!awake || (own[PWR_MGMT_2] & 7) == 7)
        g->hertz = 0;
    if ((a_cycles && a->hertz > 562.5) || (g_cycles && g->hertz > 562.5))
        nh_fault(p, "a sensor that is to sleep between its samples gives 562.5 of them a second at most");
    a->per_unit = 16384 >> (accel >> 1 & 3);
    g->per_unit = PER_DEGREE[gyro >> 1 & 3];

    /* 11.1: one beat for all, that of the gyroscope if it runs. */
    bool masters = awake && own[USER_CTRL] & I2C_MST_EN;
    b->hertz = g->hertz > 0   ? g->hertz
               : a->hertz > 0 ? a->hertz
               : masters      ? 1100.0 / (1 << (b->own[3][I2C_MST_ODR_CONFIG] & 15))
                              : 0;
    if (g->hertz > 0 && g_was == 0)
        b->started = nh_now(p) + GYRO_START;
    else if (a->hertz > 0 && was == 0)
        b->started = nh_now(p) + ACCEL_START;
    if (b->hertz == 0)
        b->next = NH_NEVER;
    else if (b->hertz != was || (g->hertz > 0 && g_was == 0))
        b->next = (b->started > nh_now(p) ? b->started : nh_now(p)) + motion_period(b->hertz);
    nh_load(p, PIN_VDD, draws(b, awake));
}

static void reset(nh_part *p, icm20948 *b, nh_time takes) {
    *b = (icm20948){.line = b->line,
                    .mag = b->mag,
                    .dice = b->dice,
                    .ready_at = nh_now(p) + takes,
                    .pulse_ends = NH_NEVER,
                    .next = NH_NEVER};
    b->own[0][WHO_AM_I] = 0xea;
    b->own[0][LP_CONFIG] = 0x40;
    b->own[0][PWR_MGMT_1] = 0x41;
    b->own[2][GYRO_CONFIG_1] = b->own[2][ACCEL_CONFIG] = 1;
    b->own[2][MOD_CTRL_USR] = 3;
    b->accel = (axes){.offset = 0.050, .density = {230e-6, 230e-6, 230e-6}, .next = NH_NEVER};
    b->gyro = (axes){.offset = 5, .density = {0.015, 0.015, 0.015}, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

/* ------------------------------------------------------------------ registers */

/* Bits that turn on what this model does not have. */
static uint8_t lacks(int bank, uint8_t reg) {
    if (bank == 0)
        return reg == USER_CTRL                             ? 0xc0
               : reg == INT_PIN_CFG                         ? 0x0c
               : reg == INT_ENABLE                          ? 0x8f
               : reg == INT_ENABLE_2 || reg == INT_ENABLE_3 ? 0x1f
               : reg == FIFO_EN_1 || reg == FIFO_EN_2       ? 0x1f
                                                            : 0;
    if (bank == 1)
        return 0xff;
    if (bank == 2)
        return reg >= OFFSETS && reg < OFFSETS_END ? 0xff
               : reg == GYRO_CONFIG_2              ? 0x38
               : reg == ACCEL_CONFIG_2             ? 0x1c
               : reg == ACCEL_INTEL_CTRL           ? 0x03
               : reg == FSYNC_CONFIG               ? 0xbf
                                                   : 0;
    if (reg == I2C_MST_DELAY_CTRL)
        return 0x1f;
    return reg == SLV4_CTRL ? 0x60 : reg >= SLV && reg < SLV4_ADDR && (reg - SLV) % 4 == 2 ? 0x70 : 0;
}

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    icm20948 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return 0;
    if (reg == REG_BANK_SEL)
        return (uint8_t)(b->bank << 4);
    if (b->bank)
        return b->own[b->bank][reg];
    if (reg == INT_STATUS_1 || reg == DATA_RDY_STATUS)
        return b->ready;
    if (reg >= DATA && reg < EXT)
        return b->shown[reg - DATA];
    if (reg >= EXT && reg < EXT_END)
        return b->outside[reg - EXT];
    if (reg == FIFO_R_W)
        nh_fault(p, "the program reads the FIFO: this model has none");
    return b->own[0][reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    icm20948 *b = state;
    (void)die;
    if (b->bank)
        return;
    if (reg == INT_STATUS_1)
        b->ready = false;
    if (reg == I2C_MST_STATUS)
        b->own[0][reg] = 0;
    pins(p, b);
}

static bool open_to_low_power(int bank, uint8_t reg) {
    return reg == REG_BANK_SEL ||
           (!bank && (reg == LP_CONFIG || reg == PWR_MGMT_1 || reg == PWR_MGMT_2 || reg == INT_PIN_CFG ||
                      reg == INT_ENABLE || reg == FIFO_R_W || reg == FIFO_CFG));
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    icm20948 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x while the chip starts or resets", reg);
        return;
    }
    if (b->own[0][PWR_MGMT_1] & LP_EN && !open_to_low_power(b->bank, reg)) {
        nh_fault(p, "the program writes register 0x%02x of bank %d while LP_EN is on: that may be lost (14.7)", reg,
                 b->bank);
        return;
    }
    if (reg == REG_BANK_SEL) {
        b->bank = byte >> 4 & 3;
        return;
    }
    if (!b->bank && (reg == WHO_AM_I || (reg >= I2C_MST_STATUS && reg < FIFO_EN_1)))
        return;
    if (!b->bank && reg == PWR_MGMT_1 && byte & DEVICE_RESET) {
        reset(p, b, RESET_TIME);
        go_on(p, b);
        return;
    }
    if (byte & lacks(b->bank, reg))
        nh_fault(p, "the program writes 0x%02x into register 0x%02x of bank %d: this model lacks what that turns on",
                 byte, reg, b->bank);
    /* The bits that reset a part of the chip fall back by themselves. */
    b->own[b->bank][reg] = !b->bank && reg == USER_CTRL ? byte & 0xf0 : byte;
    settle(p, b);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)state, (void)die;
    return reg == FIFO_R_W ? reg : (reg + 1) & 127;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCL_SCLK, PIN_SDA_SDI, PIN_AD0_SDO, 0, 143 * NH_NS};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    icm20948 *b = state;
    if (!on)
        return;
    nh_pull(p, PIN_AUX_CL, NH_HIGH);
    nh_pull(p, PIN_AUX_DA, NH_HIGH);
    b->line = (serial){0};
    b->mag = (magnetometer){.next = NH_NEVER};
    reset(p, b, START_UP);
    go_on(p, b);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    icm20948 *b = state;
    if (pin == PIN_NCS) {
        serial_select(p, &b->line, &WIRES, high);
        show(b);
    }
    if (pin == PIN_SCL_SCLK)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    return serial_word(p, state, &((icm20948 *)state)->line, &WIRES, &REGISTERS, port, in, bits);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    icm20948 *b = state;
    const uint8_t *own = b->own[0];
    if (!nh_level(p, PIN_NCS) || own[USER_CTRL] & I2C_IF_DIS || nh_now(p) < b->ready_at)
        return false;
    if (port == PORT_MAG) {
        b->mag.pointed = read;
        return own[INT_PIN_CFG] & BYPASS_EN && !(own[USER_CTRL] & I2C_MST_EN);
    }
    if (nh_level(p, PIN_AD0_SDO)) {
        nh_fault(p, "AD0 is high: it answers at 0x69 then, and this part is described with 0x68");
        return false;
    }
    serial_i2c_start(&b->line, read);
    show(b);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    icm20948 *b = state;
    if (port != PORT_MAG) {
        serial_i2c_write(p, b, &b->line, 0, &REGISTERS, byte);
    } else if (b->mag.pointed) {
        mag_write(p, &b->mag, byte);
        settle(p, b);
        go_on(p, b);
    } else {
        b->mag.reg = byte;
        b->mag.pointed = true;
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    icm20948 *b = state;
    return port == PORT_MAG ? mag_read(&b->mag) : serial_i2c_read(p, b, &b->line, 0, &REGISTERS);
}

const nh_model icm20948_model = {
    .name = "icm20948",
    .state_size = sizeof(icm20948),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
