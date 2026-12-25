/* MLX90614ESF-BCC in front of a copper bar 40 mm wide that wears black tape.
 *
 * What it returns is the RAM of the datasheet, 0x06 (own temperature) and 0x07 (object), in steps of
 * 0.02 K, with a checksum. The factory emissivity of 1 stands in its EEPROM. */
#include "nh_model.h"

typedef struct {
    nh_time awake;
    uint8_t command, sent, crc;
    uint8_t reply[3];
    bool hung;
} state;

/* Share of the signal that comes from beside a bar of 40 mm, for distances of 15 to 40 mm in steps of 5: figure 30
 * read off by eye and computer (its line stands 1.5 % above zero where the axis covers it, taken off), weighted with
 * the solid angle, tape 80 mm long and longer. */
static const double beside[] = {0.0086, 0.0195, 0.0295, 0.0413, 0.0520, 0.0640};

static double share_beside(double mm) {
    double x = (mm - 15) / 5;
    if (x < 0)
        x = 0;
    if (x > 4.999)
        x = 4.999;
    int i = (int)x;
    return beside[i] + (beside[i + 1] - beside[i]) * (x - i);
}

static double fourth(double kelvin) {
    return kelvin * kelvin * kelvin * kelvin;
}

static double root(double x) {
    if (x <= 0)
        return 0;
    double y = x > 1 ? x : 1;
    for (int i = 0; i < 80; i++)
        y = 0.5 * (y + x / y);
    return y;
}

/* Figure 21, valid in thermal balance. */
static double tolerance(double own, double object) {
    double band;
    if (object < 0)
        band = object < -40 ? 3 : 2;
    else if (object <= 60)
        band = own >= 0 && own <= 50 ? 0.5 : 1;
    else if (object <= 120)
        band = 1;
    else if (object <= 180)
        band = 2;
    else
        band = 3;
    if ((own < 0 || own > 100) && band < 2)
        band += 1;
    return band;
}

static uint8_t crc8(uint8_t crc, uint8_t byte) {
    crc ^= byte;
    for (int i = 0; i < 8; i++)
        crc = (uint8_t)(crc & 0x80 ? crc << 1 ^ 0x07 : crc << 1);
    return crc;
}

static uint16_t word(nh_part *p, const state *s) {
    double own = nh_stimulus(p, STIM_TEMPERATURE);
    /* 0.6 K for each volt above the 3 V at which it is trimmed */
    double supply = 0.6 * (nh_volts(p, PIN_VDD) - 3.0);
    double celsius;
    if (s->command == 0x06) {
        celsius = own + supply;
    } else {
        double bar = fourth(nh_stimulus(p, STIM_SURFACE) + 273.15);
        double rest = fourth(own + nh_stimulus(p, STIM_AROUND) + 273.15);
        double seen = nh_stimulus(p, STIM_EMISSIVITY) * (1 - share_beside(nh_stimulus(p, STIM_DISTANCE)));
        double kelvin = root(root(seen * bar + (1 - seen) * rest));
        celsius = kelvin - 273.15;
        celsius += nh_stimulus(p, STIM_DEVIATION) * tolerance(own, celsius) + supply;
    }
    double raw = (celsius + 273.15) * 50 + 0.5;
    if (raw < 0)
        raw = 0;
    if (raw > 0x7fff)
        raw = 0x7fff;
    return (uint16_t)raw;
}

static void power(nh_part *p, void *v, bool on) {
    state *s = v;
    if (!on)
        return;
    s->awake = nh_now(p) + 250 * NH_MS;
    s->hung = nh_stimulus(p, STIM_HUNG) >= 0.5;
    nh_load(p, PIN_VDD, 1.3e-3);
}

static void stimulus(nh_part *p, void *v, int index, double value) {
    state *s = v;
    (void)p;
    if (index == STIM_HUNG && value >= 0.5)
        s->hung = true; /* it stays so when the cause is gone */
}

static bool i2c_start(nh_part *p, void *v, int port, bool read) {
    state *s = v;
    (void)port;
    if (s->hung)
        return false;
    if (!read) {
        s->sent = 0;
        return true;
    }
    uint16_t value = 0;
    if (s->command == 0x06 || s->command == 0x07) {
        value = nh_now(p) >= s->awake ? word(p, s) : 0;
    } else if (s->command == 0x24) {
        value = 0xffff; /* emissivity 1, as delivered */
    } else {
        nh_note(p, "read of cell 0x%02x, which this model does not know", s->command);
    }
    s->reply[0] = (uint8_t)value;
    s->reply[1] = (uint8_t)(value >> 8);
    uint8_t crc = crc8(crc8(crc8(0, 0xb4), s->command), 0xb5);
    s->reply[2] = crc8(crc8(crc, s->reply[0]), s->reply[1]);
    s->sent = 0;
    return true;
}

static bool i2c_write(nh_part *p, void *v, int port, uint8_t byte) {
    state *s = v;
    (void)port;
    if (s->sent++ == 0)
        s->command = byte;
    else if (s->sent == 2)
        nh_fault(p, "written to cell 0x%02x: this device never writes to its sensor", s->command);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *v, int port) {
    state *s = v;
    (void)p;
    (void)port;
    return s->sent < 3 ? s->reply[s->sent++] : 0xff;
}

const nh_model bar_eye = {
    .name = "bar_eye",
    .state_size = sizeof(state),
    .power = power,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
