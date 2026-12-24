/* TDK InvenSense ICM-42688-P after its datasheet DS-000347, revision 1.2 (April 2020).
 *
 * Not in here: the FIFO, the self-tests, the motion functions (APEX), I3C, SPI with three wires, an
 * external clock, offsets that the user sets, the lag of the filters, the tolerance of the data
 * rate, how offset and gain follow the temperature. What a program would miss of it is reported. */
#include "serial.h"
#include "six.h"

enum {
    DEVICE_CONFIG = 0x11,
    INT_CONFIG = 0x14,
    FIFO_CONFIG = 0x16,
    TEMP_DATA = 0x1d,
    ACCEL_DATA = 0x1f,
    GYRO_DATA = 0x25,
    TMST_FSYNC = 0x2b,
    INT_STATUS = 0x2d,
    FIFO_DATA = 0x30,
    INT_STATUS3 = 0x38,
    INTF_CONFIG0 = 0x4c,
    INTF_CONFIG1 = 0x4d,
    PWR_MGMT0 = 0x4e,
    GYRO_CONFIG0 = 0x4f,
    ACCEL_CONFIG0 = 0x50,
    GYRO_ACCEL_CONFIG0 = 0x52,
    APEX_CONFIG0 = 0x56,
    INT_CONFIG0 = 0x63,
    INT_CONFIG1 = 0x64,
    INT_SOURCE0 = 0x65,
    INT_SOURCE3 = 0x68,
    SELF_TEST_CONFIG = 0x70,
    WHO_AM_I = 0x75,
    BANK_SEL = 0x76
};
enum { DATA_READY = 1 << 3, RESET_DONE = 1 << 4 };
enum { INTF_CONFIG4 = 0x7a, INTF_CONFIG5 = 0x7b, OFFSET_USER = 0x77 }; /* banks 1 and 4 */

#define BOOT NH_MS
#define ACCEL_START (10 * NH_MS)
#define GYRO_START (30 * NH_MS)
#define GYRO_LEAST (45 * NH_MS)
#define QUIET_AFTER_ON (200 * NH_US)

/* {bank, register, value after a reset} where it is not 0. Those that are trimmed for each piece
 * are left at 0. */
static const uint8_t RESET[][3] = {{0, 0x13, 0x05}, {0, 0x30, 0xff}, {0, 0x34, 0x04}, {0, 0x4c, 0x30}, {0, 0x4d, 0x91},
                                   {0, 0x4f, 0x06}, {0, 0x50, 0x06}, {0, 0x51, 0x16}, {0, 0x52, 0x11}, {0, 0x53, 0x0d},
                                   {0, 0x54, 0x23}, {0, 0x56, 0x82}, {0, 0x62, 0x10}, {0, 0x64, 0x10}, {0, 0x65, 0x10},
                                   {0, 0x75, 0x47}, {1, 0x03, 0x80}, {1, 0x0b, 0xa0}, {1, 0x0c, 0x0d}, {1, 0x0d, 0xaa},
                                   {1, 0x0e, 0x80}, {1, 0x13, 0x11}, {1, 0x7a, 0x83}, {1, 0x7c, 0x5f}, {2, 0x03, 0x30},
                                   {2, 0x04, 0x40}, {2, 0x05, 0x62}, {4, 0x40, 0xa2}, {4, 0x41, 0x85}, {4, 0x42, 0x51},
                                   {4, 0x43, 0xa4}, {4, 0x44, 0x8c}, {4, 0x45, 0x5c}, {4, 0x46, 0x45}, {4, 0x47, 0x5b}};

typedef struct icm42688 {
    serial line;
    uint8_t own[5][128];
    axes accel, gyro;
    int16_t temperature;
    uint8_t status;
    uint8_t shown[2]; /* interrupts that each pin is showing */
    bool told;        /* that a pin of an interrupt is not set up */
    nh_time ready_at, quiet_until, gyro_since, pulse_ends;
    uint64_t dice;
} icm42688;

static void pins(nh_part *p, icm42688 *b) {
    uint8_t how = b->own[0][INT_CONFIG];
    drive_interrupt(p, PIN_INT1_INT, b->shown[0], how & 1, how & 2);
    drive_interrupt(p, PIN_INT2_FSYNC_CLKIN, b->shown[1], how & 8, how & 16);
}

static void raise_interrupt(nh_part *p, icm42688 *b, uint8_t cause) {
    const uint8_t *own = b->own[0];
    bool fast = own[INT_CONFIG1] >> 6 & 1;
    b->status |= cause;
    b->shown[0] |= own[INT_SOURCE0] & cause;
    b->shown[1] |= own[INT_SOURCE3] & cause;
    if (cause == DATA_READY && (b->shown[0] || b->shown[1]) && !b->told && own[INT_CONFIG1] & 16) {
        nh_fault(p, "INT_ASYNC_RESET in INT_CONFIG1 is still 1: the pins for interrupts need it at 0");
        b->told = true;
    }
    b->pulse_ends = nh_now(p) + (fast ? 8 : 100) * NH_US;
    pins(p, b);
}

static void go_on(nh_part *p, icm42688 *b) {
    nh_time now = nh_now(p);
    if (b->pulse_ends <= now) {
        /* What is latched stays until somebody asks. */
        for (int i = 0; i < 2; i++)
            if (!(b->own[0][INT_CONFIG] >> (i ? 5 : 2) & 1))
                b->shown[i] = 0;
        b->pulse_ends = NH_NEVER;
        pins(p, b);
    }
    bool a = axes_due(p, &b->accel, &b->dice), g = axes_due(p, &b->gyro, &b->dice);
    if (a || g) {
        if (!(b->own[0][PWR_MGMT0] & 32))
            b->temperature = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 25) * 132.48);
        /* With two rates it is the faster one that tells. */
        if (a && g ? true : a ? b->accel.hertz >= b->gyro.hertz : b->gyro.hertz >= b->accel.hertz)
            raise_interrupt(p, b, DATA_READY);
    }
    nh_wake_at(p, sooner(b->pulse_ends, sooner(b->accel.next, b->gyro.next)));
}

/* A bandwidth out of 14.40; the low-latency settings let pass as much as the rate can carry. */
static double bandwidth(double hertz, int code) {
    static const uint8_t DIVISOR[8] = {2, 4, 5, 8, 10, 16, 20, 40};
    return code == 0 || code > 7 ? hertz / 2 : fmax(400, hertz) / DIVISOR[code];
}

static double rate(int code) {
    static const double RATE[16] = {0,   32000, 16000, 8000, 4000, 2000,  1000,   200,
                                    100, 50,    25,    12.5, 6.25, 3.125, 1.5625, 500};
    return RATE[code];
}

/* Settings or power have changed. */
static void settle(nh_part *p, icm42688 *b, bool woke_accel, bool woke_gyro) {
    const uint8_t *own = b->own[0];
    int accel_mode = own[PWR_MGMT0] & 3, gyro_mode = own[PWR_MGMT0] >> 2 & 3;
    axes *a = &b->accel, *g = &b->gyro;
    int a_code = own[ACCEL_CONFIG0] & 15, g_code = own[GYRO_CONFIG0] & 15;
    double a_was = a->hertz, g_was = g->hertz;
    a->hertz = accel_mode >= 2 ? rate(a_code) : 0;
    g->hertz = gyro_mode == 3 ? rate(g_code) : 0;
    if ((accel_mode >= 2 && !a_code) || (gyro_mode == 3 && (!g_code || (g_code >= 12 && g_code <= 14))))
        nh_fault(p, "the program sets a data rate that the datasheet reserves");
    if ((accel_mode == 3 && a_code >= 12 && a_code <= 14) || (accel_mode == 2 && a_code < 7))
        nh_fault(p, "the accelerometer does not know %g Hz in its %s mode", a->hertz,
                 accel_mode == 3 ? "low-noise" : "low-power");
    if (own[ACCEL_CONFIG0] >> 7)
        nh_fault(p, "the program sets a range of the accelerometer that the datasheet reserves");
    a->per_unit = 2048 << (own[ACCEL_CONFIG0] >> 5 & 3);
    g->per_unit = 16.384 * (1 << (own[GYRO_CONFIG0] >> 5));
    a->band = bandwidth(a->hertz, own[GYRO_ACCEL_CONFIG0] >> 4);
    g->band = bandwidth(g->hertz, own[GYRO_ACCEL_CONFIG0] & 15);
    if (woke_accel || a->hertz != a_was)
        axes_start(p, a, woke_accel ? ACCEL_START : 0);
    if (woke_gyro || g->hertz != g_was)
        axes_start(p, g, woke_gyro ? GYRO_START : 0);
    if (fmax(a->hertz, g->hertz) >= 4000 && (own[INT_SOURCE0] | own[INT_SOURCE3]) & DATA_READY &&
        (own[INT_CONFIG1] & 0x60) != 0x60)
        nh_fault(p, "4 kHz and more need INT_TPULSE_DURATION and INT_TDEASSERT_DISABLE in INT_CONFIG1");
    bool accel_on = accel_mode >= 2, gyro_on = gyro_mode != 0;
    nh_load(p, PIN_VDD, accel_on && gyro_on ? 0.88e-3 : gyro_on ? 0.73e-3 : accel_on ? 0.28e-3 : 7.5e-6);
}

static void reset(nh_part *p, icm42688 *b) {
    serial line = b->line;
    uint64_t dice = b->dice;
    *b = (icm42688){.line = line, .dice = dice, .ready_at = nh_now(p) + BOOT, .pulse_ends = NH_NEVER};
    for (unsigned i = 0; i < sizeof RESET / sizeof *RESET; i++)
        b->own[RESET[i][0]][RESET[i][1]] = RESET[i][2];
    b->accel = (axes){.offset = 0.020, .density = {65e-6, 65e-6, 70e-6}, .next = NH_NEVER};
    b->gyro = (axes){.offset = 0.5, .density = {0.0028, 0.0028, 0.0028}, .gyro = true, .next = NH_NEVER};
    b->temperature = INT16_MIN;
    settle(p, b, false, false);
    raise_interrupt(p, b, RESET_DONE);
}

/* ------------------------------------------------------------------ registers */

/* Where in the words that a sample is made of; -1: not there. */
static int word_at(const icm42688 *b, uint8_t reg) {
    return b->own[0][BANK_SEL] || reg < TEMP_DATA || reg >= TMST_FSYNC ? -1 : reg - TEMP_DATA;
}

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    icm42688 *b = state;
    uint8_t bank = b->own[0][BANK_SEL];
    int at = word_at(b, reg);
    (void)die;
    if (reg == BANK_SEL)
        return bank;
    if (nh_now(p) < b->ready_at)
        return 0;
    if (at >= 0) {
        const axes *a = at < 8 ? &b->accel : &b->gyro;
        int16_t word = at < 2 ? b->temperature : a->valid ? a->data[(at - 2) / 2 % 3] : INT16_MIN;
        bool upper = (at & 1) == !(b->own[0][INTF_CONFIG0] >> 4 & 1);
        return (uint8_t)(upper ? word >> 8 : word);
    }
    if (!bank && reg == INT_STATUS)
        return b->status;
    if (!bank && reg == FIFO_DATA)
        nh_fault(p, "the program reads the FIFO: this model has none");
    return b->own[bank][reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    icm42688 *b = state;
    int at = word_at(b, reg), clear = b->own[0][INT_CONFIG0] >> 4 & 3;
    bool status = !b->own[0][BANK_SEL] && reg == INT_STATUS;
    (void)die;
    if (status)
        b->status = 0;
    if (!(status && clear != 2) && !(at >= 2 && clear >= 2))
        return;
    for (int i = 0; i < 2; i++)
        if (b->own[0][INT_CONFIG] >> (i ? 5 : 2) & 1)
            b->shown[i] = 0;
    pins(p, b);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    icm42688 *b = state;
    uint8_t bank = b->own[0][BANK_SEL], *own = b->own[0], was = b->own[bank][reg];
    nh_time now = nh_now(p);
    (void)die;
    if (now < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x within 1 ms of the start or of a reset", reg);
        return;
    }
    if (now < b->quiet_until)
        nh_fault(p, "the program writes register 0x%02x within 200 us of turning a sensor on", reg);
    if (reg == BANK_SEL) {
        if ((byte & 7) > 4)
            nh_fault(p, "the program chooses bank %d of the registers: there are 0 to 4", byte & 7);
        else
            own[BANK_SEL] = byte & 7;
        return;
    }
    if (bank == 1 && ((reg == INTF_CONFIG4 && !(byte & 2)) || (reg == INTF_CONFIG5 && (byte & 6) == 4)))
        nh_fault(p, "the program asks for SPI with three wires or an external clock: this model has neither");
    if (bank == 4 && reg >= OFFSET_USER && byte)
        nh_fault(p, "the program sets an offset of its own: this model has none");
    if (bank) {
        b->own[bank][reg] = byte;
        return;
    }
    if (reg == DEVICE_CONFIG && byte & 1) {
        reset(p, b);
        go_on(p, b);
        return;
    }
    if (reg == WHO_AM_I || (reg >= TEMP_DATA && reg <= INT_STATUS3))
        return;
    if ((reg == FIFO_CONFIG && byte >> 6) || (reg == APEX_CONFIG0 && byte & 0x78) || (reg == SELF_TEST_CONFIG && byte))
        nh_fault(p, "the program turns on the FIFO, a motion function or a self-test: this model has none of them");
    if (reg == DEVICE_CONFIG && byte & 16)
        nh_fault(p, "the program asks for SPI in mode 1 or 2: this model knows 0 and 3");
    if (reg == INTF_CONFIG1 && ((byte & 3) > 1 || byte & 4))
        nh_fault(p, "the program chooses a clock that this model does not have");
    own[reg] = byte;
    bool woke_accel = false, woke_gyro = false;
    if (reg == PWR_MGMT0) {
        int gyro = byte >> 2 & 3, gyro_was = was >> 2 & 3;
        woke_accel = (byte & 3) >= 2 && (was & 3) < 2;
        woke_gyro = gyro && !gyro_was;
        if (gyro == 2)
            nh_fault(p, "the program sets a mode of the gyroscope that the datasheet reserves");
        if (woke_gyro)
            b->gyro_since = now;
        if (!gyro && gyro_was && now - b->gyro_since < GYRO_LEAST)
            nh_fault(p, "the gyroscope is turned off after %.1f ms: it has to stay on for 45 ms",
                     (double)(now - b->gyro_since) / NH_MS);
        if (woke_accel || woke_gyro)
            b->quiet_until = now + QUIET_AFTER_ON;
    }
    settle(p, b, woke_accel, woke_gyro);
    pins(p, b);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)state, (void)die;
    return reg == FIFO_DATA ? reg : (reg + 1) & 127;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_AP_SCL_AP_SCLK, PIN_AP_SDA_AP_SDIO_AP_SDI, PIN_AP_SDO_AP_AD0, 0, NH_S / 24000000};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    reset(p, state);
    go_on(p, state);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    icm42688 *b = state;
    if (pin == PIN_AP_CS)
        serial_select(p, &b->line, &WIRES, high);
    if (pin == PIN_AP_SCL_AP_SCLK)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    return serial_word(p, state, &((icm42688 *)state)->line, &WIRES, &REGISTERS, port, in, bits);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    icm42688 *b = state;
    (void)port;
    /* 14.34: a driver for SPI turns I2C off. */
    if (!nh_level(p, PIN_AP_CS) || (b->own[0][INTF_CONFIG0] & 3) == 3)
        return false;
    if (nh_level(p, PIN_AP_SDO_AP_AD0)) {
        nh_fault(p, "AP_AD0 is high: it answers at 0x69 then, and this part is described with 0x68");
        return false;
    }
    serial_i2c_start(&b->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((icm42688 *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((icm42688 *)state)->line, 0, &REGISTERS);
}

const nh_model icm42688_model = {
    .name = "icm42688",
    .state_size = sizeof(icm42688),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
