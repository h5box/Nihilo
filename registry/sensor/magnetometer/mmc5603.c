/* MEMSIC MMC5603NJ after its datasheet, revision B of 12 July 2018.
 *
 * Not in here: I3C, the self-test, measurements of single axes, a set once in many measurements.
 * The bits of the status stand where the table on page 8 has them; the example on page 12 has
 * another place for "measured". */
#include "field.h"

enum { TOUT = 0x09, STATUS = 0x18, ODR = 0x1a, CONTROL0 = 0x1b, CONTROL1 = 0x1c, CONTROL2 = 0x1d, PRODUCT = 0x39 };
enum { TEMPERATURE = 0x80, MEASURED = 0x40, LOADED = 0x10 };

#define STARTS (5 * NH_MS)
#define RESTARTS (20 * NH_MS)
#define UPSETS 3200 /* microtesla: more turns the films over */

typedef struct mmc5603 {
    uint8_t own[0x40];
    pointer at;
    nh_time ready, done, warm, next; /* a measurement, one of temperature, the next in a row */
    nh_time every;
    bool turned; /* the films lie the other way: it shows the field reversed */
    bool told;
    uint64_t dice;
} mmc5603;

static nh_time least(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* With a set and a reset it measures once each way. The datasheet does not say how long one of those takes, but
 * its highest rate with them is half of what the time of one measurement allows: 75 Hz for 6.6 ms. */
static nh_time takes(const mmc5603 *m, bool sets) {
    static const nh_time TIMES[4] = {6600 * NH_US, 3500 * NH_US, 2000 * NH_US, 1200 * NH_US};
    return TIMES[m->own[CONTROL1] & 3] * (sets ? 2 : 1);
}

static void restart(nh_part *p, mmc5603 *m, nh_time after) {
    memset(m->own, 0, sizeof m->own);
    m->own[PRODUCT] = 0x10;
    m->own[STATUS] = LOADED;
    m->ready = nh_now(p) + after;
    m->done = m->warm = m->next = NH_NEVER;
    m->every = 0;
    nh_load(p, PIN_VDD, 1e-6);
}

static void measure(nh_part *p, mmc5603 *m) {
    bool sets = m->own[CONTROL0] & 0x20;
    for (int i = 0; i < 3; i++)
        if (fabs(nh_stimulus(p, FIELD[i])) > UPSETS)
            m->turned = true;
    if (sets)
        m->turned = false;
    for (int i = 0; i < 3; i++) {
        /* Setting it both ways for each measurement takes its own error away. */
        double rest = sets ? 0 : 100 * nh_stimulus(p, STIM_BIAS);
        double seen = nh_stimulus(p, FIELD[i]) * (m->turned ? -1 : 1) + rest;
        seen += nh_stimulus(p, STIM_NOISE) * 0.2 * field_noise(&m->dice);
        uint32_t count = (uint32_t)field_word(seen * 163.84 + 524288, 0, 0xfffff);
        m->own[2 * i] = (uint8_t)(count >> 12);
        m->own[2 * i + 1] = (uint8_t)(count >> 4);
        m->own[6 + i] = (uint8_t)(count << 4);
    }
    m->own[STATUS] |= MEASURED;
}

static void go_on(nh_part *p, mmc5603 *m) {
    nh_time now = nh_now(p);
    if (now >= m->done) {
        measure(p, m);
        m->done = NH_NEVER;
    }
    if (now >= m->warm) {
        m->own[TOUT] = (uint8_t)field_word((nh_stimulus(p, STIM_TEMPERATURE) + 75) / 0.8, 0, 255);
        m->own[STATUS] |= TEMPERATURE;
        m->warm = NH_NEVER;
    }
    if (now >= m->next) {
        /* at 150 and 255 Hz the double time is a little more than what the datasheet allows between two */
        m->done = now + least(takes(m, m->own[CONTROL0] & 0x20), m->every);
        m->next += m->every;
    }
    nh_wake_at(p, least(least(m->done, m->warm), m->next));
}

static void order(nh_part *p, mmc5603 *m, uint8_t byte) {
    nh_time now = nh_now(p);
    if (byte & 0x44)
        nh_note(p, "0x%02x in control register 0: the self-test is not in this model", byte);
    if (byte & 0x08)
        m->turned = false;
    if (byte & 0x10)
        m->turned = true;
    if (byte & 1)
        m->done = now + takes(m, byte & 0x20);
    if (byte & 2)
        m->warm = now + takes(m, false);
    if (byte & 0x80 && m->own[ODR]) {
        static const int MOST[2][4] = {{150, 255, 255, 255}, {75, 150, 255, 255}};
        int most = MOST[byte >> 5 & 1][m->own[CONTROL1] & 3], hertz = m->own[ODR];
        if (hertz == 255 && m->own[CONTROL2] & 0x80 && (m->own[CONTROL1] & 3) == 3)
            hertz = 1000;
        else if (hertz > most)
            nh_fault(p, "%d measurements a second are too many for this bandwidth: at most %d", hertz, most);
        m->every = NH_S / hertz;
    }
    m->own[CONTROL0] = byte & 0x20;
}

static void power(nh_part *p, void *state, bool on) {
    mmc5603 *m = state;
    if (!on)
        return;
    m->turned = false;
    restart(p, m, STARTS);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    mmc5603 *m = state;
    (void)port;
    if (nh_now(p) < m->ready) {
        nh_fault(p, "it is spoken to before it has started, 5 ms after its supply or 20 ms after a reset");
        return false;
    }
    m->at.set = read;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    mmc5603 *m = state;
    (void)port;
    if (!m->at.set) {
        m->at = (pointer){.reg = byte, .set = true};
        return true;
    }
    uint8_t reg = m->at.reg++;
    switch (reg) {
    case CONTROL0:
        order(p, m, byte);
        break;
    case CONTROL1:
        if (byte & 0x80) {
            restart(p, m, RESTARTS);
            break;
        }
        if (byte & 0x7c)
            nh_note(p, "0x%02x in control register 1: single axes and the self-test are not in this model", byte);
        m->own[reg] = byte;
        break;
    case CONTROL2:
        m->own[reg] = byte;
        m->next = byte & 0x10 && m->every ? nh_now(p) + m->every : NH_NEVER;
        nh_load(p, PIN_VDD, m->next == NH_NEVER ? 1e-6 : 34e-6 * (double)NH_S / (double)m->every);
        if (byte & 0x08)
            nh_note(p, "a set once in many measurements is not in this model: it sets every time");
        break;
    case ODR:
        m->own[reg] = byte;
        break;
    default:
        nh_fault(p, "register 0x%02x cannot be written, or this model does not know it", reg);
    }
    go_on(p, m);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    mmc5603 *m = state;
    (void)port;
    uint8_t reg = m->at.reg++;
    if (reg >= ODR && reg <= CONTROL2 && !m->told) {
        nh_fault(p, "register 0x%02x can only be written", reg);
        m->told = true;
    }
    if (reg < TOUT)
        m->own[STATUS] &= (uint8_t)~MEASURED;
    if (reg == TOUT)
        m->own[STATUS] &= (uint8_t)~TEMPERATURE;
    return reg < sizeof m->own && !(reg >= ODR && reg <= CONTROL2) ? m->own[reg] : 0;
}

const nh_model mmc5603_model = {.name = "mmc5603",
                                .state_size = sizeof(mmc5603),
                                .power = power,
                                .wake = wake,
                                .i2c_start = i2c_start,
                                .i2c_write = i2c_write,
                                .i2c_read = i2c_read};
