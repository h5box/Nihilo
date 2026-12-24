/* ST LIS2MDL after its datasheet DocID030621, revision 5.
 *
 * Not in here: SPI, the self-test, the pulse that sets the sensor again, reading with the bytes
 * swapped (BLE), a reload of the trim values. What a program would miss of it is reported. */
#include "field.h"

enum {
    OFFSET = 0x45,
    WHO_AM_I = 0x4f,
    CFG_A = 0x60,
    CFG_B = 0x61,
    CFG_C = 0x62,
    INT_CTRL = 0x63,
    INT_SOURCE = 0x64,
    INT_THS = 0x65,
    STATUS = 0x67,
    OUT = 0x68,
    TEMP = 0x6e
};

#define TURN_ON (9400 * NH_US)
#define TURN_ON_LOW (6400 * NH_US)
#define STEP 0.15 /* microtesla for each count */

typedef struct lis2mdl {
    uint8_t own[0x70];
    uint8_t held[3]; /* high bytes that belong to the low ones read last */
    pointer at;
    nh_time next;
    uint64_t dice;
    bool told;
} lis2mdl;

static nh_time period(const lis2mdl *m) {
    static const int HERTZ[4] = {10, 20, 50, 100};
    return NH_S / HERTZ[m->own[CFG_A] >> 2 & 3];
}

static void show(nh_part *p, lis2mdl *m) {
    uint8_t how = m->own[CFG_C];
    bool high = (how & 1 && m->own[STATUS] & 8) || (how & 0x40 && m->own[INT_SOURCE] & 1);
    nh_drive(p, PIN_INT_DRDY_SDO, !(how & 0x41) ? NH_Z : high ? NH_HIGH : NH_LOW);
}

/* A new mode begins with the time that the sensor needs to turn on. */
static void begin(nh_part *p, lis2mdl *m) {
    static const double AMPS[2][4] = {{100e-6, 200e-6, 475e-6, 950e-6}, {25e-6, 50e-6, 125e-6, 250e-6}};
    uint8_t a = m->own[CFG_A];
    bool runs = !(a & 2), low = a & 0x10;
    m->next = runs ? nh_now(p) + (low ? TURN_ON_LOW : TURN_ON) : NH_NEVER;
    if (runs && m->own[CFG_B] & 2)
        m->next += period(m);
    if (runs && !(a & 0x80) && !m->told) {
        nh_fault(p, "it measures with COMP_TEMP_EN at 0, and the datasheet asks for 1");
        m->told = true;
    }
    nh_load(p, PIN_VDD, runs ? AMPS[low][a >> 2 & 3] : 1.5e-6);
    nh_wake_at(p, m->next);
}

static void reset(nh_part *p, lis2mdl *m) {
    memset(m->own, 0, sizeof m->own);
    m->own[WHO_AM_I] = 0x40;
    m->own[CFG_A] = 3;
    m->own[INT_CTRL] = 0xe0;
    m->own[INT_SOURCE] = 1;
    begin(p, m);
    show(p, m);
}

static void sample(nh_part *p, lis2mdl *m) {
    uint8_t a = m->own[CFG_A], b = m->own[CFG_B], c = m->own[INT_CTRL], source = 0;
    double noise = (b & 3 ? 0.3 : 0.45) * (a & 0x10 ? 2 : 1);
    int threshold = m->own[INT_THS] | m->own[INT_THS + 1] << 8;
    for (int i = 0; i < 3; i++) {
        int32_t raw = field_word(field_seen(p, &m->dice, i, 6, noise) / STEP, -32768, 32767);
        int32_t value =
            field_word(raw - (int16_t)(m->own[OFFSET + 2 * i] | m->own[OFFSET + 1 + 2 * i] << 8), -32768, 32767);
        int32_t judged = b & 8 ? value : raw;
        m->own[OUT + 2 * i] = (uint8_t)value;
        m->own[OUT + 1 + 2 * i] = (uint8_t)(value >> 8);
        if (c >> (7 - i) & 1 && judged > threshold)
            source |= 0x80 >> i;
        if (c >> (7 - i) & 1 && judged < -threshold)
            source |= 0x10 >> i;
    }
    int16_t warm = (int16_t)lrint((nh_stimulus(p, STIM_TEMPERATURE) - 25) * 8);
    m->own[TEMP] = (uint8_t)warm;
    m->own[TEMP + 1] = (uint8_t)(warm >> 8);
    m->own[STATUS] = m->own[STATUS] & 8 ? 0xff : 0x0f;
    bool fires = c & 1 && source, latched = c & 2 && c & 1 && m->own[INT_SOURCE] >> 1;
    if (!latched)
        m->own[INT_SOURCE] = (uint8_t)(source | (fires == (c >> 2 & 1)));
    if (a & 1) {
        m->own[CFG_A] |= 2;
        begin(p, m);
    } else {
        m->next += period(m);
    }
    show(p, m);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        reset(p, state);
}

static void wake(nh_part *p, void *state) {
    lis2mdl *m = state;
    if (nh_now(p) >= m->next)
        sample(p, m);
    nh_wake_at(p, m->next);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    lis2mdl *m = state;
    (void)port;
    if (!nh_level(p, PIN_CS)) {
        nh_fault(p, "CS is low, which chooses SPI: this model speaks I2C, with CS on VDD_IO");
        return false;
    }
    m->at.set = read;
    return !(m->own[CFG_C] & 0x20);
}

static void go_on(lis2mdl *m) {
    if (m->at.reg & 0x80)
        m->at.reg = (uint8_t)((m->at.reg + 1) | 0x80);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    lis2mdl *m = state;
    (void)port;
    if (!m->at.set) {
        m->at = (pointer){.reg = byte, .set = true};
        return true;
    }
    uint8_t reg = m->at.reg & 0x7f;
    go_on(m);
    bool ours = (reg >= OFFSET && reg < OFFSET + 6) || (reg >= CFG_A && reg <= INT_CTRL) || reg == INT_THS ||
                reg == INT_THS + 1;
    if (!ours) {
        nh_fault(p, "register 0x%02x must not be written", reg);
        return true;
    }
    m->own[reg] = byte;
    if (reg == CFG_A && byte & 0x20)
        reset(p, m);
    else if (reg == CFG_A)
        begin(p, m);
    if (reg == CFG_C && byte & 0x0e)
        nh_note(p, "0x%02x in CFG_REG_C: the self-test, SPI and swapped bytes are not in this model", byte);
    show(p, m);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    lis2mdl *m = state;
    (void)port;
    uint8_t reg = m->at.reg & 0x7f, byte = reg < sizeof m->own ? m->own[reg] : 0;
    go_on(m);
    if (reg >= OUT && reg < OUT + 6) {
        int axis = (reg - OUT) / 2;
        if (m->own[CFG_C] & 0x10 && reg & 1)
            byte = m->held[axis];
        else if (!(reg & 1))
            m->held[axis] = m->own[reg + 1];
        m->own[STATUS] &= (uint8_t) ~(0x11 << axis);
        if (reg & 1)
            m->own[STATUS] &= m->own[STATUS] & 7 ? 0xff : 0x77;
    }
    if (reg == INT_SOURCE && m->own[INT_CTRL] & 2)
        m->own[INT_SOURCE] = !(m->own[INT_CTRL] & 4);
    show(p, m);
    return byte;
}

const nh_model lis2mdl_model = {.name = "lis2mdl",
                                .state_size = sizeof(lis2mdl),
                                .power = power,
                                .wake = wake,
                                .i2c_start = i2c_start,
                                .i2c_write = i2c_write,
                                .i2c_read = i2c_read};
