/* Bosch Sensortec BME280, after the datasheet BST-BME280-DS001-23.
 *
 * The trimming of every piece is its own. Here that of temperature and pressure is the
 * example that Bosch prints in the datasheet of the BMP280, whose formulas are the same;
 * that of humidity is made up. The model looks for the count at which the formulas of
 * appendix 8.1 give what the air is like.
 *
 * Left out: SPI, noise, the time in which humidity follows, and that writes to `config`
 * may be ignored in normal mode. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#define REGMAP_PAIRS 1
#include "model/regmap/regmap.h"

enum {
    RESET = 0xe0,
    CTRL_HUM = 0xf2,
    STATUS = 0xf3,
    CTRL_MEAS = 0xf4,
    CONFIG = 0xf5,
    DATA = 0xf7,
    DATA_END = 0xff,
};
enum { RESET_WORD = 0xb6, MEASURING = 0x08, COPYING = 0x01 };
enum { SLEEP = 0, FORCED = 1, NORMAL = 3 };
enum { PRESSURE, TEMPERATURE, HUMIDITY };

#define START_UP (2 * NH_MS)
#define SLEEP_AMPS 0.1e-6
#define STANDBY_AMPS 0.2e-6
/* The mean of table 1, whose largest values these are, while it measures. */
#define MEASURING_AMPS 714e-6

typedef struct chip {
    regmap map;
    nh_time started, done, next; /* end of the start-up, of the measurement, of the pause, or NH_NEVER */
    double filtered[2];          /* pressure and temperature, in counts */
    bool filled[2];
    uint8_t humidity;    /* oversampling that is in effect */
    uint8_t mode, later; /* what runs, and what was asked for in the meantime */
    bool asked;
    bool reading, holds; /* a burst is on the bus, a result waits for its end */
    uint8_t held[DATA_END - DATA];
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}

/* ------------------------------------------------------- appendix 8.1, forwards */

static double word(nh_part *p, const chip *c, unsigned address) {
    return (int16_t)(get(p, c, address) | get(p, c, address + 1) << 8);
}
static double unsigned_word(nh_part *p, const chip *c, unsigned address) {
    return get(p, c, address) | get(p, c, address + 1) << 8;
}

static double fine(nh_part *p, const chip *c, double counts) {
    double t1 = unsigned_word(p, c, 0x88), t2 = word(p, c, 0x8a), t3 = word(p, c, 0x8c);
    double a = counts / 131072 - t1 / 8192;
    return (counts / 16384 - t1 / 1024) * t2 + a * a * t3;
}

static double pascals(nh_part *p, const chip *c, double counts, double t_fine) {
    double d[10];
    d[1] = unsigned_word(p, c, 0x8e);
    for (unsigned i = 2; i < 10; i++)
        d[i] = word(p, c, 0x8c + 2 * i);
    double a = t_fine / 2 - 64000;
    double b = (a * a * d[6] / 32768 + a * d[5] * 2) / 4 + d[4] * 65536;
    a = (1 + (d[3] * a * a / 524288 + d[2] * a) / 524288 / 32768) * d[1];
    double x = (1048576 - counts - b / 4096) * 6250 / a;
    return x + (d[9] * x * x / 2147483648.0 + x * d[8] / 32768 + d[7]) / 16;
}

static double percent(nh_part *p, const chip *c, double counts, double t_fine) {
    double h1 = get(p, c, 0xa1), h2 = word(p, c, 0xe1), h3 = get(p, c, 0xe3), h6 = (int8_t)get(p, c, 0xe7);
    double h4 = (int8_t)get(p, c, 0xe4) * 16 + (int)(get(p, c, 0xe5) & 15);
    double h5 = (int8_t)get(p, c, 0xe6) * 16 + (int)(get(p, c, 0xe5) >> 4);
    double t = t_fine - 76800;
    double x = (counts - (h4 * 64 + h5 / 16384 * t)) * (h2 / 65536 * (1 + h6 / 67108864 * t * (1 + h3 / 67108864 * t)));
    return x * (1 - h1 * x / 524288);
}

/* The counts for a value, for one of the three. */
static double counts_for(nh_part *p, const chip *c, int what, double value, double t_fine) {
    double low = 0, high = what == HUMIDITY ? 65535 : 1048575;
    for (int i = 0; i < 40; i++) {
        double middle = (low + high) / 2;
        /* pressure falls while its counts grow */
        bool more = what == TEMPERATURE ? fine(p, c, middle) < value
                    : what == PRESSURE  ? pascals(p, c, middle, t_fine) > value
                                        : percent(p, c, middle, t_fine) < value;
        if (more)
            low = middle;
        else
            high = middle;
    }
    return low;
}

/* ------------------------------------------------------------------ the chip */

static int oversampling(unsigned bits) {
    return bits == 0 ? 0 : bits > 4 ? 16 : 1 << (bits - 1);
}

static void update(nh_part *p, chip *c) {
    bool measuring = c->done != NH_NEVER;
    regmap_set(p, &c->map, STATUS, (measuring ? MEASURING : 0) | (c->started != NH_NEVER ? COPYING : 0));
    nh_load(p, PIN_VDD, measuring ? MEASURING_AMPS : c->mode == NORMAL ? STANDBY_AMPS : SLEEP_AMPS);
    nh_time first = c->started < c->done ? c->started : c->done;
    nh_wake_at(p, c->next < first ? c->next : first);
}

/* Appendix 9.1. */
static void measure(nh_part *p, chip *c) {
    unsigned ctrl = get(p, c, CTRL_MEAS);
    int t = oversampling(ctrl >> 5), up = oversampling(ctrl >> 2 & 7), h = oversampling(c->humidity);
    double slow = knob(p, STIM_SLOWNESS, 0, 1);
    double ms = 1 + 0.25 * slow + (2 + 0.3 * slow) * (t + up + h) + (0.5 + 0.075 * slow) * ((up != 0) + (h != 0));
    c->done = nh_now(p) + (nh_time)(ms * NH_MS);
    c->next = NH_NEVER;
}

static void set_mode(nh_part *p, chip *c, unsigned mode) {
    mode = mode == 2 ? FORCED : mode;
    c->mode = (uint8_t)mode;
    c->asked = false;
    c->humidity = get(p, c, CTRL_HUM);
    c->next = NH_NEVER;
    if (mode != SLEEP)
        measure(p, c);
}

static void show(nh_part *p, chip *c) {
    for (unsigned i = 0; i < sizeof c->held; i++)
        regmap_set(p, &c->map, DATA + i, c->held[i]);
    c->holds = false;
}

/* What the output registers get from one of the two that pass the filter. */
static unsigned passed(nh_part *p, chip *c, int what, unsigned bits, double counts) {
    static const uint8_t COEFFICIENT[] = {1, 2, 4, 8, 16, 16, 16, 16};
    int coefficient = COEFFICIENT[get(p, c, CONFIG) >> 2 & 7];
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

static void finish(nh_part *p, chip *c) {
    unsigned ctrl = get(p, c, CTRL_MEAS);
    double off = knob(p, STIM_DEVIATION, -3, 3);
    double celsius = knob(p, STIM_TEMPERATURE, -60, 120);
    double error = celsius >= 0 ? 0.5 : celsius >= -20 ? 1.25 : 1.5;
    double t_fine = (celsius + off * error) * 5120;
    double raw = counts_for(p, c, TEMPERATURE, t_fine, 0) + 0.5;
    /* What the sensor of temperature is wrong by does not make the pressure wrong: Bosch
     * trims both together. */
    double t_seen = fine(p, c, (double)(unsigned)raw);
    double pressure = knob(p, STIM_PRESSURE, 0, 2000e2);
    double p_error = pressure > 1100e2 ? 150 : celsius < 0 ? 170 : 100;
    double up = counts_for(p, c, PRESSURE, pressure + off * p_error, t_seen) + 0.5;
    double humidity = knob(p, STIM_HUMIDITY, 0, 1) * 100 + 3 * off;
    humidity = humidity < 0 ? 0 : humidity > 100 ? 100 : humidity;
    unsigned uh = c->humidity ? (unsigned)(counts_for(p, c, HUMIDITY, humidity, t_seen) + 0.5) : 0x8000;

    unsigned out[2] = {passed(p, c, PRESSURE, ctrl >> 2 & 7, up), passed(p, c, TEMPERATURE, ctrl >> 5, raw)};
    for (int i = 0; i < 2; i++) {
        c->held[3 * i] = (uint8_t)(out[i] >> 12);
        c->held[3 * i + 1] = (uint8_t)(out[i] >> 4);
        c->held[3 * i + 2] = (uint8_t)(out[i] << 4);
    }
    c->held[6] = (uint8_t)(uh >> 8);
    c->held[7] = (uint8_t)uh;
    c->holds = true;
    if (!c->reading)
        show(p, c);

    c->done = NH_NEVER;
    if (c->mode == FORCED) {
        c->mode = SLEEP;
        regmap_set(p, &c->map, CTRL_MEAS, ctrl & ~3u);
    }
    if (c->asked) {
        regmap_set(p, &c->map, CTRL_MEAS, (ctrl & ~3u) | c->later);
        set_mode(p, c, c->later);
    } else if (c->mode == NORMAL) {
        static const double STANDBY_MS[] = {0.5, 62.5, 125, 250, 500, 1000, 10, 20};
        double stretch = 1 + 0.25 * knob(p, STIM_SLOWNESS, 0, 1);
        c->next = nh_now(p) + (nh_time)(STANDBY_MS[get(p, c, CONFIG) >> 5] * stretch * NH_MS);
    }
}

static void start(nh_part *p, chip *c) {
    regmap_reset(p, &c->map, c->map.pointer);
    c->started = nh_now(p) + START_UP;
    c->done = c->next = NH_NEVER;
    c->mode = SLEEP;
    c->humidity = 0;
    c->asked = c->holds = c->filled[0] = c->filled[1] = false;
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)p, (void)address, (void)value;
    ((chip *)state)->reading = true;
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == RESET && value == RESET_WORD)
        start(p, c);
    if (address == CONFIG)
        c->filled[0] = c->filled[1] = false;
    if (address == CTRL_MEAS) {
        if (c->done == NH_NEVER) {
            set_mode(p, c, value & 3);
        } else {
            c->later = value & 3;
            c->asked = true;
        }
    }
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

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
    if (c->done <= nh_now(p))
        finish(p, c);
    if (c->next <= nh_now(p))
        measure(p, c);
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

const nh_model bme280 = {
    .name = "bme280",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
