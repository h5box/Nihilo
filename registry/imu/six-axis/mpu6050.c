/* InvenSense MPU-6050 after its product specification PS-MPU-6000A-00, revision 3.4 (August 2013),
 * and its register map RM-MPU-6000A-00, revision 4.0 (March 2012).
 *
 * Not in here: the FIFO, the self-tests, the detection of motion, the motion processor, the sensors
 * behind AUX_DA and AUX_CL, FSYNC, a clock from outside, the lag of the filters, the tolerance of the
 * clock, how offset and gain follow the temperature. What a program would miss of it is reported. */
#include "serial.h"
#include "six.h"

enum { SMPLRT_DIV = 0x19, CONFIG, GYRO_CONFIG, ACCEL_CONFIG, MOT_THR = 0x1f, FIFO_EN = 0x23, I2C_MST_CTRL };
enum { INT_PIN_CFG = 0x37, INT_ENABLE, INT_STATUS = 0x3a, DATA, DATA_END = 0x49, EXT_END = 0x61 };
enum { SIGNAL_PATH_RESET = 0x68, USER_CTRL = 0x6a, PWR_MGMT_1, PWR_MGMT_2, FIFO_R_W = 0x74, WHO_AM_I };
enum { INT_LEVEL = 128, INT_OPEN = 64, LATCH_INT_EN = 32, INT_RD_CLEAR = 16 };
enum { DEVICE_RESET = 128, SLEEP = 64, CYCLE = 32, TEMP_DIS = 8 };

/* Neither document says how long it takes to start or to reset: estimates that leave a program room. */
#define START_UP (30 * NH_MS)
#define RESET_TIME (1 * NH_MS)
#define GYRO_START (30 * NH_MS)
#define PULSE (50 * NH_US)

typedef struct mpu6050 {
    serial line;
    uint8_t own[128], shown[DATA_END - DATA];
    axes accel, gyro;
    int16_t temperature;
    bool ready, pulse;
    nh_time ready_at, pulse_ends;
    uint64_t dice;
} mpu6050;

static void pins(nh_part *p, mpu6050 *b) {
    uint8_t how = b->own[INT_PIN_CFG];
    drive_interrupt(p, PIN_INT, how & LATCH_INT_EN ? b->ready : b->pulse, !(how & INT_LEVEL), !(how & INT_OPEN));
}

/* 4.18: what a burst reads is from one instant, as the registers stand still while it goes on. */
static void show(mpu6050 *b) {
    for (int i = 0; i < 7; i++) {
        int16_t word = i < 3 ? b->accel.data[i] : i == 3 ? b->temperature : b->gyro.data[i - 4];
        b->shown[2 * i] = (uint8_t)(word >> 8);
        b->shown[2 * i + 1] = (uint8_t)word;
    }
}

static void go_on(nh_part *p, mpu6050 *b) {
    if (b->pulse_ends <= nh_now(p)) {
        b->pulse_ends = NH_NEVER;
        b->pulse = false;
    }
    axes was[2] = {b->accel, b->gyro};
    bool a = axes_due(p, &b->accel, &b->dice), g = axes_due(p, &b->gyro, &b->dice);
    for (int i = 0; i < 3; i++) { /* an axis on standby: its register stays, which is an estimate */
        if (b->own[PWR_MGMT_2] >> (5 - i) & 1)
            b->accel.data[i] = was[0].data[i];
        if (b->own[PWR_MGMT_2] >> (2 - i) & 1)
            b->gyro.data[i] = was[1].data[i];
    }
    if (a || g) {
        if (!(b->own[PWR_MGMT_1] & TEMP_DIS))
            b->temperature = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 36.53) * 340);
        if (b->own[INT_ENABLE] & 1) {
            b->ready = b->pulse = true;
            b->pulse_ends = nh_now(p) + PULSE;
        }
    }
    pins(p, b);
    nh_wake_at(p, sooner(b->pulse_ends, sooner(b->accel.next, b->gyro.next)));
}

static void settle(nh_part *p, mpu6050 *b) {
    static const double A_BAND[8] = {260, 184, 94, 44, 21, 10, 5, 260}, G_BAND[8] = {256, 188, 98, 42, 20, 10, 5, 256};
    static const double WAKE[4] = {1.25, 5, 20, 40}, WAKE_DRAWS[4] = {10e-6, 20e-6, 70e-6, 140e-6};
    const uint8_t *own = b->own;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;
    unsigned filter = own[CONFIG] & 7, clock = own[PWR_MGMT_1] & 7;
    double rate = (filter % 7 ? 1000.0 : 8000.0) / (1 + own[SMPLRT_DIV]);
    bool awake = !(own[PWR_MGMT_1] & SLEEP) && clock < 4, cycles = awake && own[PWR_MGMT_1] & CYCLE;
    bool moves = awake && (own[PWR_MGMT_2] >> 3 & 7) != 7, turns = awake && !cycles && (own[PWR_MGMT_2] & 7) != 7;
    if (filter == 7)
        nh_fault(p, "the filter that CONFIG asks for is reserved");
    if (clock >= 4)
        nh_fault(p, "PWR_MGMT_1 asks for clock %u: this model has the four that come from the chip itself", clock);
    if (cycles && (own[PWR_MGMT_2] & 7) != 7)
        nh_fault(p, "CYCLE is for the accelerometer alone: PWR_MGMT_2 has to put the gyroscope on standby");
    a->hertz = !moves ? 0 : cycles ? WAKE[own[PWR_MGMT_2] >> 6] : rate;
    g->hertz = turns ? rate : 0;
    a->per_unit = 16384 >> (own[ACCEL_CONFIG] >> 3 & 3);
    static const double PER_DEGREE[4] = {131, 65.5, 32.8, 16.4};
    g->per_unit = PER_DEGREE[own[GYRO_CONFIG] >> 3 & 3];
    a->band = A_BAND[filter];
    g->band = G_BAND[filter];
    if (a->hertz != a_was)
        axes_start(p, a, 0);
    if (g->hertz != g_was)
        axes_start(p, g, g_was > 0 ? 0 : GYRO_START);
    nh_load(p, PIN_VDD,
            turns    ? (moves ? 3.8e-3 : 3.6e-3)
            : cycles ? WAKE_DRAWS[own[PWR_MGMT_2] >> 6]
            : moves  ? 500e-6
                     : 5e-6);
}

static void reset(nh_part *p, mpu6050 *b, nh_time takes) {
    serial line = b->line;
    uint64_t dice = b->dice;
    *b = (mpu6050){.line = line, .dice = dice, .ready_at = nh_now(p) + takes, .pulse_ends = NH_NEVER};
    b->own[PWR_MGMT_1] = SLEEP;
    b->own[WHO_AM_I] = 0x68;
    b->accel = (axes){.offset = 0.050, .density = {400e-6, 400e-6, 400e-6}, .next = NH_NEVER};
    b->gyro = (axes){.offset = 20, .density = {5e-3, 5e-3, 5e-3}, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

/* ------------------------------------------------------------------ registers */

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    mpu6050 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return reg == PWR_MGMT_1 ? DEVICE_RESET | SLEEP : 0;
    if (reg == INT_STATUS)
        return b->ready;
    if (reg >= DATA && reg < DATA_END)
        return b->shown[reg - DATA];
    if (reg == FIFO_R_W)
        nh_fault(p, "the program reads the FIFO: this model has none");
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    mpu6050 *b = state;
    (void)die;
    if (reg == INT_STATUS || b->own[INT_PIN_CFG] & INT_RD_CLEAR)
        b->ready = false;
    pins(p, b);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    mpu6050 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x while the chip starts or resets", reg);
        return;
    }
    if ((reg >= INT_STATUS && reg < EXT_END) || reg == WHO_AM_I)
        return;
    if (reg == PWR_MGMT_1 && byte & DEVICE_RESET) {
        reset(p, b, RESET_TIME);
        go_on(p, b);
        return;
    }
    if ((reg == CONFIG && byte & 0x38) || ((reg == GYRO_CONFIG || reg == ACCEL_CONFIG) && byte >> 5) ||
        (reg == FIFO_EN && byte) || (reg == INT_PIN_CFG && byte & 6) || (reg == INT_ENABLE && byte & 0x58) ||
        (reg == USER_CTRL && byte & 0x70))
        nh_fault(p, "the program writes 0x%02x into register 0x%02x: this model lacks what that turns on", byte, reg);
    if (reg == USER_CTRL && byte & 1) {
        for (int i = 0; i < 3; i++)
            b->accel.data[i] = b->gyro.data[i] = 0;
        b->temperature = 0;
    }
    /* What resets a part of the chip falls back by itself. */
    b->own[reg] = reg == SIGNAL_PATH_RESET ? 0 : reg == USER_CTRL ? byte & 0xf8 : byte;
    settle(p, b);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)state;
    (void)die;
    return reg == FIFO_R_W ? reg : (reg + 1) & 127;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    reset(p, state, START_UP);
    go_on(p, state);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    mpu6050 *b = state;
    (void)port;
    if (nh_level(p, PIN_AD0)) {
        nh_fault(p, "AD0 is high: it answers at 0x69 then, and this part is described with 0x68");
        return false;
    }
    serial_i2c_start(&b->line, read);
    show(b);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((mpu6050 *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((mpu6050 *)state)->line, 0, &REGISTERS);
}

const nh_model mpu6050_model = {
    .name = "mpu6050",
    .state_size = sizeof(mpu6050),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
