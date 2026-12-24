/* Bosch BMI270 after its datasheet BST-BMI270-DS000-05, revision 1.3 (November 2020).
 *
 * The chip works only once the program has brought it 8 kB of configuration, which Bosch publishes. The model
 * looks at how that is done and whether all of it came, and cannot know whether it was the right one.
 *
 * Not in here: the FIFO, the features (motion, steps, gestures), the second interface, the self-tests, the user's
 * offsets and gain, its memory, SPI with three wires, the influence of z on the rate about x (GYR_CAS tells 0),
 * the lag of the filters, the tolerance of the data rate, how offset and gain follow the temperature. What a
 * program would miss of it is reported. */
#include "serial.h"
#include "six.h"

enum { CHIP_ID, STATUS = 3, DATA_8 = 0x0c, DATA_END = 0x18, SENSORTIME = 0x18, EVENT = 0x1b, INT_STATUS_1 = 0x1d };
enum { INTERNAL_STATUS = 0x21, TEMPERATURE = 0x22, FIFO_DATA = 0x26, FEATURES = 0x30 };
enum { ACC_CONF = 0x40, ACC_RANGE, GYR_CONF, GYR_RANGE, FIFO_CONFIG_1 = 0x49 };
enum { INT1_IO_CTRL = 0x53, INT2_IO_CTRL, INT_LATCH, INT1_MAP_FEAT, INT2_MAP_FEAT, INT_MAP_DATA };
enum { INIT_CTRL = 0x59, INIT_ADDR_0 = 0x5b, INIT_ADDR_1, INIT_DATA = 0x5e };
enum { PWR_CONF = 0x7c, PWR_CTRL, CMD };
enum { ACC = 0x80, GYR = 0x40, CMD_READY = 0x10, SAVES = 1, FAST = 4, PERFORMS = 0x80 };
enum { GYR_ON = 2, ACC_ON = 4, TEMP_ON = 8, INIT_OK = 1, INIT_ERROR = 2, CONFIG = 8192 };

#define START_UP (2 * NH_MS)     /* table 1 */
#define SLOW_WRITE (450 * NH_US) /* tables 19 and 20, while it saves power */
#define FAST_WRITE (2 * NH_US)   /* and while not */
#define SWITCHES (200 * NH_US)   /* 6.3: from the edge of CSB to SPI */
#define INITIALIZES (20 * NH_MS) /* 4.4: "at most" */
#define ACC_START (2 * NH_MS)    /* tables 2 and 3 */
#define GYR_START (45 * NH_MS)
#define PULSE (NH_S / 6400)
#define TICK_PS 39062500u

typedef struct bmi270 {
    serial line;
    uint8_t own[128], config[CONFIG], filled[CONFIG / 8];
    axes accel, gyro;
    int16_t temperature;
    uint8_t status, fired;
    halves words;
    bool spi, fresh, told, loaded;
    int at; /* where the next byte of the configuration goes */
    nh_time ready_at, spi_from, busy_until, starts_at, pulse_ends, warm_at, born;
    uint64_t dice;
} bmi270;

/* ---------------------------------------------------------------- measurement */

static void pins(nh_part *p, const bmi270 *b) {
    const uint8_t *own = b->own;
    static const int PINS[2] = {PIN_INT1, PIN_INT2};
    for (int i = 0; i < 2; i++) {
        uint8_t how = own[INT1_IO_CTRL + i];
        if (how & 8)
            drive_interrupt(p, PINS[i], b->fired && own[INT_MAP_DATA] >> (4 * i + 2) & 1, how & 2, !(how & 4));
        else
            nh_drive(p, PINS[i], NH_Z);
    }
}

static void go_on(nh_part *p, bmi270 *b) {
    nh_time now = nh_now(p);
    if (b->starts_at <= now) {
        b->starts_at = NH_NEVER;
        int missing = 0;
        for (int i = 0; i < CONFIG; i++)
            missing += !(b->filled[i / 8] >> i % 8 & 1);
        b->loaded = !missing;
        b->own[INTERNAL_STATUS] = missing ? INIT_ERROR : INIT_OK;
        if (missing)
            nh_fault(p, "%d of the %d bytes of the configuration never came: the chip does not start", missing, CONFIG);
    }
    if (b->pulse_ends <= now) {
        b->pulse_ends = NH_NEVER;
        b->fired = 0;
    }
    if (b->warm_at <= now) {
        double kelvin = nh_stimulus(p, STIM_TEMPERATURE) - 23;
        b->temperature = (int16_t)(kelvin >= 64 ? 32767 : kelvin <= -64 ? -32767 : lrint(kelvin * 512));
        b->warm_at = now + (b->own[PWR_CTRL] & GYR_ON ? 10 * NH_MS : 1280 * NH_MS);
    }
    uint8_t fresh = (axes_due(p, &b->accel, &b->dice) ? ACC : 0) | (axes_due(p, &b->gyro, &b->dice) ? GYR : 0);
    if (fresh) {
        b->status |= fresh;
        b->fired |= fresh;
        b->own[INT_STATUS_1] |= fresh;
        b->pulse_ends = b->own[INT_LATCH] & 1 ? NH_NEVER : now + PULSE;
    }
    pins(p, b);
    nh_time next = sooner(sooner(b->pulse_ends, b->starts_at), sooner(b->warm_at, sooner(b->accel.next, b->gyro.next)));
    nh_wake_at(p, next);
}

/* Both sensors keep in step with SENSORTIME (register 0x1a): samples fall on whole periods of it. */
static void begin(nh_part *p, const bmi270 *b, axes *a, nh_time settles) {
    axes_start(p, a, settles);
    if (a->hertz > 0) {
        nh_time period = motion_period(a->hertz);
        a->next = b->born + (a->next - b->born + period - 1) / period * period;
    }
}

/* Tables 7 to 12. The filters of a double and a fourfold rate are taken for those of a half and a quarter of the
 * data rate, and a mean of n samples for the narrower band that it stands for: both are estimates. */
static void settle(nh_part *p, bmi270 *b) {
    static const double ACC_BAND[8] = {5.5, 11, 22, 44, 89, 178, 343, 740};
    static const double GYR_BAND[8] = {11, 20, 39, 77, 152, 300, 557, 751};
    uint8_t *own = b->own;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;
    int odr = own[ACC_CONF] & 15, filter = own[ACC_CONF] >> 4 & 7;
    bool filters = own[ACC_CONF] & PERFORMS, wrong = filters ? odr < 5 || odr > 12 || filter > 3 : odr < 1 || odr > 10;
    a->band = wrong ? 0 : filters ? ACC_BAND[odr - 5] : 740.0 / (1 << filter);
    if (filters && !wrong)
        a->band /= filter == 0 ? 4 : filter == 1 ? 2 : 1;
    a->hertz = wrong || !b->loaded || !(own[PWR_CTRL] & ACC_ON) ? 0 : 0.78125 * (1 << (odr - 1));
    a->per_unit = 16384 >> (own[ACC_RANGE] & 3);
    if (wrong)
        nh_fault(p, "ACC_CONF 0x%02x asks for a rate or a filter that the datasheet reserves", own[ACC_CONF]);

    int rate = own[GYR_CONF] & 15, cut = own[GYR_CONF] >> 4 & 3;
    filters = own[GYR_CONF] & PERFORMS;
    bool bad = rate < 6 || rate > (filters ? 13 : 8) || cut == 3;
    g->band = bad ? 0 : filters ? GYR_BAND[rate - 6] / (cut == 0 ? 4 : cut == 1 ? 2 : 1) : 751.0 / 4;
    g->hertz = bad || !b->loaded || !(own[PWR_CTRL] & GYR_ON) ? 0 : 25.0 * (1 << (rate - 6));
    int range = own[GYR_RANGE] & 7;
    g->per_unit = 16.384 * (1 << (range < 5 ? range : 0));
    if (bad)
        nh_fault(p, "GYR_CONF 0x%02x asks for a rate or a filter that the datasheet reserves", own[GYR_CONF]);
    if (range > 4)
        nh_fault(p, "GYR_RANGE asks for a range that the datasheet does not have");
    own[EVENT] = (uint8_t)((own[EVENT] & 1) | wrong << 2 | bad << 3);

    bool quiet = own[GYR_CONF] & 0x40;
    for (int i = 0; i < 3; i++) {
        a->density[i] = 160e-6;
        g->density[i] = quiet ? 0.007 : 0.010;
    }
    if (a->hertz != a_was)
        begin(p, b, a, a_was > 0 ? 0 : ACC_START);
    if (g->hertz != g_was)
        begin(p, b, g, g_was > 0 ? 0 : own[PWR_CONF] & FAST ? 2 * NH_MS : GYR_START);
    if (g->hertz > 0 || (b->loaded && own[PWR_CTRL] & TEMP_ON)) {
        nh_time first = nh_now(p) + (g->hertz > 0 ? 10 * NH_MS : 1280 * NH_MS);
        b->warm_at = sooner(b->warm_at, first);
    } else {
        b->warm_at = NH_NEVER;
        b->temperature = -32768;
    }
    /* Table 6. Between its two numbers for the slow accelerometer, 4 uA at least and 10 uA at 25 Hz, a line. */
    bool saves = own[PWR_CONF] & SAVES, low = !(own[ACC_CONF] & PERFORMS);
    double idle = saves ? 3.5e-6 : 120e-6, alone = low && saves ? fmin(4e-6 + 0.24e-6 * a->hertz, 210e-6) : 210e-6;
    double turns = !filters && saves ? 420e-6 : quiet ? 900e-6 : 600e-6;
    nh_load(p, PIN_VDD,
            g->hertz > 0   ? turns + (a->hertz > 0 && turns > 500e-6 ? 80e-6 : 0)
            : a->hertz > 0 ? alone
                           : idle);
}

static void reset(nh_part *p, bmi270 *b) {
    serial line = b->line;
    uint64_t dice = b->dice;
    nh_time born = b->born;
    static const uint8_t WAKES_WITH[][2] = {
        {CHIP_ID, 0x24}, {EVENT, 1}, {ACC_CONF, 0xa8}, {ACC_RANGE, 2}, {GYR_CONF, 0xa9}, {0x45, 0x88},
        {0x47, 2},       {0x48, 2},  {0x49, 0x10},     {0x4b, 0x20},   {0x4c, 0x83},     {0x4d, 0x42},
        {0x4e, 0x4c},    {0x4f, 2},  {0x68, 1},        {0x6c, 0xff},   {PWR_CONF, 3},
    };
    *b = (bmi270){.line = line, .dice = dice, .born = born, .ready_at = nh_now(p) + START_UP};
    b->starts_at = b->pulse_ends = b->warm_at = NH_NEVER;
    for (unsigned i = 0; i < sizeof WAKES_WITH / sizeof *WAKES_WITH; i++)
        b->own[WAKES_WITH[i][0]] = WAKES_WITH[i][1];
    b->accel = (axes){.offset = 0.020, .next = NH_NEVER};
    b->gyro = (axes){.offset = 0.5, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

/* ------------------------------------------------------------------ registers */

/* The first byte of a frame: it may come too early after a write. */
static void arrives(nh_part *p, bmi270 *b) {
    if (b->fresh && nh_now(p) < b->busy_until)
        nh_fault(p, "the program comes %.0f us too early after its last write: it takes %s",
                 (double)(b->busy_until - nh_now(p)) / NH_US,
                 b->own[PWR_CONF] & SAVES ? "450 us while the chip saves power"
                                          : "2 us, and 450 us after a change of PWR_CONF");
    b->fresh = false;
}

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    bmi270 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return 0;
    if (b->spi)
        arrives(p, b);
    if (reg == STATUS)
        return b->status | CMD_READY;
    if ((reg >= DATA_8 && reg < DATA_END) || reg == TEMPERATURE || reg == TEMPERATURE + 1) {
        int word = reg >= TEMPERATURE ? 6 : (reg - DATA_8) / 2;
        int16_t x = word == 6 ? b->temperature : (word < 3 ? &b->accel : &b->gyro)->data[word % 3];
        return halves_read(&b->words, word, (uint8_t)(reg & 1 ? x >> 8 : x));
    }
    if (reg >= SENSORTIME && reg < EVENT)
        return (uint8_t)((nh_now(p) - b->born) / TICK_PS >> 8 * (reg - SENSORTIME));
    if (reg == INIT_DATA)
        return b->config[b->at % CONFIG];
    if (reg == FIFO_DATA)
        nh_fault(p, "the program reads the FIFO: this model has none");
    return reg == CMD ? 0 : b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    bmi270 *b = state;
    bool data = reg >= DATA_8 && reg < DATA_END;
    if (nh_now(p) < b->ready_at)
        return;
    if (data || reg == TEMPERATURE || reg == TEMPERATURE + 1)
        halves_taken(&b->words, data ? (reg - DATA_8) / 2 : 6, !(reg & 1), read_register(p, b, die, reg ^ 1));
    if (data)
        b->status &= (uint8_t) ~(reg < DATA_8 + 6 ? ACC : GYR);
    if (reg == INIT_DATA)
        b->at++;
    if (reg == EVENT)
        b->own[EVENT] &= 0xfe;
    if (reg == INT_STATUS_1) {
        b->own[INT_STATUS_1] = 0;
        if (b->own[INT_LATCH] & 1)
            b->fired = 0;
        pins(p, b);
    }
}

/* Bits that turn on what this model lacks, or that the datasheet reserves. */
static uint8_t lacks(uint8_t reg) {
    switch (reg) {
    case ACC_CONF:
    case GYR_CONF:
    case INIT_CTRL:
    case INIT_ADDR_1:
    case INIT_DATA:
    case CMD:
    case 0x44: /* of the second interface, which is off */
    case 0x45: /* and of the FIFO */
    case 0x46:
    case 0x47:
    case 0x48:
    case 0x4b:
    case 0x4c:
    case 0x4d:
    case 0x4e:
    case 0x4f:
    case 0x68:
    case 0x6c: /* the strength of its outputs */
        return 0;
    case ACC_RANGE:
        return 0xfc;
    case GYR_RANGE:
        return 0xf0;
    case FIFO_CONFIG_1:
        return 0xe0;
    case INT1_IO_CTRL:
    case INT2_IO_CTRL:
        return 0xf1;
    case INT_LATCH:
        return 0xfe;
    case INT_MAP_DATA:
        return 0xbb;
    case INIT_ADDR_0:
        return 0xf0;
    case PWR_CONF:
        return 0xf8;
    case PWR_CTRL:
        return 0xf1;
    }
    return 0xff;
}

static void configure(nh_part *p, bmi270 *b, uint8_t reg, uint8_t byte) {
    if (reg == INIT_DATA) {
        if (b->own[PWR_CONF] & SAVES)
            nh_fault(p, "the configuration comes while the chip saves power: PWR_CONF.adv_power_save has to be 0");
        int at = b->at++ % CONFIG;
        b->config[at] = byte;
        b->filled[at / 8] |= (uint8_t)(1 << at % 8);
    } else if (byte == 1) {
        if (b->loaded || b->starts_at != NH_NEVER)
            nh_fault(p, "INIT_CTRL is set for a second time: that is allowed once after a reset");
        b->starts_at = nh_now(p) + INITIALIZES;
    }
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    bmi270 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x while the chip starts: that takes 2 ms", reg);
        return;
    }
    arrives(p, b);
    bool saved = b->own[PWR_CONF] & SAVES;
    if (reg < FEATURES - 1) /* tells, and takes nothing */
        return;
    if (reg == CMD && byte == 0xb6) {
        reset(p, b);
        go_on(p, b);
        return;
    }
    if (byte & lacks(reg) || (reg == CMD && byte && byte != 0xb0))
        nh_fault(p, "the program writes 0x%02x into register 0x%02x: this model lacks what that turns on", byte, reg);
    if (reg == PWR_CTRL && byte && !b->loaded)
        nh_fault(p,
                 "the program turns the sensors on before the chip has its configuration (INTERNAL_STATUS is not 1)");
    b->own[reg] = byte;
    if (reg == INIT_DATA || reg == INIT_CTRL)
        configure(p, b, reg, byte);
    b->busy_until = nh_now(p) + (saved || b->own[PWR_CONF] & SAVES ? SLOW_WRITE : FAST_WRITE);
    if (reg != INIT_DATA) {
        settle(p, b);
        go_on(p, b);
    }
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)state, (void)die;
    return reg == FIFO_DATA || reg == INIT_DATA ? reg : (reg + 1) & 127;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCX, PIN_SDX, PIN_SDO, 1, 100 * NH_NS};

/* ------------------------------------------------------------------ callbacks */

static void begins(nh_part *p, bmi270 *b) {
    b->fresh = true;
    b->at = 2 * (b->own[INIT_ADDR_1] << 4 | (b->own[INIT_ADDR_0] & 15));
    if (!b->told && !(nh_level(p, PIN_ASDX) && nh_level(p, PIN_ASCX))) {
        nh_fault(p, "ASDx or ASCx is low: the datasheet wants them open or on VDDIO");
        b->told = true;
    }
}

static void power(nh_part *p, void *state, bool on) {
    bmi270 *b = state;
    if (!on)
        return;
    nh_pull(p, PIN_CSB, NH_HIGH);
    nh_pull(p, PIN_ASDX, NH_HIGH);
    nh_pull(p, PIN_ASCX, NH_HIGH);
    b->born = nh_now(p);
    b->line = (serial){0};
    reset(p, b);
    go_on(p, b);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    bmi270 *b = state;
    if (pin == PIN_CSB) {
        if (b->spi && !high && nh_now(p) < b->spi_from)
            nh_fault(p, "CSB falls %.0f us after the edge that chose SPI: the chip takes 200 us to change",
                     200 - (double)(b->spi_from - nh_now(p)) / NH_US);
        /* It starts with I2C and changes at the first rising edge, until a reset. */
        if (!b->spi && high && b->line.selected && nh_now(p) >= b->ready_at) {
            b->spi = true;
            b->spi_from = nh_now(p) + SWITCHES;
            b->line = (serial){0};
        } else if (b->spi) {
            serial_select(p, &b->line, &WIRES, high);
        }
        b->line.selected = !high;
        if (!high)
            begins(p, b);
    }
    if (pin == PIN_SCX && b->spi)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    bmi270 *b = state;
    return b->spi ? serial_word(p, b, &b->line, &WIRES, &REGISTERS, port, in, bits) : 1;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    bmi270 *b = state;
    (void)port;
    if (b->spi || !nh_level(p, PIN_CSB) || nh_now(p) < b->ready_at)
        return false;
    if (nh_level(p, PIN_SDO)) {
        nh_fault(p, "SDO is high: it answers at 0x69 then, and this part is described with 0x68");
        return false;
    }
    begins(p, b);
    serial_i2c_start(&b->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((bmi270 *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((bmi270 *)state)->line, 0, &REGISTERS);
}

const nh_model bmi270_model = {
    .name = "bmi270",
    .state_size = sizeof(bmi270),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
