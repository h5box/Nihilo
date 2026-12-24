/* Bosch Sensortec BME688, after the datasheet BST-BME688-DS000-01, revision 1.1.
 *
 * The trimming of every piece is its own, and the datasheet prints no example. That of temperature and
 * pressure is here the example of the BMP280, whose formulas are nearly the same, that of humidity and of the hot
 * plate is made up. The model looks for the counts at which the formulas of section 3.6 give what the air is like.
 *
 * The resistance of the layer that feels gases is a stimulus: how it follows from a gas, from the humidity
 * and from the temperature of the plate, the datasheet does not say. Estimates: how long temperature, pressure and
 * humidity take, which are the times of the BME280, 2.4 ms for the resistance, a plate that is within 1 % after 25 ms
 * ("approximately 20-30 ms are necessary") and cannot get hotter than 400 C.
 *
 * Left out: the parallel mode, which is told to who asks for it, SPI, noise, the current that the plate begins with,
 * and that the plate warms the sensor. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#define REGMAP_PAIRS 1
#include "model/regmap/regmap.h"

enum {
    MEAS_STATUS = 0x1d,
    DATA = 0x1f, /* pressure, temperature, humidity, the most significant byte first */
    DATA_END = 0x27,
    GAS = 0x2c,
    RES_HEAT = 0x5a,
    GAS_WAIT = 0x64,
    CTRL_GAS_0 = 0x70,
    CTRL_GAS_1 = 0x71,
    CTRL_HUM = 0x72,
    CTRL_MEAS = 0x74,
    CONFIG = 0x75,
    RESET = 0xe0,
};
enum { NEW_DATA = 0x80, GAS_MEASURING = 0x40, MEASURING = 0x20 }; /* of MEAS_STATUS */
enum { RUN_GAS = 0x20, HEAT_OFF = 0x08, GAS_VALID = 0x20, HEAT_STABLE = 0x10 };
enum { PRESSURE, TEMPERATURE, HUMIDITY };
enum { IDLE, AIR, HEATING, GASES };

#define START_UP (2 * NH_MS)
#define SLEEP_AMPS 0.15e-6
#define MEASURING_AMPS 714e-6
/* Largest values at 320 C: afterwards, and within the first millisecond. */
#define HEATING_AMPS 13e-3
#define SWITCHING_ON_AMPS 18e-3
#define WARM_AFTER (25 * NH_MS)
#define HOTTEST 400.0

typedef struct chip {
    regmap map;
    nh_time started, next, hot_since; /* or NH_NEVER */
    double filtered[2];               /* pressure and temperature, in counts */
    bool filled[2];
    uint8_t phase;
    bool rushing;        /* the first millisecond of the plate */
    bool reading, holds; /* a burst is on the bus, a result waits for its end */
    uint8_t held[DATA_END - DATA], gas[2];
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}

/* --------------------------------------------------------- section 3.6, forwards */

static double byte(nh_part *p, const chip *c, unsigned address) {
    return (int8_t)get(p, c, address);
}
static double word(nh_part *p, const chip *c, unsigned address) {
    return (int16_t)(get(p, c, address) | get(p, c, address + 1) << 8);
}
static double plain(nh_part *p, const chip *c, unsigned address) {
    return get(p, c, address) | get(p, c, address + 1) << 8;
}

static double fine(nh_part *p, const chip *c, double counts) {
    double t1 = plain(p, c, 0xe9), a = counts / 131072 - t1 / 8192;
    return (counts / 16384 - t1 / 1024) * word(p, c, 0x8a) + a * a * byte(p, c, 0x8c) * 16;
}

static double pascals(nh_part *p, const chip *c, double counts, double t_fine) {
    double a = t_fine / 2 - 64000;
    double b = (a * a * byte(p, c, 0x99) / 131072 + a * word(p, c, 0x96) * 2) / 4 + word(p, c, 0x94) * 65536;
    a = (1 + (byte(p, c, 0x92) * a * a / 16384 + word(p, c, 0x90) * a) / 524288 / 32768) * plain(p, c, 0x8e);
    double x = (1048576 - counts - b / 4096) * 6250 / a, k = x / 256;
    double more = word(p, c, 0x9e) * x * x / 2147483648.0 + x * word(p, c, 0x9c) / 32768;
    return x + (more + k * k * k * get(p, c, 0xa0) / 131072 + byte(p, c, 0x98) * 128) / 16;
}

static double percent(nh_part *p, const chip *c, double counts, double celsius) {
    unsigned shared = get(p, c, 0xe2);
    double h1 = get(p, c, 0xe3) << 4 | (shared & 15), h2 = get(p, c, 0xe1) << 4 | shared >> 4;
    double x = counts - (h1 * 16 + byte(p, c, 0xe4) / 2 * celsius);
    x *= h2 / 262144 * (1 + byte(p, c, 0xe5) / 16384 * celsius + byte(p, c, 0xe6) / 1048576 * celsius * celsius);
    return x + (get(p, c, 0xe7) / 16384.0 + byte(p, c, 0xe8) / 2097152 * celsius) * x * x;
}

/* The counts for a value, for one of the three. `t` is what the formula wants of the temperature. */
static double counts_for(nh_part *p, const chip *c, int what, double value, double t) {
    double low = 0, high = what == HUMIDITY ? 65535 : 1048575;
    for (int i = 0; i < 40; i++) {
        double middle = (low + high) / 2;
        /* pressure falls while its counts grow */
        bool more = what == TEMPERATURE ? fine(p, c, middle) < value
                    : what == PRESSURE  ? pascals(p, c, middle, t) > value
                                        : percent(p, c, middle, t) < value;
        if (more)
            low = middle;
        else
            high = middle;
    }
    return low;
}

/* What the plate is told to become: the formula of section 3.6.5 the other way round. */
static double plate(nh_part *p, const chip *c, unsigned code, double ambient) {
    double range = get(p, c, 0x02) >> 4 & 3, correction = byte(p, c, 0x00);
    double ohms = (code / 3.4 + 25) * (4 + range) / 4 * (1 + correction * 0.002);
    double cold = byte(p, c, 0xed) / 16 + 49, slope = word(p, c, 0xeb) / 32768 * 0.0005 + 0.00235;
    return ((ohms - byte(p, c, 0xee) / 1024 * ambient) / cold - 1) / slope;
}

/* ------------------------------------------------------------------------ the chip */

static int oversampling(unsigned bits) {
    return bits == 0 ? 0 : bits > 4 ? 16 : 1 << (bits - 1);
}

static void update(nh_part *p, chip *c) {
    unsigned status = get(p, c, MEAS_STATUS) & NEW_DATA;
    status |= c->phase ? MEASURING : 0;
    status |= c->phase >= HEATING ? GAS_MEASURING : 0;
    regmap_set(p, &c->map, MEAS_STATUS, status | (get(p, c, CTRL_GAS_1) & 15));
    bool heats = c->phase >= HEATING && c->hot_since != NH_NEVER;
    double amps = heats ? (c->rushing ? SWITCHING_ON_AMPS : HEATING_AMPS) : c->phase ? MEASURING_AMPS : SLEEP_AMPS;
    nh_load(p, PIN_VDD, amps);
    nh_time first = c->started < c->next ? c->started : c->next;
    nh_time calm = c->rushing ? c->hot_since + NH_MS : NH_NEVER;
    nh_wake_at(p, calm < first ? calm : first);
}

static void begin(nh_part *p, chip *c) {
    unsigned ctrl = get(p, c, CTRL_MEAS), hum = get(p, c, CTRL_HUM) & 7;
    int t = oversampling(ctrl >> 5), up = oversampling(ctrl >> 2 & 7), h = oversampling(hum);
    double slow = knob(p, STIM_SLOWNESS, 0, 1);
    double ms = 1 + 0.25 * slow + (2 + 0.3 * slow) * (t + up + h) + (0.5 + 0.075 * slow) * ((up != 0) + (h != 0));
    c->phase = AIR;
    c->next = nh_now(p) + (nh_time)(ms * NH_MS);
}

/* What the output registers get from one of the two that pass the filter. */
static unsigned passed(nh_part *p, chip *c, int what, unsigned bits, double counts) {
    int coefficient = 1 << (get(p, c, CONFIG) >> 2 & 7);
    if (!bits)
        return 0x80000;
    if (coefficient == 1) {
        unsigned finer = bits > 5 ? 4 : bits - 1; /* 16 to 20 bits */
        return (unsigned)counts >> (4 - finer) << (4 - finer);
    }
    c->filtered[what] = c->filled[what] ? (c->filtered[what] * (coefficient - 1) + counts) / coefficient : counts;
    c->filled[what] = true;
    return (unsigned)c->filtered[what];
}

static void take_the_air(nh_part *p, chip *c) {
    unsigned ctrl = get(p, c, CTRL_MEAS);
    double off = knob(p, STIM_DEVIATION, -3, 3);
    double celsius = knob(p, STIM_TEMPERATURE, -60, 120);
    double raw = counts_for(p, c, TEMPERATURE, (celsius + off * (celsius < 0 ? 1 : 0.5)) * 5120, 0) + 0.5;
    /* A wrong temperature does not make the others wrong: Bosch trims them together. */
    double t_fine = fine(p, c, (double)(unsigned)raw), seen = t_fine / 5120;
    double up = counts_for(p, c, PRESSURE, knob(p, STIM_PRESSURE, 0, 2000e2) + 60 * off, t_fine) + 0.5;
    double humidity = knob(p, STIM_HUMIDITY, 0, 1) * 100 + 3 * off;
    humidity = humidity < 0 ? 0 : humidity > 100 ? 100 : humidity;
    unsigned uh = get(p, c, CTRL_HUM) & 7 ? (unsigned)(counts_for(p, c, HUMIDITY, humidity, seen) + 0.5) : 0x8000;
    unsigned out[2] = {passed(p, c, PRESSURE, ctrl >> 2 & 7, up), passed(p, c, TEMPERATURE, ctrl >> 5, raw)};
    for (int i = 0; i < 2; i++) {
        c->held[3 * i] = (uint8_t)(out[i] >> 12);
        c->held[3 * i + 1] = (uint8_t)(out[i] >> 4);
        c->held[3 * i + 2] = (uint8_t)(out[i] << 4);
    }
    c->held[6] = (uint8_t)(uh >> 8);
    c->held[7] = (uint8_t)uh;
}

static void take_the_gas(nh_part *p, chip *c) {
    double ohms = knob(p, STIM_GAS, 1500, 90e6);
    int range = 15, counts = 0;
    /* The finest range that has the resistance: the counts fall while it grows. */
    for (; range >= 0; range--) {
        counts = (int)((1e6 * (262144 >> range) / ohms - 4096) / 3 + 512.5);
        if (counts >= 0 && counts < 1024)
            break;
    }
    range = range < 0 ? 0 : range;
    counts = counts < 0 ? 0 : counts > 1023 ? 1023 : counts;
    unsigned index = get(p, c, CTRL_GAS_1) & 15;
    double wants = plate(p, c, get(p, c, RES_HEAT + (index < 10 ? index : 9)), knob(p, STIM_TEMPERATURE, -60, 120));
    bool stable = c->hot_since != NH_NEVER && nh_now(p) - c->hot_since >= WARM_AFTER && wants <= HOTTEST;
    c->gas[0] = (uint8_t)(counts >> 2);
    c->gas[1] = (uint8_t)((counts & 3) << 6 | GAS_VALID | (stable ? HEAT_STABLE : 0) | range);
}

static void show(nh_part *p, chip *c) {
    for (unsigned i = 0; i < sizeof c->held; i++)
        regmap_set(p, &c->map, DATA + i, c->held[i]);
    regmap_set(p, &c->map, GAS, c->gas[0]);
    regmap_set(p, &c->map, GAS + 1, c->gas[1]);
    regmap_set(p, &c->map, MEAS_STATUS, get(p, c, MEAS_STATUS) | NEW_DATA);
    c->holds = false;
}

static void go_on(nh_part *p, chip *c) {
    static const uint8_t TIMES[] = {1, 4, 16, 64};
    unsigned gas = get(p, c, CTRL_GAS_1);
    if (c->phase == AIR) {
        take_the_air(p, c);
        c->gas[0] = c->gas[1] = 0;
        if (gas & RUN_GAS) {
            unsigned index = gas & 15, wait = get(p, c, GAS_WAIT + (index < 10 ? index : 9));
            if (index > 9)
                nh_note(p, "nb_conv is %u, and there are ten steps for the plate, 0 to 9: it takes the last one",
                        index);
            bool heats = !(get(p, c, CTRL_GAS_0) & HEAT_OFF);
            c->hot_since = heats ? nh_now(p) : NH_NEVER;
            c->rushing = heats;
            c->phase = HEATING;
            c->next = nh_now(p) + (nh_time)(wait & 63) * TIMES[wait >> 6] * NH_MS;
            return;
        }
    } else if (c->phase == HEATING) {
        c->phase = GASES;
        c->next = nh_now(p) + 2400 * NH_US;
        return;
    } else {
        take_the_gas(p, c);
    }
    c->phase = IDLE;
    c->next = c->hot_since = NH_NEVER;
    c->rushing = false;
    c->holds = true;
    if (!c->reading)
        show(p, c);
    regmap_set(p, &c->map, CTRL_MEAS, get(p, c, CTRL_MEAS) & ~3u);
}

static void start(nh_part *p, chip *c) {
    regmap_reset(p, &c->map, c->map.pointer);
    c->started = nh_now(p) + START_UP;
    c->next = c->hot_since = NH_NEVER;
    c->phase = IDLE;
    c->rushing = c->holds = c->filled[0] = c->filled[1] = false;
}

/* ----------------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    c->reading = true;
    if ((address >= DATA && address < DATA_END) || address == GAS || address == GAS + 1)
        regmap_set(p, &c->map, MEAS_STATUS, get(p, c, MEAS_STATUS) & ~(unsigned)NEW_DATA);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == RESET && value == 0xb6)
        start(p, c);
    if (address == CONFIG)
        c->filled[0] = c->filled[1] = false;
    if (address >= RES_HEAT - 10 && address <= CTRL_GAS_0 - 2 && c->phase)
        nh_note(p, "register 0x%02x of the plate should not be changed while it measures", address);
    if (address == CTRL_MEAS) {
        if ((value & 3) >= 2)
            nh_fault(p, "CTRL_MEAS asks for the parallel mode, which this model does not have");
        if ((value & 3) == 1 && !c->phase)
            begin(p, c);
    }
    update(p, c);
}

/* ----------------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_SDO))
        nh_fault(p, "SDO is high: it answers at 0x77 then, and this part is described with 0x76");
    if (!nh_level(p, PIN_CSB))
        nh_fault(p, "CSB is low while it starts: it speaks SPI from now on, and this part is described with I2C");
    start(p, c);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->started <= nh_now(p))
        c->started = NH_NEVER;
    if (c->rushing && c->hot_since + NH_MS <= nh_now(p))
        c->rushing = false;
    if (c->next <= nh_now(p))
        go_on(p, c);
    update(p, c);
}

/* A burst has ended: what was measured meanwhile appears. */
static void end_burst(nh_part *p, chip *c) {
    c->reading = false;
    if (c->holds)
        show(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (c->started != NH_NEVER) /* the time to first communication */
        return false;
    end_burst(p, c);
    return regmap_start(p, state, &c->map, read);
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
    end_burst(p, state);
}

const nh_model bme688 = {
    .name = "bme688",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
