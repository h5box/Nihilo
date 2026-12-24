/* Sensirion SHT30-DIS, after the datasheet of the SHT3x-DIS, version 7.1.
 *
 * Left out: clock stretching, which is told; the alert with its limits, which stand in an
 * application note, so ALERT stays low; noise; and how slowly it follows the air. */
#include "model/sensirion/sensirion.h"

enum {
    BREAK = 0x3093,
    RESET = 0x30a2,
    HEATER_ON = 0x306d,
    HEATER_OFF = 0x3066,
    FETCH = 0xe000,
    ACCELERATED = 0x2b32,
    GET_STATUS = 0xf32d,
    CLEAR_STATUS = 0x3041,
};
enum { ALERTED = 0x8000, HEATING = 0x2000, HAS_RESET = 0x0010, BAD_COMMAND = 0x0002, BAD_WORD = 0x0001 };

/* Milliseconds of a measurement, typical and longest from 2.4 V on, by repeatability. */
static const double MS[3][2] = {{12.5, 15}, {4.5, 6}, {2.5, 4}};

/* Repeatability in rows, high first. */
static const uint16_t SINGLE[3] = {0x2400, 0x240b, 0x2416}, STRETCHED[3] = {0x2c06, 0x2c0d, 0x2c10};
static const struct {
    uint16_t command[3];
    double period_ms;
} PERIODIC[5] = {
    {{0x2032, 0x2024, 0x202f}, 2000}, {{0x2130, 0x2126, 0x212d}, 1000}, {{0x2236, 0x2220, 0x222b}, 500},
    {{0x2334, 0x2322, 0x2329}, 250},  {{0x2737, 0x2721, 0x272a}, 100},
};

#define IDLE_AMPS 0.2e-6
#define WAITING_AMPS 45e-6
#define MEASURING_AMPS 600e-6

typedef struct chip {
    sensirion bus;
    nh_time busy, done, next; /* end of a pause for the bus and of a measurement, begin of the next */
    double ms;                /* that a measurement takes */
    nh_time period;           /* 0: single shots */
    uint16_t status;
    uint16_t result[2];
    bool has;
    bool held; /* the reset pin is low */
} chip;

static void update(nh_part *p, chip *c) {
    bool heats = c->status & HEATING;
    double volts = nh_volts(p, PIN_VDD);
    /* 3.6 to 33 mW over the range of the supply: as a resistor of 1 kilohm. */
    double heater = heats ? volts / 1000 : 0;
    nh_load(p, PIN_VDD, heater + (c->done != NH_NEVER ? MEASURING_AMPS : c->period ? WAITING_AMPS : IDLE_AMPS));
    nh_time first = c->busy < c->done ? c->busy : c->done;
    nh_wake_at(p, c->next < first ? c->next : first);
}

static void reset(nh_part *p, chip *c, bool strong) {
    double slow = sensirion_knob(p, STIM_SLOWNESS, 0, 1);
    sensirion_clear(&c->bus);
    c->busy = nh_now(p) + (nh_time)((0.5 + (strong ? 0.5 : 1) * slow) * NH_MS);
    c->done = c->next = NH_NEVER;
    c->period = 0;
    c->has = false;
    c->status = ALERTED | HAS_RESET;
}

static void measure(nh_part *p, chip *c) {
    c->done = nh_now(p) + (nh_time)(c->ms * NH_MS);
    c->next = c->period ? nh_now(p) + c->period : NH_NEVER;
}

static void finish(nh_part *p, chip *c) {
    double off = sensirion_knob(p, STIM_DEVIATION, -3, 3);
    double celsius = sensirion_knob(p, STIM_TEMPERATURE, -60, 150) + 0.2 * off;
    double part = sensirion_knob(p, STIM_HUMIDITY, 0, 1) + 0.02 * off;
    if (c->status & HEATING)
        celsius += 3; /* "a few degrees" */
    c->result[0] = (uint16_t)sensirion_celsius(celsius, 65535);
    c->result[1] = (uint16_t)sensirion_ticks(part, 65535);
    c->has = true;
    c->done = NH_NEVER;
    if (c->period)
        return;
    sensirion_clear(&c->bus);
    sensirion_put(&c->bus, c->result[0]);
    sensirion_put(&c->bus, c->result[1]);
}

/* ------------------------------------------------------------------ commands */

/* The row of a command that measures, 0 to 2 for one shot and from 3 on in periods. */
static int row(unsigned command) {
    if (command == ACCELERATED)
        return 3 + 3 * 3; /* 4 Hz, with the high repeatability */
    for (int i = 0; i < 3; i++) {
        if (command == SINGLE[i] || command == STRETCHED[i])
            return i;
        for (int k = 0; k < 5; k++)
            if (command == PERIODIC[k].command[i])
                return 3 + 3 * k + i;
    }
    return -1;
}

static int sensirion_words(nh_part *p, void *state, unsigned command) {
    chip *c = state;
    switch (command) {
    case BREAK:
    case RESET:
    case HEATER_ON:
    case HEATER_OFF:
    case FETCH:
    case GET_STATUS:
    case CLEAR_STATUS:
        return 0;
    }
    if (row(command) >= 0)
        return 0;
    (void)p;
    c->status |= BAD_COMMAND;
    return SENSIRION_NO;
}

static void sensirion_command(nh_part *p, void *state, unsigned command, const uint16_t *word, int words) {
    chip *c = state;
    (void)word, (void)words;
    int how = row(command);
    if (c->period && command != FETCH && command != BREAK)
        nh_note(p, "command 0x%04x while it measures in periods, before which a break is recommended", command);
    if (command != GET_STATUS) /* which tells how the one before went */
        c->status &= (uint16_t)~BAD_COMMAND;
    c->busy = nh_now(p) + 1 * NH_MS; /* until the next command */
    if (how >= 0) {
        if (how < 3 && command == STRETCHED[how])
            nh_fault(p, "command 0x%04x holds the clock, which this model does not do", command);
        c->ms = MS[how % 3][0] + sensirion_knob(p, STIM_SLOWNESS, 0, 1) * (MS[how % 3][1] - MS[how % 3][0]);
        c->period = how < 3 ? 0 : (nh_time)(PERIODIC[how / 3 - 1].period_ms * NH_MS);
        c->has = false;
        sensirion_clear(&c->bus);
        measure(p, c);
    } else if (command == FETCH) {
        sensirion_clear(&c->bus);
        if (c->has && c->period) {
            sensirion_put(&c->bus, c->result[0]);
            sensirion_put(&c->bus, c->result[1]);
        }
        c->has = false;
    } else if (command == BREAK) {
        sensirion_clear(&c->bus);
        c->done = c->next = NH_NEVER;
        c->period = 0;
        c->has = false;
    } else if (command == RESET) {
        reset(p, c, false);
    } else if (command == HEATER_ON) {
        c->status |= HEATING;
    } else if (command == HEATER_OFF) {
        c->status &= (uint16_t)~HEATING;
    } else if (command == GET_STATUS) {
        sensirion_clear(&c->bus);
        sensirion_put(&c->bus, c->status);
    } else if (command == CLEAR_STATUS) {
        c->status &= (uint16_t) ~(ALERTED | HAS_RESET | 0x0c00);
    }
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_ADDR))
        nh_fault(p, "ADDR is high: it answers at 0x45 then, and this part is described with 0x44");
    nh_pull(p, PIN_NRESET, NH_HIGH);
    nh_drive(p, PIN_ALERT, NH_LOW);
    c->held = false;
    reset(p, c, true);
    update(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_NRESET || c->held == !high)
        return;
    c->held = !high;
    reset(p, c, true);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->busy <= nh_now(p))
        c->busy = NH_NEVER;
    if (c->done <= nh_now(p))
        finish(p, c);
    if (c->next <= nh_now(p))
        measure(p, c);
    update(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (c->held || (c->busy != NH_NEVER && !read))
        return false;
    /* A shot is not disturbed: it acknowledges nothing until it is done. */
    if (c->done != NH_NEVER && !c->period)
        return false;
    return sensirion_start(p, state, &c->bus, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return sensirion_write(p, state, &((chip *)state)->bus, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)p, (void)port;
    return sensirion_next(&((chip *)state)->bus);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    sensirion_stop(p, state, &((chip *)state)->bus);
}
static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (byte != 0x06 || c->held || c->busy != NH_NEVER || (c->done != NH_NEVER && !c->period))
        return false;
    reset(p, c, true);
    update(p, c);
    return true;
}

const nh_model sht30 = {
    .name = "sht30",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
};
