/* TDK InvenSense ICM-45686 after its datasheet DS-000489, revision 1.1 (November 2023).
 *
 * Not in here: the FIFO, the self-tests, the motion functions and their memory, the second interface
 * (AUX1), I3C, SPI with three wires, an external clock, offsets that the user sets, the lag of the
 * filters, the tolerance of the data rate, how offset and gain follow the temperature. What a program
 * would miss of it is reported. */
#include "serial.h"
#include "six.h"

enum {
    TEMP_DATA = 0x0c,
    TMST_FSYNC = 0x0e,
    PWR_MGMT0 = 0x10,
    FIFO_COUNT = 0x12,
    FIFO_DATA = 0x14,
    INT1_CONFIG0 = 0x16, /* what raises it, two registers; then how the pin behaves; then what happened */
    ACCEL_CONFIG0 = 0x1b,
    GYRO_CONFIG0 = 0x1c,
    FIFO_CONFIG0 = 0x1d,
    FIFO_CONFIG3 = 0x21,
    RTC_CONFIG = 0x26,
    EDMP_APEX_EN0 = 0x29,
    EDMP_APEX_EN1 = 0x2a,
    INTF_CONFIG1_OVRD = 0x2d,
    IOC_PAD_SCENARIO = 0x2f,
    IOC_PAD_SCENARIO_AUX_OVRD = 0x30,
    INT2_CONFIG0 = 0x56,
    WHO_AM_I = 0x72,
    IREG_ADDR_HIGH = 0x7c,
    IREG_ADDR_LOW = 0x7d,
    IREG_DATA = 0x7e,
    REG_MISC2 = 0x7f
};
enum { HOW = 2, STATUS = 3 }; /* behind INT1_CONFIG0 and INT2_CONFIG0 */
enum { DATA_READY = 1 << 2, RESET_DONE = 1 << 7 };

/* Behind the address of 16 bits. */
enum {
    TOP1 = 0xa200,
    SMC_CONTROL_0 = 0xa258,
    SREG_CTRL = 0xa267,
    PULSE_INT1 = 0xa269,
    PULSE_INT2 = 0xa26a,
    SYS1 = 0xa400,
    GYRO_FILTER = 0xa4ac,
    SYS2 = 0xa500,
    ACCEL_FILTER = 0xa583
};

#define BOOT NH_MS
#define ACCEL_START (10 * NH_MS)
#define GYRO_START (35 * NH_MS)
#define INDIRECT (4 * NH_US)

/* {register, value after a reset} where it is not 0. */
static const uint8_t RESET[][2] = {{0x14, 0x7f}, {0x16, 0x80}, {0x18, 0x04}, {0x1b, 0x06}, {0x1c, 0x06}, {0x20, 0x20},
                                   {0x26, 0x03}, {0x27, 0x01}, {0x2c, 0x9a}, {0x2d, 0x0c}, {0x2e, 0x02}, {0x2f, 0x09},
                                   {0x32, 0x6c}, {0x33, 0x36}, {0x34, 0x06}, {0x56, 0x80}, {0x58, 0x04}, {0x72, 0xe9},
                                   {0x7c, 0xaf}, {0x7d, 0x06}, {0x7e, 0x02}, {0x7f, 0x01}};
static const uint16_t RESET_INDIRECT[][2] = {
    {0xa21a, 0x0f}, {0xa258, 0x60}, {0xa259, 0x04}, {0xa268, 0x23}, {0xa269, 0x01}, {0xa26a, 0x01}, {0xa26b, 0x01},
    {0xa26c, 0x01}, {0xa271, 0x3f}, {0xa272, 0x3f}, {0xa273, 0x3f}, {0xa297, 0x02}, {0xa4a6, 0x1b}, {0xa4a8, 0x02},
    {0xa4aa, 0x0a}, {0xa4ab, 0x09}, {0xa4ac, 0x80}, {0xa57b, 0x14}, {0xa581, 0x02}, {0xa584, 0x03}};

typedef struct icm45686 {
    serial line;
    uint8_t own[128];
    uint8_t top1[256], sys1[256], sys2[256];
    axes accel, gyro;
    int16_t temperature;
    bool shown[2];      /* what each pin is showing */
    bool told, touched; /* that INT2 belongs to AUX1; the address behind the registers has been written */
    nh_time ready_at, indirect_until, pulse_ends[2];
    uint64_t dice;
} icm45686;

static uint8_t *indirect(icm45686 *b, unsigned address) {
    switch (address & 0xff00) {
    case TOP1:
        return b->top1 + (address & 255);
    case SYS1:
        return b->sys1 + (address & 255);
    case SYS2:
        return b->sys2 + (address & 255);
    }
    return 0;
}

static int base(int pin) {
    return pin ? INT2_CONFIG0 : INT1_CONFIG0;
}

/* INT2 is the host's only when AUX1 has been switched off. */
static bool has_int2(const icm45686 *b) {
    return (b->own[IOC_PAD_SCENARIO_AUX_OVRD] & 3) == 2;
}

static void pins(nh_part *p, icm45686 *b) {
    for (int i = 0; i < 2; i++) {
        uint8_t how = b->own[base(i) + HOW];
        if (i && !has_int2(b))
            nh_drive(p, PIN_INT2_FSYNC_CLKIN, NH_Z);
        else
            drive_interrupt(p, i ? PIN_INT2_FSYNC_CLKIN : PIN_INT1_INT, b->shown[i], how & 1, !(how & 4));
    }
}

static void raise_interrupt(nh_part *p, icm45686 *b, uint8_t cause) {
    for (int i = 0; i < 2; i++) {
        if (!(b->own[base(i)] & cause))
            continue;
        b->own[base(i) + STATUS] |= cause;
        b->shown[i] = true;
        if (!(b->own[base(i) + HOW] & 2))
            b->pulse_ends[i] = nh_now(p) + (*indirect(b, i ? PULSE_INT2 : PULSE_INT1) & 7 ? 8 : 100) * NH_US;
        if (i && cause == DATA_READY && !has_int2(b) && !b->told) {
            nh_fault(p, "INT2 belongs to the second interface: write 0x02 to IOC_PAD_SCENARIO_AUX_OVRD first");
            b->told = true;
        }
    }
    pins(p, b);
}

static void go_on(nh_part *p, icm45686 *b) {
    nh_time now = nh_now(p);
    for (int i = 0; i < 2; i++)
        if (b->pulse_ends[i] <= now) {
            b->shown[i] = false;
            b->pulse_ends[i] = NH_NEVER;
            pins(p, b);
        }
    bool a = axes_due(p, &b->accel, &b->dice), g = axes_due(p, &b->gyro, &b->dice);
    if (a || g) {
        if (!(*indirect(b, SMC_CONTROL_0) & 8))
            b->temperature = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 25) * 128);
        /* With two rates it is the faster one that tells. */
        if (a && g ? true : a ? b->accel.hertz >= b->gyro.hertz : b->gyro.hertz >= b->accel.hertz)
            raise_interrupt(p, b, DATA_READY);
    }
    nh_wake_at(p, sooner(sooner(b->pulse_ends[0], b->pulse_ends[1]), sooner(b->accel.next, b->gyro.next)));
}

/* A mode of 2 saves power and knows 400 Hz and less, one of 3 is quiet and knows 12.5 Hz and more. */
static double rate(nh_part *p, const char *what, int mode, int code) {
    if (mode < 2)
        return 0;
    if (code < 3)
        nh_fault(p, "the program sets a data rate of the %s that the datasheet reserves", what);
    double hertz = 6400.0 / (1 << (code < 3 ? 0 : code - 3));
    if (code >= 3 && (mode == 2 ? code < 7 : code > 12))
        nh_fault(p, "the %s does not know %g Hz in its %s mode", what, hertz, mode == 2 ? "low-power" : "low-noise");
    return hertz;
}

static double bandwidth(double hertz, int filter) {
    static const uint8_t DIVISOR[8] = {2, 4, 8, 16, 32, 64, 128, 128};
    return hertz / DIVISOR[filter & 7];
}

/* Settings or power have changed. */
static void settle(nh_part *p, icm45686 *b, bool woke_accel, bool woke_gyro) {
    const uint8_t *own = b->own;
    int accel_mode = own[PWR_MGMT0] & 3, gyro_mode = own[PWR_MGMT0] >> 2 & 3;
    int accel_range = own[ACCEL_CONFIG0] >> 4 & 7, gyro_range = own[GYRO_CONFIG0] >> 4;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;
    a->hertz = rate(p, "accelerometer", accel_mode, own[ACCEL_CONFIG0] & 15);
    g->hertz = rate(p, "gyroscope", gyro_mode, own[GYRO_CONFIG0] & 15);
    if (accel_range > 4 || gyro_range > 8)
        nh_fault(p, "the program sets a range that the datasheet reserves");
    a->per_unit = 1024 << (accel_range > 4 ? 4 : accel_range);
    g->per_unit = 8.192 * (1 << (gyro_range > 8 ? 8 : gyro_range));
    for (int i = 0; i < 3; i++)
        a->density[i] = accel_range == 0 ? 110e-6 : accel_range == 1 ? 80e-6 : 70e-6;
    a->band = bandwidth(a->hertz, *indirect(b, ACCEL_FILTER));
    g->band = bandwidth(g->hertz, *indirect(b, GYRO_FILTER));
    if (woke_accel || a->hertz != a_was)
        axes_start(p, a, woke_accel ? ACCEL_START : 0);
    if (woke_gyro || g->hertz != g_was)
        axes_start(p, g, woke_gyro ? GYRO_START : 0);
    for (int i = 0; i < 2; i++)
        if (fmax(a->hertz, g->hertz) >= 4000 && own[base(i)] & DATA_READY &&
            !(*indirect(b, i ? PULSE_INT2 : PULSE_INT1) & 7))
            nh_fault(p, "4 kHz and more need interrupts of 8 us: INT_PULSE_MIN_ON");
    /* Table 3, at 1600 Hz, and at 50 Hz for the modes that save power. */
    bool quiet = accel_mode == 3 || gyro_mode == 3;
    double amps = accel_mode >= 2 && gyro_mode ? (quiet ? 420e-6 : 220e-6)
                  : gyro_mode                  ? (quiet ? 360e-6 : 210e-6)
                  : accel_mode >= 2            ? (quiet ? 120e-6 : 67e-6)
                                               : 2.2e-6;
    nh_load(p, PIN_VDD, amps);
}

static void reset(nh_part *p, icm45686 *b) {
    serial line = b->line;
    uint64_t dice = b->dice;
    *b = (icm45686){.line = line, .dice = dice, .ready_at = nh_now(p) + BOOT, .pulse_ends = {NH_NEVER, NH_NEVER}};
    for (unsigned i = 0; i < sizeof RESET / sizeof *RESET; i++)
        b->own[RESET[i][0]] = RESET[i][1];
    for (unsigned i = 0; i < sizeof RESET_INDIRECT / sizeof *RESET_INDIRECT; i++)
        *indirect(b, RESET_INDIRECT[i][0]) = (uint8_t)RESET_INDIRECT[i][1];
    b->accel = (axes){.offset = 0.020, .next = NH_NEVER};
    b->gyro = (axes){.offset = 0.4, .density = {0.0038, 0.0038, 0.0038}, .gyro = true, .next = NH_NEVER};
    settle(p, b, false, false);
    raise_interrupt(p, b, RESET_DONE);
}

/* ------------------------------------------------------------------ registers */

static unsigned address(const icm45686 *b) {
    return (unsigned)b->own[IREG_ADDR_HIGH] << 8 | b->own[IREG_ADDR_LOW];
}

static void step(nh_part *p, icm45686 *b) {
    unsigned next = address(b) + 1;
    b->own[IREG_ADDR_HIGH] = (uint8_t)(next >> 8);
    b->own[IREG_ADDR_LOW] = (uint8_t)next;
    b->indirect_until = nh_now(p) + INDIRECT;
}

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    icm45686 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return reg == REG_MISC2 ? 2 : 0;
    if (reg < TMST_FSYNC) {
        const axes *a = reg < 6 ? &b->accel : &b->gyro;
        int16_t word = reg >= TEMP_DATA ? b->temperature : a->data[reg / 2 % 3];
        bool upper = (reg & 1) != (*indirect(b, SREG_CTRL) >> 1 & 1);
        return (uint8_t)(upper ? word >> 8 : word);
    }
    if (reg == FIFO_COUNT || reg == FIFO_COUNT + 1 || reg == FIFO_DATA)
        nh_fault(p, "the program reads the FIFO: this model has none");
    if (reg == IREG_DATA && b->touched) {
        const uint8_t *cell = indirect(b, address(b));
        if (!cell)
            nh_fault(p, "the program reads 0x%04x behind the registers: this model has nothing there", address(b));
        if (nh_now(p) < b->indirect_until)
            nh_fault(p, "IREG_DATA is read within 4 us of the access before");
        return cell ? *cell : 0;
    }
    if (reg == REG_MISC2)
        return nh_now(p) >= b->indirect_until;
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    icm45686 *b = state;
    (void)die;
    for (int i = 0; i < 2; i++) {
        if (reg != base(i) + STATUS && reg != base(i) + STATUS + 1)
            continue;
        b->own[reg] = 0;
        /* What is latched stays until everything that raised it has been asked for. */
        if (b->own[base(i) + HOW] & 2 && !b->own[base(i) + STATUS])
            b->shown[i] = false;
        pins(p, b);
    }
    if (reg == IREG_DATA && b->touched)
        step(p, b);
}

static void write_indirect(nh_part *p, icm45686 *b, uint8_t byte) {
    unsigned at = address(b);
    uint8_t *cell = indirect(b, at);
    if (nh_now(p) < b->indirect_until)
        nh_fault(p, "IREG_DATA is written within 4 us of the access before");
    if (!cell)
        nh_fault(p, "the program writes 0x%04x behind the registers: this model has nothing there", at);
    else {
        /* X, Y and Z, a low and a high byte each */
        bool offset = (at & 0xff00) == SYS1
                          ? (at & 254) == 0x2a || (at & 254) == 0x38 || (at & 254) == 0x46
                          : (at & 0xff00) == SYS2 && ((at & 254) == 0x18 || (at & 254) == 0x20 || (at & 254) == 0x28);
        if (offset && byte)
            nh_fault(p, "the program sets an offset of its own: this model has none");
        *cell = byte;
    }
    step(p, b);
    settle(p, b, false, false);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    icm45686 *b = state;
    uint8_t *own = b->own, was = own[reg];
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x within 1 ms of the start or of a reset", reg);
        return;
    }
    if (reg == REG_MISC2) {
        if (byte & 2) {
            reset(p, b);
            go_on(p, b);
        }
        return;
    }
    if (reg == IREG_ADDR_HIGH || reg == IREG_ADDR_LOW) {
        if (nh_now(p) < b->indirect_until)
            nh_fault(p, "the address for IREG_DATA is written within 4 us of the access before");
        own[reg] = byte;
        b->touched = true;
        return;
    }
    if (reg == IREG_DATA) {
        write_indirect(p, b, byte);
        go_on(p, b);
        return;
    }
    if (reg == WHO_AM_I || reg == IOC_PAD_SCENARIO || reg < PWR_MGMT0 || (reg >= FIFO_COUNT && reg <= FIFO_DATA) ||
        reg == INT1_CONFIG0 + STATUS || reg == INT1_CONFIG0 + STATUS + 1 || reg == INT2_CONFIG0 + STATUS ||
        reg == INT2_CONFIG0 + STATUS + 1)
        return;
    if ((reg == FIFO_CONFIG0 && byte >> 6) || (reg == FIFO_CONFIG3 && byte & 1))
        nh_fault(p, "the program turns on the FIFO: this model has none");
    if ((reg == EDMP_APEX_EN0 && byte) || (reg == EDMP_APEX_EN1 && byte & 0x40))
        nh_fault(p, "the program turns on the motion processor: this model has none");
    if (reg == RTC_CONFIG && byte & 0x20)
        nh_fault(p, "the program asks for an external clock: this model has none");
    if (reg == INTF_CONFIG1_OVRD && ((byte & 12) == 8 || (byte & 3) == 3))
        nh_fault(p, "the program asks for SPI with three wires or in mode 1 or 2: this model has neither");
    for (int i = 0; i < 2; i++)
        if (reg == base(i) + HOW && (byte ^ was) & 3 && (own[base(i)] | own[base(i) + 1]))
            nh_fault(p,
                     "INT%d_CONFIG2 is changed while its interrupts are on: INT%d_CONFIG0 has to be 0 for that, and "
                     "a reset leaves 0x80 there",
                     i + 1, i + 1);
    own[reg] = byte;
    bool woke_accel = false, woke_gyro = false;
    if (reg == PWR_MGMT0) {
        woke_accel = (byte & 3) >= 2 && (was & 3) < 2;
        woke_gyro = byte >> 2 & 3 && !(was >> 2 & 3);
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
    icm45686 *b = state;
    if (pin == PIN_AP_CS)
        serial_select(p, &b->line, &WIRES, high);
    if (pin == PIN_AP_SCL_AP_SCLK)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    return serial_word(p, state, &((icm45686 *)state)->line, &WIRES, &REGISTERS, port, in, bits);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    icm45686 *b = state;
    (void)port;
    if (!nh_level(p, PIN_AP_CS))
        return false;
    if (nh_level(p, PIN_AP_SDO_AP_AD0)) {
        nh_fault(p, "AP_AD0 is high or open: it answers at 0x69 then, and this part is described with 0x68");
        return false;
    }
    serial_i2c_start(&b->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((icm45686 *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((icm45686 *)state)->line, 0, &REGISTERS);
}

const nh_model icm45686_model = {
    .name = "icm45686",
    .state_size = sizeof(icm45686),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
