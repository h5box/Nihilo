/* sts.h - the electronics of an STS3215: registers, packets, position loop, protections.
 *
 * Written after
 *   [M] the memory table of the ST series, https://docs.waveshare.com/Memory_Map_Explanation/
 *   [M37] the maker's table V3.7 of 2019 for the STS3215, "ST3215 memory register map-EN.xls" on files.waveshare.com
 *   [P] "Smart Bus Servo Communication Protocol" of the maker
 *   [D] the datasheet of the STS3215
 *   [B] what others measured on it: https://github.com/Rhoban/bam (firmware 3.10)
 *   [R] what others found while driving it: https://github.com/pollen-robotics/rustypot
 * Where none of them says anything the comment does. Nothing here knows of the simulator: times
 * are picoseconds, and whoever uses it brings the bytes and calls sts_tick() every millisecond. */
#ifndef STS_H
#define STS_H

#include <stdint.h>
#include <string.h>

#include "motor.h"

enum {
    STS_VERSION = 0, /* 2 bytes */
    STS_MODEL = 3,   /* 2 bytes */
    STS_ID = 5,
    STS_BAUD = 6,
    STS_RETURN_DELAY = 7, /* 2 us */
    STS_ANSWERS = 8,
    STS_MIN_ANGLE = 9,
    STS_MAX_ANGLE = 11,
    STS_MAX_TEMPERATURE = 13,
    STS_MAX_VOLTS = 14, /* 0.1 V */
    STS_MIN_VOLTS = 15,
    STS_MAX_TORQUE = 16, /* 0.1 % */
    STS_PHASE = 18,
    STS_UNLOAD = 19,
    STS_LED = 20,
    STS_P = 21,
    STS_D = 22,
    STS_I = 23,
    STS_MIN_FORCE = 24, /* 0.1 % */
    STS_DEAD_UP = 26,
    STS_DEAD_DOWN = 27,
    STS_PROTECT_AMPS = 28, /* 6.5 mA */
    STS_RESOLUTION = 30,
    STS_OFFSET = 31,
    STS_MODE = 33,
    STS_HOLDING_TORQUE = 34, /* 1 % */
    STS_OVERLOAD_TIME = 35,  /* 10 ms */
    STS_OVERLOAD = 36,       /* 1 % */
    STS_OVERCURRENT_TIME = 38,
    STS_KEPT = 40, /* what lies below survives without a supply */
    STS_TORQUE = 40,
    STS_ACCELERATION = 41, /* 100 steps/s2 */
    STS_GOAL = 42,
    STS_GOAL_PWM = 44, /* 0.1 % */
    STS_GOAL_SPEED = 46,
    STS_TORQUE_LIMIT = 48,
    STS_LOCK = 55,
    STS_POSITION = 56,
    STS_SPEED = 58,
    STS_LOAD = 60,
    STS_VOLTS = 62,
    STS_TEMPERATURE = 63,
    STS_WAITING = 64,
    STS_STATUS = 65,
    STS_MOVING = 66,
    STS_TARGET = 67,
    STS_AMPS = 69,
    STS_READ_ONLY_END = 71,
    STS_MOVING_SPEED = 80,
    STS_MAX_ACCELERATION = 85,
    STS_ACCELERATION_TIMES = 86,
    STS_REGISTERS = 87,
};

enum { STS_BAD_VOLTS = 1, STS_HOT = 4, STS_OVERCURRENT = 8, STS_OVERLOADED = 32 };
enum { PHASE_FULL_ANGLE = 0x10, PHASE_ZERO_IS_FULL_SPEED = 8, PHASE_FINE_SPEED = 4 };
enum { MODE_POSITION, MODE_SPEED, MODE_PWM, MODE_STEP };
enum { PING = 1, READ, WRITE, REG_WRITE, ACTION, RESTORE, RESET_TURNS = 0x0a, SYNC_READ = 0x82, SYNC_WRITE = 0x83 };

#define STS_STEPS 4096
#define TICK_SECONDS 1e-3
#define STS_EVERYBODY 254
#define STS_TICK 1000000000ull /* ps; "maximum position update rate 1 ms" [D] */
#define STS_RADIANS (2 * 3.14159265358979323846 / STS_STEPS)
#define STS_AMPS_UNIT 6.5e-3
/* The longest that fits its length byte. */
#define STS_PACKET (4 + 255)

typedef struct sts_kind {
    motor_kind motor;
    double gain;       /* duty for 1 rad of error and P = 1 [B] */
    double full_speed; /* rad/s, of the inner goal [B] */
    double volts_max;
    double idle_amps;
} sts_kind;

typedef struct sts {
    motor m;
    uint8_t reg[STS_REGISTERS];
    uint8_t kept[STS_TORQUE];       /* what the registers in front of the torque come back with */
    uint8_t pending[STS_REGISTERS]; /* REG WRITE waits for ACTION */
    uint8_t pending_at, pending_bytes;

    int32_t zero; /* steps of the encoder counter that RESET has taken away */
    bool holds;   /* torque is on and no goal has come since: stays where it was */
    double goal;  /* rad of the encoder: where the inner goal goes */
    double inner, inner_speed;
    double duty;
    double volts;
    uint32_t overload_ms, overcurrent_ms;
    uint8_t tripped; /* what a new goal clears */

    /* Packet that is coming in, from its first 0xff on. */
    uint8_t in[STS_PACKET];
    uint16_t got;
    uint64_t heard;
} sts;

/* An answer, and when it begins after the end of the question. */
typedef struct sts_answer {
    uint8_t bytes[STS_PACKET];
    uint16_t length;
    uint64_t after;
} sts_answer;

/* -------------------------------------------------------------- registers */

static uint32_t sts_word(const sts *s, int at) {
    return s->reg[at] | (uint32_t)s->reg[at + 1] << 8;
}

static void sts_put(sts *s, int at, uint32_t value) {
    s->reg[at] = (uint8_t)value;
    s->reg[at + 1] = (uint8_t)(value >> 8);
}

/* Sign and magnitude, with the sign in bit `sign`. */
static int32_t sts_signed(uint32_t word, int sign) {
    int32_t size = (int32_t)(word & ((1u << sign) - 1));
    return word >> sign & 1 ? -size : size;
}

static uint32_t sts_signs(double value, int sign) {
    double most = (double)((1u << sign) - 1), size = fmin(round(fabs(value)), most);
    return (uint32_t)size | (value < 0 && size > 0 ? 1u << sign : 0);
}

static uint32_t sts_baud(const sts *s) {
    static const uint32_t rate[] = {1000000, 500000, 250000, 128000, 115200, 76800, 57600, 38400};
    return rate[s->reg[STS_BAUD] & 7];
}

static void sts_defaults(sts *s, const sts_kind *k) {
    static const uint8_t bytes[][2] = {
        {STS_VERSION, 3},
        {STS_VERSION + 1, 10},
        {STS_MODEL, 9},
        {STS_MODEL + 1, 3}, /* 777 as LeRobot reads it */
        {STS_ID, 1},
        {STS_RETURN_DELAY, 250}, /* 500 us, as LeRobot finds them. [M37] has 0, [M] calls it reserved. */
        {STS_ANSWERS, 1},
        {STS_MAX_TEMPERATURE, 70},
        {STS_MIN_VOLTS, 40},
        {STS_PHASE, PHASE_ZERO_IS_FULL_SPEED | PHASE_FINE_SPEED}, /* 12 in [M37]; [M] names none */
        {STS_UNLOAD, STS_HOT | STS_OVERCURRENT | STS_OVERLOADED},
        {STS_LED, 47},
        {STS_P, 32},
        {STS_D, 32},
        {STS_MIN_FORCE, 16},
        {STS_DEAD_UP, 1},
        {STS_DEAD_DOWN, 1},
        {STS_RESOLUTION, 1},
        {STS_HOLDING_TORQUE, 20},
        {STS_OVERLOAD_TIME, 200},
        {STS_OVERLOAD, 80},
        {STS_OVERCURRENT_TIME, 200},
        {STS_LOCK, 1},
        /* 7.7 rad/s2, read from servos with firmware 3.10 [B]. LeRobot writes 254. */
        {STS_MAX_ACCELERATION, 50},
        {STS_ACCELERATION_TIMES, 1},
        {STS_MOVING_SPEED, 1}, /* not published */
    };
    memset(s->reg, 0, sizeof s->reg);
    for (size_t i = 0; i < sizeof bytes / sizeof *bytes; i++)
        s->reg[bytes[i][0]] = bytes[i][1];
    s->reg[STS_MAX_VOLTS] = (uint8_t)lround(k->volts_max * 10);
    sts_put(s, STS_MAX_ANGLE, STS_STEPS - 1);
    sts_put(s, STS_MAX_TORQUE, 1000);
    sts_put(s, STS_PROTECT_AMPS, 500); /* [M37]; [M] has 511 and says that 500 is the most */
    sts_put(s, STS_TORQUE_LIMIT, 1000);
    memcpy(s->kept, s->reg, sizeof s->kept);
}

/* ---------------------------------------------------------------- angles */

/* The encoder: 2048 steps at the angle 0, whole turns counted since it was switched on. */
static int32_t sts_counter(const sts *s) {
    return (int32_t)floor(s->m.angle / STS_RADIANS + 0.5) + STS_STEPS / 2;
}

/* Bit 11 is the sign. [M37] ends at 2047 steps; [M] says that bit 12 adds 2048 to them. */
static int32_t sts_offset(const sts *s) {
    const uint32_t word = sts_word(s, STS_OFFSET);
    const int32_t steps = sts_signed(word, 11), more = word & 0x1000 ? STS_STEPS / 2 : 0;
    return word & 0x800 ? steps - more : steps + more;
}

/* Steps as the registers count them. Within one turn unless bit 4 of the phase asks for all:
 * then a joint that was turned past its zero stands a turn away from its limits [R]. */
static int32_t sts_position(const sts *s) {
    int32_t steps = sts_counter(s) - s->zero - sts_offset(s);
    return s->reg[STS_PHASE] & PHASE_FULL_ANGLE ? steps : steps & (STS_STEPS - 1);
}

/* The shaft angle of a goal, on the turn on which the shaft stands. */
static double sts_angle_of(const sts *s, int32_t steps) {
    double exact = s->m.angle / STS_RADIANS;
    double here = sts_position(s) + (exact - floor(exact + 0.5));
    return s->m.angle + (steps - here) * STS_RADIANS;
}

static void sts_hold(sts *s) {
    s->holds = true;
    s->goal = s->inner = s->m.angle;
    s->inner_speed = 0;
}

/* A goal has been written. */
static void sts_new_goal(sts *s) {
    int32_t steps = sts_signed(sts_word(s, STS_GOAL), 15);
    int32_t low = (int32_t)sts_word(s, STS_MIN_ANGLE), high = (int32_t)sts_word(s, STS_MAX_ANGLE);
    /* The maker's own examples move without switching the torque on. */
    if (!s->reg[STS_TORQUE]) {
        s->reg[STS_TORQUE] = 1;
        sts_hold(s);
    }
    s->tripped = 0;
    s->holds = false;
    if (s->reg[STS_MODE] == MODE_STEP) {
        s->goal += steps * STS_RADIANS;
        return;
    }
    if (low || high)
        steps = steps < low ? low : steps > high ? high : steps;
    s->goal = sts_angle_of(s, steps);
}

/* --------------------------------------------------------------- control */

static double sts_limit(double value, double most) {
    return value > most ? most : value < -most ? -most : value;
}

/* rad/s, of a register that has no sign or whose sign is dealt with. */
static double sts_speed_of(const sts *s, double units) {
    return units * (s->reg[STS_PHASE] & PHASE_FINE_SPEED ? 1 : 50) * STS_RADIANS;
}

/* rad/s2, 0 for none [B]. */
static double sts_acceleration(const sts *s) {
    double asked = s->reg[STS_ACCELERATION], most = s->reg[STS_MAX_ACCELERATION];
    if (asked == 0)
        asked = most * s->reg[STS_ACCELERATION_TIMES];
    else if (most > 0)
        asked = fmin(asked, most);
    return asked * 100 * STS_RADIANS;
}

/* Lets the inner goal go towards the goal and be there in the shortest time that speed and
 * acceleration allow [B]. */
static void sts_profile(sts *s, double most, double dt) {
    double left = s->goal - s->inner, change = sts_acceleration(s) * dt;
    if (change == 0) {
        s->inner_speed = sts_limit(left, most * dt) / dt;
    } else {
        double distance = fabs(left) / (change * dt), n = floor(sqrt(0.25 + 2 * distance) - 0.5);
        double speed = fmin((distance / (n + 1) + n / 2) * change, most);
        s->inner_speed += sts_limit(copysign(speed, left) - s->inner_speed, change);
    }
    s->inner += s->inner_speed * dt;
}

/* In the speed mode the inner goal runs away at the speed that was asked for. How the maker
 * closes this loop is not published; this one keeps the speed under load as the datasheet says,
 * and does not run further ahead than full duty needs. */
static void sts_wheel(sts *s, double lead, double dt) {
    double asked = sts_speed_of(s, sts_signed(sts_word(s, STS_GOAL_SPEED), 15));
    double change = sts_acceleration(s) * dt, step = asked - s->inner_speed;
    s->inner_speed += change > 0 ? sts_limit(step, change) : step;
    s->inner += s->inner_speed * dt;
    s->inner = s->m.angle + sts_limit(s->inner - s->m.angle, lead);
}

static double sts_error(const sts *s) {
    /* Seen through the encoder, in whole steps. */
    double steps = floor(s->inner / STS_RADIANS + 0.5) - (sts_counter(s) - STS_STEPS / 2);
    if (s->inner == s->goal && steps <= s->reg[STS_DEAD_UP] && steps >= -(int)s->reg[STS_DEAD_DOWN])
        return 0;
    return steps * STS_RADIANS;
}

/* Share of the supply that gets to the motor, before the limits. */
static double sts_wanted(sts *s, const sts_kind *k, double dt) {
    double gain = k->gain * s->reg[STS_P];
    double most = fabs(sts_speed_of(s, sts_signed(sts_word(s, STS_GOAL_SPEED), 15)));
    switch (s->reg[STS_MODE]) {
    case MODE_PWM:
        return sts_signed(sts_word(s, STS_GOAL_PWM), 10) / 1000.0;
    case MODE_SPEED:
        sts_wheel(s, gain > 0 ? 1 / gain : 0, dt);
        break;
    default:
        if (most == 0 && s->reg[STS_PHASE] & PHASE_ZERO_IS_FULL_SPEED)
            most = k->full_speed;
        sts_profile(s, fmin(most, k->full_speed), dt);
    }
    double error = sts_error(s), duty = error * gain, least = s->reg[STS_MIN_FORCE] / 1000.0;
    return error != 0 && fabs(duty) < least ? copysign(least, error) : duty;
}

static bool sts_lasts(uint32_t *ms, bool is, uint32_t most) {
    *ms = is ? *ms + 1 : 0;
    return *ms > most;
}

/* Looks at what the registers call protection. `status` tells all; only what the unload
 * condition names takes the torque away. */
static uint8_t sts_protect(sts *s) {
    uint8_t now = 0;
    if (s->volts * 10 > s->reg[STS_MAX_VOLTS] || s->volts * 10 < s->reg[STS_MIN_VOLTS])
        now |= STS_BAD_VOLTS;
    if (s->m.body > s->reg[STS_MAX_TEMPERATURE])
        now |= STS_HOT;
    /* "blocked at more than 80 %" [D]: a fast move with as much duty is none. */
    bool blocked = fabs(s->duty) * 100 >= s->reg[STS_OVERLOAD] && fabs(s->m.speed) < 0.1;
    if (sts_lasts(&s->overload_ms, blocked, s->reg[STS_OVERLOAD_TIME] * 10u))
        s->tripped |= STS_OVERLOADED;
    bool much = fabs(s->m.amps) > sts_word(s, STS_PROTECT_AMPS) * STS_AMPS_UNIT;
    if (sts_lasts(&s->overcurrent_ms, much, s->reg[STS_OVERCURRENT_TIME] * 10u))
        s->tripped |= STS_OVERCURRENT;
    s->reg[STS_STATUS] = now | s->tripped;
    return s->reg[STS_STATUS] & s->reg[STS_UNLOAD];
}

/* Another millisecond with `volts` at the supply. Returns the current from it, which is negative
 * while the motor brakes. */
static double sts_tick(sts *s, const sts_kind *k, double volts, const shaft_load *l, double air) {
    double dt = TICK_SECONDS;
    s->volts = volts;
    uint8_t off = sts_protect(s), torque = s->reg[STS_TORQUE];
    double most = fmin(sts_word(s, STS_TORQUE_LIMIT) / 1000.0, 0.97); /* [B] */
    bridge b = BRIDGE_OPEN;
    if (off & STS_OVERLOADED)
        most = fmin(most, s->reg[STS_HOLDING_TORQUE] / 100.0);
    if (torque && !(off & ~STS_OVERLOADED)) {
        b = BRIDGE_DRIVES;
        /* 2 brakes: the more, the higher the torque limit. */
        s->duty = torque == 2 ? 0 : sts_limit(sts_wanted(s, k, dt), most);
    } else {
        s->duty = 0;
        sts_hold(s);
    }
    motor_step(&k->motor, &s->m, l, b, s->duty * volts, air, dt);
    return s->duty * s->m.amps + k->idle_amps;
}

/* What can be read of what is measured. */
static void sts_measure(sts *s) {
    double unit = sts_speed_of(s, 1), moving = s->reg[STS_MOVING_SPEED] * 50 * STS_RADIANS;
    int32_t position = sts_position(s);
    if (s->reg[STS_MODE] == MODE_STEP)
        position = (int32_t)lround((s->goal - s->m.angle) / STS_RADIANS);
    sts_put(s, STS_POSITION, sts_signs(position, 15));
    sts_put(s, STS_SPEED, sts_signs(s->m.speed / unit, 15));
    sts_put(s, STS_LOAD, sts_signs(s->duty * 1000, 10));
    s->reg[STS_VOLTS] = (uint8_t)lround(fmin(fmax(s->volts, 0) * 10, 255));
    s->reg[STS_TEMPERATURE] = (uint8_t)lround(fmin(fmax(s->m.body, 0), 255));
    s->reg[STS_WAITING] = s->pending_bytes > 0;
    s->reg[STS_MOVING] = s->inner != s->goal || fabs(s->m.speed) > moving;
    sts_put(s, STS_TARGET, sts_word(s, STS_GOAL));
    sts_put(s, STS_AMPS, (uint32_t)lround(fmin(fabs(s->m.amps) / STS_AMPS_UNIT, 65535)));
}

/* --------------------------------------------------------------- packets */

static bool sts_writable(int at) {
    return (at >= STS_ID && at < STS_POSITION) || (at >= STS_READ_ONLY_END && at < STS_REGISTERS);
}

static bool sts_touches(int first, int bytes, int at, int size) {
    return first < at + size && at < first + bytes;
}

static void sts_write(sts *s, int first, const uint8_t *data, int bytes) {
    uint8_t torque = s->reg[STS_TORQUE], mode = s->reg[STS_MODE], id = s->reg[STS_ID];
    /* [M]: while the lock is open, what is written there outlasts a loss of supply. */
    bool keeps = !s->reg[STS_LOCK];
    for (int i = 0; i < bytes; i++)
        if (sts_writable(first + i))
            s->reg[first + i] = data[i];
    if (s->reg[STS_ID] >= STS_EVERYBODY)
        s->reg[STS_ID] = id;
    for (int at = first; keeps && at < first + bytes && at < STS_TORQUE; at++)
        s->kept[at] = s->reg[at];
    if (s->reg[STS_TORQUE] == 128) { /* here is the middle */
        sts_put(s, STS_OFFSET, sts_signs((sts_counter(s) & (STS_STEPS - 1)) - STS_STEPS / 2, 11));
        memcpy(s->kept + STS_OFFSET, s->reg + STS_OFFSET, 2);
        s->reg[STS_TORQUE] = torque;
        sts_hold(s);
    }
    if (s->reg[STS_TORQUE] && !torque)
        sts_hold(s);
    if (s->reg[STS_MODE] != mode)
        sts_hold(s);
    /* Another zero moves what the registers say, not the shaft. */
    if (sts_touches(first, bytes, STS_GOAL, 2))
        sts_new_goal(s);
}

static void sts_answer_with(const sts *s, sts_answer *a, int first, int bytes) {
    uint8_t sum = 0;
    uint8_t head[] = {0xff, 0xff, s->reg[STS_ID], (uint8_t)(bytes + 2), s->reg[STS_STATUS]};
    memcpy(a->bytes, head, sizeof head);
    for (int i = 0; i < bytes; i++)
        a->bytes[5 + i] = first + i < STS_REGISTERS ? s->reg[first + i] : 0;
    for (int i = 2; i < 5 + bytes; i++)
        sum += a->bytes[i];
    a->bytes[5 + bytes] = (uint8_t)~sum;
    a->length = (uint16_t)(6 + bytes);
}

/* An estimate, measured on no servo: LeRobot 0.3.3 took the 0 in the register for "the minimum of 2 us", as
 * long as 1 is (lerobot/motors/feetech/feetech.py). */
#define STS_LEAST_DELAY 1

/* When this one answers a question to several: each in its own place, as if all that are asked
 * before it were there. The manual only says that they answer in turn. A PING to all it forbids with several servos on
 * the wire; that they answer it in turn as well is what LeRobot looks for them with. */
static uint64_t sts_place(const sts *s, int place, int bytes) {
    int delay = s->reg[STS_RETURN_DELAY];
    uint64_t frame = 10 * 1000000000000ull / sts_baud(s);
    uint64_t pause = (uint64_t)(delay ? delay : STS_LEAST_DELAY) * 2000000ull;
    return pause + (uint64_t)place * (pause + (uint64_t)(bytes + 6) * frame);
}

static void sts_sync_read(sts *s, const uint8_t *p, int count, sts_answer *a) {
    for (int i = 2; i < count; i++)
        if (p[i] == s->reg[STS_ID] && !a->length && p[1] <= 253) {
            sts_measure(s);
            sts_answer_with(s, a, p[0], p[1]);
            a->after = sts_place(s, i - 2, p[1]);
        }
}

static void sts_sync_write(sts *s, const uint8_t *p, int count) {
    int size = count >= 2 ? p[1] + 1 : 1;
    for (int i = 2; i + size <= count; i += size)
        if (p[i] == s->reg[STS_ID])
            sts_write(s, p[0], p + i + 1, size - 1);
}

static void sts_action(sts *s) {
    int bytes = s->pending_bytes;
    s->pending_bytes = 0;
    if (bytes)
        sts_write(s, s->pending_at, s->pending, bytes);
}

static void sts_restore(sts *s, const sts_kind *k) {
    uint8_t id = s->reg[STS_ID];
    sts_defaults(s, k);
    s->reg[STS_ID] = id;
    sts_hold(s);
}

/* A whole packet with a right checksum. What it changes counts after the answer: a servo that
 * gets another number or speed still acknowledges with the old one. */
static void sts_obey(sts *s, const sts_kind *k, sts_answer *a) {
    const uint8_t *p = s->in + 5;
    uint8_t to = s->in[2], what = s->in[4], own = s->reg[STS_ID];
    int count = s->in[3] - 2;
    if (to != own && to != STS_EVERYBODY)
        return;
    if (what == SYNC_READ) {
        sts_sync_read(s, p, count, a);
        return;
    }
    bool known = true, asks = what == PING || what == READ;
    if (what == READ && (count != 2 || p[1] > 253))
        return;
    if (asks || s->reg[STS_ANSWERS]) {
        sts_measure(s);
        sts_answer_with(s, a, what == READ ? p[0] : 0, what == READ ? p[1] : 0);
        a->after = sts_place(s, what == PING && to == STS_EVERYBODY ? own : 0, 0);
    }
    if (what == WRITE && count > 1)
        sts_write(s, p[0], p + 1, count - 1);
    else if (what == REG_WRITE && count > 1 && count <= STS_REGISTERS) {
        s->pending_at = p[0];
        s->pending_bytes = (uint8_t)(count - 1);
        memcpy(s->pending, p + 1, (size_t)count - 1);
    } else if (what == ACTION)
        sts_action(s);
    else if (what == SYNC_WRITE)
        sts_sync_write(s, p, count);
    else if (what == RESTORE)
        sts_restore(s, k);
    else if (what == RESET_TURNS) {
        s->zero = sts_counter(s) & ~(STS_STEPS - 1);
        sts_hold(s);
    } else
        known = asks;
    if (!known || (to == STS_EVERYBODY && what != PING))
        a->length = 0;
}

/* A gap that ends a packet that was cut short. Not published; longer than what a USB adapter
 * makes between two of its packets. */
#define STS_GAP 5000000000ull

/* A byte has come, at `now`. True if there is something to answer. */
static bool sts_hear(sts *s, const sts_kind *k, uint8_t byte, uint64_t now, sts_answer *a) {
    a->length = 0;
    if (now - s->heard > STS_GAP)
        s->got = 0;
    s->heard = now;
    /* Three and more 0xff in a row: the last two begin it. */
    if (s->got == 2 && byte == 0xff)
        return false;
    if ((s->got < 2 && byte != 0xff) || (s->got == 3 && byte < 2)) {
        s->got = 0;
        return false;
    }
    s->in[s->got++] = byte;
    if (s->got < 4 || s->got < s->in[3] + 4)
        return false;
    uint8_t sum = 0;
    for (int i = 2; i < s->got; i++)
        sum += s->in[i];
    s->got = 0;
    if (sum == 0xff)
        sts_obey(s, k, a);
    return a->length > 0;
}

/* The supply has come, with the shaft where it is. */
static void sts_wakes(sts *s, const sts_kind *k) {
    uint8_t kept[STS_TORQUE];
    memcpy(kept, s->kept, sizeof kept);
    sts_defaults(s, k);
    memcpy(s->kept, kept, sizeof kept);
    memcpy(s->reg, kept, sizeof kept);
    sts_put(s, STS_TORQUE_LIMIT, sts_word(s, STS_MAX_TORQUE)); /* [M], address 16 */
    s->volts = k->volts_max;
    s->tripped = s->pending_bytes = 0;
    s->got = 0;
    s->overload_ms = s->overcurrent_ms = 0;
    /* The magnet tells the place within a turn, and nobody has counted the turns. */
    s->zero = sts_counter(s) & ~(STS_STEPS - 1);
    sts_hold(s);
}

/* Fresh from the factory. The caller has set the angle and cleared the rest. */
static void sts_start(sts *s, const sts_kind *k, double air) {
    sts_defaults(s, k);
    s->m.winding = s->m.body = air;
    sts_wakes(s, k);
}

#endif
