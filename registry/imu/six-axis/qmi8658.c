/* QST QMI8658A after its datasheet 13-52-25, revision A (June 2022).
 *
 * Not in here: the FIFO, the self-tests, the motion functions, the commands of CTRL9, locked data
 * (SyncSample), I3C, SPI with three wires, the lag of the filters, the tolerance of the data rate, how
 * offset and gain follow the temperature. What a program would miss of it is reported.
 *
 * The datasheet contradicts itself in three places. A reset is 0xB0 in 5.9 and 0x0B in 7.4: the first
 * does it here. The revision is 0x7C in table 21 and 0x68 in table 19: the first is told. CTRL1 starts
 * with BE set, "read data Big-Endian", and the table of registers has the lower byte first: so it is
 * here, and clearing BE is reported. */
#include "serial.h"
#include "six.h"

enum { WHO_AM_I, REVISION, CTRL1, CTRL2, CTRL3, CTRL5 = 6, CTRL7 = 8, CTRL8, CTRL9 };
enum { FIFO_CTRL = 0x14, FIFO_DATA = 0x17, STATUSINT = 0x2d, STATUS0, TIMESTAMP = 0x30, TEMP = 0x33 };
enum { DATA = 0x35, DATA_END = 0x41, RESET_DONE = 0x4d, RESET = 0x60 };
enum { ADDR_AI = 64, BE = 32, INT2_EN = 16, INT1_EN = 8, SENSOR_DISABLE = 1 };
enum { ACCEL_ON = 1, GYRO_ON = 2, SNOOZE = 16, DRDY_DIS = 32 };

/* 3.3.1: 200 us and then 15 ms. */
#define START_UP (15200 * NH_US)
#define ACCEL_START (3 * NH_MS)
#define GYRO_START (150 * NH_MS)

typedef struct qmi8658 {
    bool told;
    serial line;
    uint8_t own[128];
    axes accel, gyro;
    int16_t temperature;
    uint8_t fresh;
    uint32_t samples;
    bool pulse;
    nh_time ready_at, pulse_ends;
    uint64_t dice;
} qmi8658;

static void pins(nh_part *p, qmi8658 *b) {
    nh_drive(p, PIN_INT1, b->own[CTRL1] & INT1_EN ? NH_LOW : NH_Z);
    nh_drive(p, PIN_INT2, !(b->own[CTRL1] & INT2_EN) ? NH_Z : b->pulse ? NH_HIGH : NH_LOW);
}

static void go_on(nh_part *p, qmi8658 *b) {
    if (b->pulse_ends <= nh_now(p)) {
        b->pulse_ends = NH_NEVER;
        b->pulse = false;
    }
    bool a = axes_due(p, &b->accel, &b->dice), g = axes_due(p, &b->gyro, &b->dice);
    if (a || g) {
        double fastest = fmax(b->accel.hertz, b->gyro.hertz);
        b->temperature = motion_word(nh_stimulus(p, STIM_TEMPERATURE) * 256);
        b->fresh |= (uint8_t)(a | g << 1);
        if ((a ? b->accel.hertz : b->gyro.hertz) >= fastest || (g && b->gyro.hertz >= fastest))
            b->samples++;
        b->pulse = !(b->own[CTRL7] & DRDY_DIS);
        /* 6.3: how long depends on the rate, and no table says how. Half a period is an estimate. */
        b->pulse_ends = nh_now(p) + motion_period(fastest) / 2;
    }
    pins(p, b);
    nh_wake_at(p, sooner(b->pulse_ends, sooner(b->accel.next, b->gyro.next)));
}

/* Tables 10, 11 and 13: a share of the data rate. */
static double band(double hertz, unsigned filter) {
    static const double SHARE[4] = {0.0266, 0.0363, 0.0539, 0.1337};
    return hertz * (filter & 1 ? SHARE[filter >> 1 & 3] : 0.275);
}

static double accel_rate(nh_part *p, unsigned code, bool with_gyro) {
    static const double SLOW[4] = {128, 21, 11, 3};
    if (code <= 8 && with_gyro)
        return 7174.4 / (1 << code);
    if (code >= 3 && code <= 8)
        return 1000.0 / (1 << (code - 3));
    if (code >= 12 && !with_gyro)
        return SLOW[code - 12];
    nh_fault(p, "CTRL2 asks the accelerometer for a data rate that the datasheet does not allow%s",
             with_gyro ? " beside the gyroscope" : " without the gyroscope");
    return 0;
}

/* Tables 15 to 17, in A, without the filters. */
static double current(unsigned a, unsigned g, bool accel, bool gyro) {
    static const double A[16] = {182e-6, 182e-6, 182e-6, 182e-6, 155e-6, 142e-6, 134e-6, 133e-6,
                                 132e-6, 0,      0,      0,      55e-6,  42e-6,  35e-6,  30e-6};
    static const double G[9] = {908e-6, 861e-6, 748e-6, 689e-6, 659e-6, 656e-6, 654e-6, 653e-6, 651e-6};
    static const double BOTH[9] = {1004e-6, 956e-6, 843e-6, 786e-6, 757e-6, 754e-6, 752e-6, 751e-6, 750e-6};
    if (gyro)
        return accel ? BOTH[g < 9 ? g : 8] : G[g < 9 ? g : 8];
    return accel ? A[a] : a >= 12 ? 8e-6 : 15e-6;
}

static void settle(nh_part *p, qmi8658 *b) {
    const uint8_t *own = b->own;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;
    unsigned a_code = own[CTRL2] & 15, g_code = own[CTRL3] & 15;
    bool off = own[CTRL1] & SENSOR_DISABLE, drives = !off && own[CTRL7] & GYRO_ON;
    bool turns = drives && !(own[CTRL7] & SNOOZE), moves = !off && own[CTRL7] & ACCEL_ON;
    if (turns && g_code > 8)
        nh_fault(p, "CTRL3 asks the gyroscope for a data rate that the datasheet does not have");
    if (moves && own[CTRL2] & 64)
        nh_fault(p, "CTRL2 asks for a range that the datasheet does not have");
    g->hertz = turns && g_code <= 8 ? 7174.4 / (1 << g_code) : 0;
    a->hertz = moves ? accel_rate(p, a_code, drives) : 0;
    a->per_unit = 16384 >> (own[CTRL2] >> 4 & 3);
    g->per_unit = 2048 >> (own[CTRL3] >> 4 & 7);
    static const double NOISE[4] = {125e-6, 180e-6, 285e-6, 700e-6};
    for (int i = 0; i < 3; i++)
        a->density[i] = a_code >= 12 ? NOISE[a_code - 12] : 150e-6;
    a->band = band(a->hertz, own[CTRL5]);
    g->band = band(g->hertz, own[CTRL5] >> 4);
    /* Tables 7 and 8: three periods until the first. */
    if (a->hertz != a_was)
        axes_start(p, a, a->hertz > 0 ? ACCEL_START + 2 * motion_period(a->hertz) : 0);
    if (g->hertz != g_was)
        axes_start(p, g, g->hertz > 0 ? (g_was > 0 ? 0 : GYRO_START) + 2 * motion_period(g->hertz) : 0);
    nh_load(p, PIN_VDD, off ? 6e-6 : current(a_code, g_code, moves, drives));
}

static void reset(nh_part *p, qmi8658 *b) {
    serial line = b->line;
    uint64_t dice = b->dice;
    *b = (qmi8658){.line = line, .dice = dice, .ready_at = nh_now(p) + START_UP, .pulse_ends = NH_NEVER};
    b->own[WHO_AM_I] = 0x05;
    b->own[REVISION] = 0x7c;
    b->own[CTRL1] = BE;
    b->own[RESET_DONE] = 0x80;
    b->accel = (axes){.offset = 0.100, .next = NH_NEVER};
    b->gyro = (axes){.offset = 10, .density = {13e-3, 13e-3, 13e-3}, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

/* ------------------------------------------------------------------ registers */

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    qmi8658 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return 0;
    if (reg == STATUSINT) /* 5.5: bit 0 is INT2 and bit 1 is INT1 */
        return b->pulse && b->own[CTRL1] & INT2_EN;
    if (reg == STATUS0)
        return b->fresh;
    if (reg >= TIMESTAMP && reg < TEMP)
        return (uint8_t)(b->samples >> (8 * (reg - TIMESTAMP)));
    if (reg >= TEMP && reg < DATA_END) {
        int word = (reg - TEMP) / 2;
        const axes *a = word < 4 ? &b->accel : &b->gyro;
        int16_t x = word ? a->data[(word - 1) % 3] : b->temperature;
        return (uint8_t)((reg - TEMP) & 1 ? x >> 8 : x);
    }
    if (reg == FIFO_DATA)
        nh_fault(p, "the program reads the FIFO: this model has none");
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    qmi8658 *b = state;
    (void)die;
    (void)p;
    if (reg >= DATA && reg < DATA_END)
        b->fresh &= (uint8_t) ~(reg < DATA + 6 ? 1 : 2);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    qmi8658 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x while the chip starts or resets", reg);
        return;
    }
    if (reg == RESET && byte == 0xb0) {
        reset(p, b);
        go_on(p, b);
        return;
    }
    if (reg == RESET)
        nh_fault(p, "0x%02x does not reset the chip: 0xb0 does, by the table of the register", byte);
    if (reg < CTRL1 || (reg >= STATUSINT && reg <= RESET))
        return;
    if ((reg == CTRL1 && (byte & 0x82 || !(byte & BE))) || (reg == CTRL2 && byte & 128) ||
        (reg == CTRL3 && byte & 128) || (reg == CTRL7 && byte & 0xcc) || (reg == CTRL8 && byte & 0x3f) ||
        (reg == CTRL9 && byte) || (reg == FIFO_CTRL && byte & 0x83))
        nh_fault(p, "the program writes 0x%02x into register 0x%02x: this model lacks what that turns on", byte, reg);
    b->own[reg] = byte;
    if (reg == CTRL7 && byte & (ACCEL_ON | GYRO_ON))
        b->own[RESET_DONE] = 0; /* 7.4: whatever the chip leaves there then */
    settle(p, b);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)die;
    return ((qmi8658 *)state)->own[CTRL1] & ADDR_AI ? (reg + 1) & 127 : reg;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCL, PIN_SDA, PIN_SDO_SA0, 0, NH_US / 15};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    qmi8658 *b = state;
    if (!on)
        return;
    static const int UP[] = {PIN_SDO_SA0, PIN_SDX, PIN_SCX, PIN_RESV, PIN_CS, PIN_SCL, PIN_SDA};
    for (int i = 0; i < (int)(sizeof UP / sizeof *UP); i++)
        nh_pull(p, UP[i], NH_HIGH);
    b->told = false;
    reset(p, state);
    go_on(p, state);
}

static void look_at_resv(nh_part *p, qmi8658 *b) {
    if (!b->told && !nh_level(p, PIN_RESV)) {
        nh_fault(p, "RESV, pin 10, is low: the datasheet wants it open or on VDDIO");
        b->told = true;
    }
}

static void wake(nh_part *p, void *state) {
    look_at_resv(p, state);
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    qmi8658 *b = state;
    if (pin == PIN_CS)
        serial_select(p, &b->line, &WIRES, high);
    if (pin == PIN_SCL)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    return serial_word(p, state, &((qmi8658 *)state)->line, &WIRES, &REGISTERS, port, in, bits);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    look_at_resv(p, state);
    if (!nh_level(p, PIN_CS))
        return false;
    if (nh_level(p, PIN_SDO_SA0)) {
        nh_fault(p, "SA0 is high or open: it answers at 0x6A then, and this part is described with 0x6B");
        return false;
    }
    serial_i2c_start(&((qmi8658 *)state)->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((qmi8658 *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((qmi8658 *)state)->line, 0, &REGISTERS);
}

const nh_model qmi8658_model = {
    .name = "qmi8658",
    .state_size = sizeof(qmi8658),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
