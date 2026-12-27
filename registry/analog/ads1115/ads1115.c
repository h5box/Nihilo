/* TI ADS1115, after SBAS444E.
 *
 * While it converts, the input that is connected loads its source: resistors `in0` to `in3` of the
 * part go from the inputs to ground, 100 Mohm when nothing is connected.
 *
 * Left out: the differential input impedance between two inputs (a single input has both, the
 * differential and the common one, to ground), the noise, which is below one step at 2.048 V, drift
 * with temperature, the nonlinearity of one step, the SMBus alert response and the high-speed mode.
 * The filter is a mean of four looks at the inputs. */
#include "nh_model.h"

#include <math.h>

#include "model/regmap/regmap.h"

enum { CONVERSION, CONFIG, LOW_LIMIT, HIGH_LIMIT };
enum {
    IDLE = 0x8000, /* written as 1: start */
    SINGLE = 0x0100,
    WINDOW = 0x0010,
    ACTIVE_HIGH = 0x0008,
    LATCHING = 0x0004,
    QUEUE = 0x0003,
};
enum { LOOKS = 4, GENERAL_RESET = 0x06 };

#define WAKING (25 * NH_US)
#define READY_PULSE (8 * NH_US)
#define AMPS_ASLEEP 0.5e-6
#define AMPS_AWAKE 150e-6
#define OPEN 100e6

static const int inputs[4] = {PIN_AIN0, PIN_AIN1, PIN_AIN2, PIN_AIN3};
static const int loads[4] = {ELEM_IN0_OHMS, ELEM_IN1_OHMS, ELEM_IN2_OHMS, ELEM_IN3_OHMS};

static const struct range {
    double volts, common, differential;
} RANGES[8] = {{6.144, 10e6, 22e6},   {4.096, 6e6, 15e6},    {2.048, 6e6, 4.9e6},   {1.024, 3e6, 2.4e6},
               {0.512, 100e6, 710e3}, {0.256, 100e6, 710e3}, {0.256, 100e6, 710e3}, {0.256, 100e6, 710e3}};
static const int RATES[8] = {8, 16, 32, 64, 128, 250, 475, 860};

typedef struct chip {
    regmap map;
    nh_time look, silent; /* NH_NEVER: nothing is due */
    double sum;
    uint16_t with; /* the configuration of the conversion under way */
    uint8_t looks; /* so many are done of it */
    uint8_t beyond;
    bool converting, asserted;
} chip;

static unsigned config(nh_part *p, const chip *c) {
    return (unsigned)regmap_get(p, &c->map, CONFIG);
}

/* The two inputs; -1 is ground. */
static void find_inputs(unsigned with, int *plus, int *minus) {
    static const int8_t pairs[8][2] = {{0, 1}, {0, 3}, {1, 3}, {2, 3}, {0, -1}, {1, -1}, {2, -1}, {3, -1}};
    *plus = pairs[with >> 12 & 7][0];
    *minus = pairs[with >> 12 & 7][1];
}

static const struct range *range_of(unsigned with) {
    return &RANGES[with >> 9 & 7];
}

static void connect(nh_part *p, const chip *c, bool on) {
    int plus, minus;
    const struct range *r = range_of(c->with);
    find_inputs(c->with, &plus, &minus);
    double ohms = minus < 0 ? 1 / (1 / r->common + 1 / r->differential) : r->common;
    nh_tune(p, loads[plus], on ? ohms : OPEN);
    if (minus >= 0)
        nh_tune(p, loads[minus], on ? ohms : OPEN);
}

static nh_time step(nh_part *p, const chip *c) {
    double seconds = 1 / (RATES[c->with >> 5 & 7] * (1 + nh_stimulus(p, STIM_TEMPO)));
    return (nh_time)(seconds * 1e12 / LOOKS + 0.5);
}

/* ------------------------------------------------------------ the pin ALERT */

static bool tells_ready(nh_part *p, const chip *c) {
    return regmap_get(p, &c->map, HIGH_LIMIT) & 0x8000 && !(regmap_get(p, &c->map, LOW_LIMIT) & 0x8000);
}

static void show(nh_part *p, const chip *c) {
    unsigned now = config(p, c);
    bool low = c->asserted != !!(now & ACTIVE_HIGH);
    nh_drive(p, PIN_ALERT, (now & QUEUE) != QUEUE && low ? NH_LOW : NH_Z);
}

static void compare(nh_part *p, chip *c, int16_t result) {
    static const uint8_t needed[4] = {1, 2, 4, 255};
    unsigned now = config(p, c);
    int16_t low = (int16_t)regmap_get(p, &c->map, LOW_LIMIT), high = (int16_t)regmap_get(p, &c->map, HIGH_LIMIT);
    if (tells_ready(p, c)) {
        c->asserted = true;
        c->silent = now & SINGLE ? NH_NEVER : nh_now(p) + READY_PULSE;
        return;
    }
    bool window = now & WINDOW, held = !window && c->asserted;
    bool beyond = window ? result > high || result < low : held ? result >= low : result > high;
    c->beyond = !beyond ? 0 : c->beyond < 250 ? c->beyond + 1 : c->beyond;
    if (held || c->asserted)
        c->asserted = beyond || now & LATCHING;
    else
        c->asserted = beyond && c->beyond >= needed[now & QUEUE];
}

/* ------------------------------------------------------------- conversions */

static void ask(nh_part *p, const chip *c) {
    nh_wake_at(p, c->look < c->silent ? c->look : c->silent);
}

static void begin(nh_part *p, chip *c, nh_time before) {
    c->with = (uint16_t)config(p, c);
    c->converting = true;
    c->looks = 0;
    c->sum = 0;
    c->look = nh_now(p) + before + step(p, c) / 2;
    if (c->with & SINGLE)
        regmap_set(p, &c->map, CONFIG, config(p, c) & ~(unsigned)IDLE);
    if (tells_ready(p, c) && c->with & SINGLE)
        c->asserted = false;
    nh_load(p, PIN_VDD, AMPS_AWAKE);
    connect(p, c, true);
}

static void look(nh_part *p, chip *c) {
    int plus, minus;
    find_inputs(c->with, &plus, &minus);
    if (c->looks < LOOKS) {
        c->sum += nh_volts(p, inputs[plus]) - (minus < 0 ? 0 : nh_volts(p, inputs[minus]));
        c->looks++;
        c->look = nh_now(p) + (c->looks < LOOKS ? step(p, c) : step(p, c) / 2);
        return;
    }
    double lsb = range_of(c->with)->volts / 32768, volts = c->sum / LOOKS * (1 + nh_stimulus(p, STIM_GAIN));
    /* The offset is given in steps at 2.048 V. */
    double steps = floor((volts + nh_stimulus(p, STIM_OFFSET) * 62.5e-6) / lsb + 0.5);
    int16_t result = (int16_t)(steps > 32767 ? 32767 : steps < -32768 ? -32768 : steps);
    result = (int16_t)nh_converted_from(p, inputs[plus], result, -32768, 32767);
    regmap_set(p, &c->map, CONVERSION, (uint16_t)result);
    compare(p, c, result);
    connect(p, c, false);
    c->converting = false;
    c->look = NH_NEVER;
    if (config(p, c) & SINGLE) {
        regmap_set(p, &c->map, CONFIG, config(p, c) | IDLE);
        nh_load(p, PIN_VDD, AMPS_ASLEEP);
    } else {
        begin(p, c, 0);
    }
}

/* --------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    if (address != CONVERSION || !(config(p, c) & LATCHING) || tells_ready(p, c))
        return;
    c->asserted = false;
    show(p, c);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CONFIG) {
        bool single = value & SINGLE;
        /* While it converts this has no effect, and a new choice waits for the next conversion. */
        if (!c->converting && (!single || value & IDLE))
            begin(p, c, WAKING);
        if (!single)
            regmap_set(p, &c->map, CONFIG, config(p, c) & ~(unsigned)IDLE);
    }
    show(p, c);
    ask(p, c);
}

/* --------------------------------------------------------------- callbacks */

static void reset(nh_part *p, chip *c) {
    if (c->converting)
        connect(p, c, false);
    regmap_reset(p, &c->map, CONVERSION);
    c->look = c->silent = NH_NEVER;
    c->converting = c->asserted = false;
    c->beyond = 0;
    nh_load(p, PIN_VDD, AMPS_ASLEEP);
    show(p, c);
    ask(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    if (nh_level(p, PIN_ADDR))
        nh_fault(p, "ADDR is high: it answers at 0x49 then, and this part is described with 0x48");
    reset(p, state);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->silent <= nh_now(p)) {
        c->silent = NH_NEVER;
        c->asserted = false;
    }
    if (c->look <= nh_now(p))
        look(p, c);
    show(p, c);
    ask(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return regmap_start(p, state, &((chip *)state)->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return regmap_write(p, state, &((chip *)state)->map, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
}
static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    if (byte == GENERAL_RESET)
        reset(p, state);
    return byte == GENERAL_RESET;
}

const nh_model ads1115 = {
    .name = "ads1115",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
};
