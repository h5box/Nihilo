/* TI TMAG5273A1 after its datasheet, revision C of April 2026.
 *
 * Not in here, but reported to whoever asks for it: reading without the number of a register, the
 * CRC, sleeping, waking up now and then, thresholds, interrupts on SCL, a trigger at INT, the
 * correction of gain and offset, another address. */
#include "field.h"
#include "nh_math.h"

enum {
    DEVICE1 = 0x00,
    DEVICE2 = 0x01,
    SENSOR1 = 0x02,
    SENSOR2 = 0x03,
    T_CONFIG = 0x07,
    INT_CONFIG = 0x08,
    ADDRESS = 0x0c,
    VERSION = 0x0d,
    RESULT = 0x10,
    CONV_STATUS = 0x18,
    ANGLE = 0x19,
    DEVICE_STATUS = 0x1c
};

#define STARTS (270 * NH_US)
#define SETTLES (70 * NH_US)
#define SLICE (25 * NH_US)

typedef struct tmag5273 {
    uint8_t own[0x20];
    pointer at;
    nh_time ready, done, released;
    uint64_t dice;
} tmag5273;

/* Which axes a conversion takes, one bit each; 8 to 11 take one of them twice. */
static int axes(const tmag5273 *t, int *slices) {
    static const uint8_t PAIRS[4] = {3, 3, 6, 5};
    int channels = t->own[SENSOR1] >> 4;
    int which = channels < 8 ? channels : channels < 12 ? PAIRS[channels - 8] : 0;
    *slices = channels >= 8 ? 3 : (which & 1) + (which >> 1 & 1) + (which >> 2);
    return which;
}

static nh_time converts(const tmag5273 *t) {
    int slices, average = t->own[DEVICE1] >> 2 & 7;
    axes(t, &slices);
    if (t->own[T_CONFIG] & 1 && !slices)
        slices = 1;
    return SLICE * (1 + slices * (1 << (average < 5 ? average : 5)));
}

static void put(tmag5273 *t, int reg, int32_t value) {
    t->own[reg] = (uint8_t)(value >> 8);
    t->own[reg + 1] = (uint8_t)value;
}

static void convert(nh_part *p, tmag5273 *t) {
    static const double GROWS[4] = {0, 0.0012, 0, 0.002}, NOISE[2][6] = {{0.125, 0.088, 0.063, 0.044, 0.031, 0.022},
                                                                         {0.068, 0.048, 0.034, 0.024, 0.017, 0.011}};
    static const uint8_t PAIR[4][2] = {{0, 0}, {0, 1}, {1, 2}, {0, 2}};
    int slices, which = axes(t, &slices), average = t->own[DEVICE1] >> 2 & 7, angle = t->own[SENSOR2] >> 2 & 3;
    double warm = nh_stimulus(p, STIM_TEMPERATURE) - 25, seen[3] = {0};
    for (int i = 0; i < 3; i++) {
        if (!(which >> i & 1))
            continue;
        bool wide = t->own[SENSOR2] >> (i < 2) & 1;
        double field = field_seen(p, &t->dice, i, 1, NOISE[i == 2][average < 5 ? average : 5]);
        field *= 1 + GROWS[t->own[DEVICE1] >> 5 & 3] * warm;
        seen[i] = field_word(field * (wide ? 410 : 820), -32768, 32767);
        put(t, RESULT + 2 + 2 * i, (int32_t)seen[i]);
    }
    if (t->own[T_CONFIG] & 1)
        put(t, RESULT, field_word(17508 + 58 * warm, -32768, 32767));
    if (angle) {
        double one = seen[PAIR[angle][0]], two = seen[PAIR[angle][1]],
               turn = nh_atan2(two, one) * 180 / 3.14159265358979;
        put(t, ANGLE, (int32_t)lrint((turn < 0 ? turn + 360 : turn) * 16) % 5760);
        t->own[ANGLE + 2] = (uint8_t)field_word(nh_hypot(one, two) / 256, 0, 255);
    }
    t->own[CONV_STATUS] = (uint8_t)((t->own[CONV_STATUS] + 0x20) | 1);
    uint8_t how = t->own[INT_CONFIG];
    if (how & 0x80 && how & 4 && !(how & 1)) {
        nh_drive(p, PIN_INT, NH_LOW);
        t->released = how & 0x20 ? nh_now(p) + 10 * NH_US : NH_NEVER;
    }
}

static void begin(nh_part *p, tmag5273 *t) {
    if (t->done == NH_NEVER)
        t->done = nh_now(p) + SETTLES + converts(t);
}

static void go_on(nh_part *p, tmag5273 *t) {
    nh_time now = nh_now(p);
    if (now >= t->released) {
        nh_drive(p, PIN_INT, NH_Z);
        t->released = NH_NEVER;
    }
    if (now >= t->done) {
        convert(p, t);
        t->done = (t->own[DEVICE2] & 3) == 2 ? now + converts(t) : NH_NEVER;
    }
    nh_load(p, PIN_VCC, t->done == NH_NEVER ? 0.45e-3 : 2.3e-3);
    nh_wake_at(p, t->done < t->released ? t->done : t->released);
}

static void power(nh_part *p, void *state, bool on) {
    tmag5273 *t = state;
    if (!on)
        return;
    memset(t->own, 0, sizeof t->own);
    t->own[ADDRESS] = 0x6a;
    t->own[VERSION] = 1;
    t->own[VERSION + 1] = 0x49;
    t->own[VERSION + 2] = 0x54;
    t->own[CONV_STATUS] = 0x10;
    t->ready = nh_now(p) + STARTS;
    t->done = t->released = NH_NEVER;
    nh_drive(p, PIN_INT, NH_Z);
    go_on(p, t);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    tmag5273 *t = state;
    (void)port;
    if (nh_now(p) < t->ready)
        return false;
    t->at.set = read;
    if (!(t->own[INT_CONFIG] & 0x20))
        nh_drive(p, PIN_INT, NH_Z);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    /* {register, bits that ask for what is not in here} */
    static const uint8_t LACKS[][2] = {{0x00, 0x83}, {0x01, 0xe4}, {0x03, 0x70}, {0x04, 0xff},
                                       {0x05, 0xff}, {0x06, 0xff}, {0x07, 0xfe}, {0x08, 0x58},
                                       {0x09, 0xff}, {0x0a, 0xff}, {0x0b, 0xff}, {0x0c, 0x01}};
    tmag5273 *t = state;
    (void)port;
    if (!t->at.set) {
        t->at = (pointer){.reg = byte & 0x7f, .set = true};
        if (byte & 0x80 && !(t->own[DEVICE2] & 3))
            begin(p, t);
        go_on(p, t);
        return true;
    }
    uint8_t reg = t->at.reg++;
    if (reg == CONV_STATUS) {
        t->own[reg] &= (uint8_t) ~(byte & 0x10);
        return true;
    }
    if (reg == DEVICE_STATUS)
        return true;
    if (reg > ADDRESS) {
        nh_fault(p, "register 0x%02x cannot be written", reg);
        return true;
    }
    for (unsigned i = 0; i < sizeof LACKS / sizeof *LACKS; i++)
        if (LACKS[i][0] == reg && byte & LACKS[i][1])
            nh_fault(p, "0x%02x in register 0x%02x asks for something that this model does not have", byte, reg);
    t->own[reg] = byte;
    if (reg == DEVICE2 && byte & 1)
        nh_fault(p, "sleeping, and waking up now and then, are not in this model: it stays awake");
    if (reg == DEVICE2 && (byte & 3) == 2)
        begin(p, t);
    go_on(p, t);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    tmag5273 *t = state;
    (void)port;
    uint8_t reg = t->at.reg++, byte = reg < sizeof t->own ? t->own[reg] : 0;
    if (reg == DEVICE_STATUS)
        byte = (uint8_t)(nh_level(p, PIN_INT) << 4);
    if (reg == CONV_STATUS)
        t->own[reg] &= 0xfe;
    return byte;
}

const nh_model tmag5273_model = {.name = "tmag5273",
                                 .state_size = sizeof(tmag5273),
                                 .power = power,
                                 .wake = wake,
                                 .i2c_start = i2c_start,
                                 .i2c_write = i2c_write,
                                 .i2c_read = i2c_read};
