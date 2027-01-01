#include "hub.h"

#include "joint.h"

#define DEGREES 57.29577951f
#define SERVO_STEPS 651.8986469f /* in a radian */

enum {
    SERVO_MIDDLE = 2048, /* where the joint is at 0 */
    /* A servo is told where to go every 10 ms and asked how it is in between. */
    SERVO_TICKS = 5,
    SERVO_FROM = SERVO_REG_TORQUE,
    SERVO_REGISTERS = SERVO_REG_MOVING - SERVO_FROM,
    /* Three of them get 12 V and 3 A together. A third of what they can: 1 A each when blocked. */
    SERVO_LIMIT = 330,
    SERVO_HERE_IS_MIDDLE = 128, /* in its register of the torque */
    SERVO_BESIDE = 6,           /* half a degree */
    /* Three questions that a servo has not heard. */
    MISSING = 3 * SERVO_TICKS + 2,
    TAG_LINE = 1,
    /* 0.1 s. A joint that saves its parameters is deaf for 22 ms. */
    ANSWER_TICKS = 50,
    /* A line that is closed, and not about to be when the supply comes. */
    CLOSED_TICKS = 5,
    /* An estimate, 20 ms: the makers give no time for what a servo keeps for good. */
    CHORE_TICKS = 10,
    /* Behind a switch that lets this much through the servos have 11.8 V, 6 ms after their converter was switched on.
     * What stays below 8 V for 50 ms is short. */
    SERVOS_FED_MV = 15000,
    SERVOS_LOW_MV = 8000,
    SERVOS_LOW_TICKS = 25,
    SLOW_PERCENT = 10,
};

static const float FOREVER_S = 1e8f;
static const char UNPROVEN[] = "press the stop and let it go first: then the power comes";

/* The gear of a joint gives 8 Nm and 20 rad/s: registry/firmware/foc. It gets less than half of that speed. */
#define ON_CAN(number, from, to, most)                                                                                 \
    {                                                                                                                  \
        .node = number, .low = (from) / DEGREES, .high = (to) / DEGREES, .limits = {2, 8, 100}, .kp = 120, .kd = 3,    \
        .torque = most, .astray = 0.12f, .give = 2 / DEGREES, .arrives = 3 / DEGREES                                   \
    }
/* 4.7 rad/s without a load, of which SERVO_LIMIT leaves a third: it limits the voltage of the motor. */
#define SERVO(from, to)                                                                                                \
    {                                                                                                                  \
        .low = (from) / DEGREES, .high = (to) / DEGREES, .limits = {1.2f, 6, 100}, .astray = 0.2f,                     \
        .arrives = 3 / DEGREES                                                                                         \
    }

static const joint_group_config ARM = {
    .period_s = 1.0f / HUB_HERTZ,
    .missing = MISSING,
    .patience_s = 1e8f,
    .joints = HUB_JOINTS,
    /* The angles that the bodies of examples/arm6 allow, or less. */
    .member = {ON_CAN(1, -170, 170, 8), ON_CAN(2, -100, 100, 8), ON_CAN(3, -100, 100, 3), SERVO(-90, 90),
               SERVO(-80, 80), SERVO(-150, 150)},
};

/* From examples/arm6/hw/main.nhl, whose bodies a test of the arm compares with these. The turret and the upper
 * arm each carry a board of 40 g. */
#define UPRIGHT                                                                                                        \
    {1, 0, 0}, {0, 1, 0}, {                                                                                            \
        0, 0, 1                                                                                                        \
    }
const arm_link HUB_LINKS[HUB_JOINTS] = {
    {{0, 0, 0.1255f}, UPRIGHT, 1, 1.925f, {0.0009f, 0, 0.0677f}},
    {{0.0475f, 0, 0.074f}, {0, 0, 1}, {0, -1, 0}, {1, 0, 0}, 1, 1.884f, {0.1124f, 0, -0.0363f}},
    {{0.12f, 0, 0.001f}, UPRIGHT, 1, 0.213f, {0.0417f, 0, 0.0148f}},
    {{0.12f, 0, 0.030425f}, UPRIGHT, 1, 0.074f, {0.0416f, 0.0003f, 0.0001f}},
    {{0.0595f, 0, 0}, {1, 0, 0}, {0, 0, 1}, {0, -1, 0}, 1, 0.072f, {0.0356f, 0.0123f, 0.0002f}},
    {{0.0602f, 0, 0}, UPRIGHT, 0, 0.02f, {0.01f, 0, 0}},
};

static bool is_servo(int joint) {
    return joint >= HUB_ON_CAN;
}

/* -------------------------------------------------------------------- text */

typedef struct {
    char text[128];
    uint8_t n;
} words;

static void add(words *w, const char *text) {
    while (*text && w->n < sizeof w->text - 1)
        w->text[w->n++] = *text++;
    w->text[w->n] = 0;
}

static void add_whole(words *w, uint32_t x) {
    char digits[11];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do
        digits[--at] = (char)('0' + x % 10);
    while (x /= 10);
    add(w, digits + at);
}

/* One decimal is 0.1 degree, half of what the arm is good for. */
static void add_tenths(words *w, float x) {
    const uint32_t tenths = (uint32_t)((x < 0 ? -x : x) * 10 + 0.5f);
    add(w, x < 0 && tenths ? "-" : "");
    add_whole(w, tenths / 10);
    add(w, ".");
    add_whole(w, tenths % 10);
}

static void add_hex(words *w, uint32_t x) {
    char digits[9];
    for (int i = 7; i >= 0; i--, x >>= 4)
        digits[i] = "0123456789abcdef"[x & 15];
    digits[8] = 0;
    add(w, digits);
}

static void end(words *w) {
    add(w, "\n");
    board_say(w->text);
}

static void ok(void) {
    board_say("ok\n");
}

static void no(const char *why) {
    words w = {0};
    add(&w, "no: ");
    add(&w, why);
    end(&w);
}

static bool next_word(const char **at, const char *word) {
    const char *p = *at;
    while (*word && *p == *word)
        p++, word++;
    if (*word || (*p && *p != ' '))
        return false;
    *at = p;
    return true;
}

static bool next_whole(const char **at, uint32_t base, uint32_t *x) {
    const char *p = *at;
    while (*p == ' ')
        p++;
    int digits = 0;
    uint64_t sum = 0;
    for (; *p && *p != ' '; p++, digits++) {
        const uint32_t digit = *p >= '0' && *p <= '9'   ? (uint32_t)(*p - '0')
                               : *p >= 'a' && *p <= 'f' ? (uint32_t)(*p - 'a' + 10)
                                                        : 99;
        if (digit >= base || (sum = sum * base + digit) > UINT32_MAX)
            return false;
    }
    *at = p;
    *x = (uint32_t)sum;
    return digits > 0;
}

/* -12, 3.5: up to 6 digits. */
static bool next_number(const char **at, float *x) {
    const char *p = *at;
    while (*p == ' ')
        p++;
    const bool minus = *p == '-';
    if (minus)
        p++;
    int32_t sum = 0, divisor = 0;
    int digits = 0;
    for (; *p && *p != ' '; p++) {
        if (*p == '.' && divisor == 0) {
            divisor = 1;
            continue;
        }
        if (*p < '0' || *p > '9' || ++digits > 6)
            return false;
        sum = sum * 10 + (*p - '0');
        divisor *= 10;
    }
    *at = p;
    *x = (float)(minus ? -sum : sum) / (float)(divisor ? divisor : 1);
    return digits > 0;
}

static bool at_end(const char *p) {
    while (*p == ' ')
        p++;
    return *p == 0;
}

/* ------------------------------------------------------------------ servos */

/* The position is the first of what it is told; time and speed 0 mean: as fast as it can. The way is ours. */
static void tell_servos(hub *h) {
    uint8_t ids[HUB_SERVOS], out[64];
    uint8_t goals[HUB_SERVOS * 8];
    int go = 0, off = 0;
    uint8_t loose[HUB_SERVOS];
    static const uint8_t NONE[HUB_SERVOS];
    for (int i = HUB_ON_CAN; i < HUB_JOINTS; i++) {
        const joint_can_command *c = &h->group.order[i];
        if (c->kind != JOINT_CAN_MOVE) {
            loose[off++] = (uint8_t)(i + 1);
            continue;
        }
        const int32_t steps = SERVO_MIDDLE + (int32_t)(c->position * SERVO_STEPS + (c->position < 0 ? -0.5f : 0.5f));
        const uint8_t goal[8] = {
            (uint8_t)steps, (uint8_t)(steps >> 8), 0, 0, 0, 0, SERVO_LIMIT & 255, SERVO_LIMIT >> 8,
        };
        for (int k = 0; k < 8; k++)
            goals[go * 8 + k] = goal[k];
        ids[go++] = (uint8_t)(i + 1);
    }
    /* Before the first goal after a start: a servo that has lost its supply has forgotten it. */
    if (go && !h->lively) {
        static const uint8_t MOST[HUB_SERVOS] = {254, 254, 254};
        board_servos(out, servo_sync_write(out, ids, (uint8_t)go, SERVO_REG_MOST_ACCELERATION, MOST, 1));
    }
    h->lively = go > 0;
    if (go)
        board_servos(out, servo_sync_write(out, ids, (uint8_t)go, SERVO_REG_GOAL, goals, 8));
    if (off)
        board_servos(out, servo_sync_write(out, loose, (uint8_t)off, SERVO_REG_TORQUE, NONE, 1));
}

static void ask_servos(void) {
    uint8_t ids[HUB_SERVOS], out[16];
    for (int i = 0; i < HUB_SERVOS; i++)
        ids[i] = (uint8_t)(HUB_ON_CAN + 1 + i);
    board_servos(out, servo_sync_read(out, ids, HUB_SERVOS, SERVO_FROM, SERVO_REGISTERS));
}

/* One packet each CHORE_TICKS. `step` is NULL in the last one, which looks at what came back. */
struct hub_step {
    enum { TO_ALL, TO_FOUND, TO_NUMBER, DONE } to;
    uint8_t instruction, at;
    enum { NOTHING, GIVEN, ITS_NUMBER } says; /* what is written: nothing, `value`, its number */
    uint8_t value;
};

/* The lock is open while it takes what it shall keep. */
static const hub_step NUMBER_IT[] = {
    {TO_ALL, SERVO_PING, 0, NOTHING, 0},
    {TO_FOUND, SERVO_WRITE, SERVO_REG_LOCK, GIVEN, 0},
    {TO_FOUND, SERVO_WRITE, SERVO_REG_ID, ITS_NUMBER, 0},
    {TO_NUMBER, SERVO_WRITE, SERVO_REG_LOCK, GIVEN, 1},
    {TO_NUMBER, SERVO_READ, SERVO_REG_ID, GIVEN, 1},
    {DONE, 0, 0, NOTHING, 0},
};
static const hub_step SET_MIDDLE[] = {
    {TO_NUMBER, SERVO_WRITE, SERVO_REG_TORQUE, GIVEN, SERVO_HERE_IS_MIDDLE},
    {TO_NUMBER, SERVO_READ, SERVO_REG_POSITION, GIVEN, 2},
    {DONE, 0, 0, NOTHING, 0},
};

static void begin_chore(hub *h, const hub_step *steps, uint32_t number) {
    h->chore.step = steps;
    h->chore.number = (uint8_t)number;
    h->chore.answers = h->chore.found = 0;
    h->chore.right = false;
    /* The answers to the last question of ask_servos() come first. */
    h->chore.wait = CHORE_TICKS;
}

/* The step that has been taken is the one before `step`. */
static void chore_hears(hub *h, const uint8_t *packet) {
    const uint8_t n = servo_bytes(packet), *data = servo_data(packet);
    if (h->chore.step == NUMBER_IT + 1 && n == 0) {
        h->chore.answers++;
        h->chore.found = servo_id(packet);
    }
    if (h->chore.step->to != DONE || servo_id(packet) != h->chore.number)
        return;
    if (h->chore.step == NUMBER_IT + 5 && n == 1)
        h->chore.right = data[0] == h->chore.number;
    if (h->chore.step == SET_MIDDLE + 2 && n == 2) {
        const int32_t beside = servo_signed(servo_word(data)) - SERVO_MIDDLE;
        h->chore.right = beside >= -SERVO_BESIDE && beside <= SERVO_BESIDE;
    }
}

static void do_chore(hub *h) {
    if (--h->chore.wait)
        return;
    h->chore.wait = CHORE_TICKS;
    const hub_step *s = h->chore.step;
    if (s == NUMBER_IT + 1 && h->chore.answers != 1) {
        h->chore.step = NULL;
        no(h->chore.answers ? "more than one servo is plugged in"
                            : "no servo is understood: plug in one, and only one");
        return;
    }
    if (s->to == DONE) {
        h->chore.step = NULL;
        if (h->chore.right)
            ok();
        else
            no("the servo does not say what it was told: once more");
        return;
    }
    uint8_t out[16];
    const uint8_t value = s->says == ITS_NUMBER ? h->chore.number : s->value;
    const uint8_t to = s->to == TO_ALL ? SERVO_EVERYBODY : s->to == TO_FOUND ? h->chore.found : h->chore.number;
    h->chore.step++;
    if (s->instruction == SERVO_READ)
        board_servos(out, servo_read(out, to, s->at, value));
    else if (s->instruction == SERVO_WRITE)
        board_servos(out, servo_write(out, to, s->at, &value, 1));
    else
        board_servos(out, servo_ping(out, to));
}

void hub_servo_byte(hub *h, uint8_t byte) {
    if (!servo_feed(&h->bus, byte))
        return;
    const uint8_t *packet = h->bus.bytes, *data = servo_data(packet);
    const int joint = servo_id(packet) - 1;
    if (h->chore.step) {
        chore_hears(h, packet);
        return;
    }
    if (!is_servo(joint) || joint >= HUB_JOINTS || servo_bytes(packet) != SERVO_REGISTERS)
        return;
    const int32_t steps = servo_signed(servo_word(data + SERVO_REG_POSITION - SERVO_FROM));
    const joint_can_answer a = {
        .state = servo_code(packet)                    ? JOINT_FAULT
                 : data[SERVO_REG_TORQUE - SERVO_FROM] ? JOINT_RUNNING
                                                       : JOINT_OFF,
        .fault = servo_code(packet),
        .position = (float)(steps - SERVO_MIDDLE) / SERVO_STEPS,
        .bus = (float)data[SERVO_REG_VOLTS - SERVO_FROM] * 0.1f,
        .referenced = true,
        .calibrated = true,
    };
    joint_group_heard(&h->group, joint, &a);
}

/* ------------------------------------------------------------------- lines */

static void add_joint(words *w, int joint) {
    add(w, "joint ");
    add_whole(w, (uint32_t)joint + 1);
}

static bool heard(const hub *h, int i) {
    return h->group.unheard[i] < h->group.config.missing;
}

/* Which one keeps the arm from starting, and why. */
static void cannot_start(const hub *h, uint32_t which) {
    const joint_group *g = &h->group;
    const bool cleared = joint_group_cleared(g);
    if (g->state != JOINT_GROUP_OFF && !cleared) {
        no(g->state == JOINT_GROUP_ON ? "it is on" : "something stopped it: clear");
        return;
    }
    for (int i = 0; i < HUB_JOINTS; i++) {
        if (!(which >> i & 1) || (cleared && g->absent[i]))
            continue;
        const joint_can_answer *a = &g->answer[i];
        const joint_group_member *m = &g->config.member[i];
        const char *why = !heard(h, i)                                         ? " says nothing"
                          : joint_group_calibrating(g, i)                      ? " is being calibrated"
                          : a->state == JOINT_FAULT                            ? " has a fault: clear"
                          : !a->calibrated                                     ? " is not calibrated"
                          : !a->referenced                                     ? " does not know its place: here"
                          : !(a->position >= m->low && a->position <= m->high) ? " is out of its range"
                          : g->clearing[i] || a->state != (cleared && !g->out[i] ? JOINT_RUNNING : JOINT_OFF)
                              ? " is not off yet"
                              : NULL;
        if (why) {
            words w = {0};
            add(&w, "no: ");
            add_joint(&w, i);
            add(&w, why);
            end(&w);
            return;
        }
    }
    /* All of them could: it is held with others than these. */
    no("off first");
}

static void where(const hub *h) {
    static const char *const STATE[] = {"off", "on", "stopped"};
    words w = {0};
    add(&w, "ok ");
    add(&w, h->group.state == JOINT_GROUP_ON && !joint_group_arrived(&h->group) ? "moving" : STATE[h->group.state]);
    for (int i = 0; i < HUB_JOINTS; i++) {
        add(&w, " ");
        if (heard(h, i) && h->group.answer[i].referenced)
            add_tenths(&w, h->group.answer[i].position * DEGREES);
        else
            add(&w, "?");
    }
    end(&w);
}

static void request(hub *h, uint32_t joint, uint8_t operation, uint32_t index, uint32_t value) {
    joint_can_frame f;
    if (operation != JOINT_CAN_DO || index != JOINT_CAN_CALIBRATE ||
        !joint_group_calibrate(&h->group, (int)joint - 1, TAG_LINE, &f))
        joint_can_put_request(&f, (uint8_t)joint, operation, TAG_LINE, (uint16_t)index, value);
    h->waits[joint - 1] = ANSWER_TICKS;
    board_frame(&f);
}

/* `operation` for the joint, whose answer hub_frame() passes on. */
static void ask_joint(hub *h, const char *p, uint8_t operation) {
    uint32_t joint, index, value = 0;
    if (!next_whole(&p, 10, &joint) || joint < 1 || joint > HUB_ON_CAN || !next_whole(&p, 10, &index) ||
        index > 0xffff || (operation != JOINT_CAN_READ && !next_whole(&p, 16, &value)) || !at_end(p))
        no("a joint on CAN, a number, and what to write in hexadecimal");
    else if (h->group.state != JOINT_GROUP_OFF)
        no("only while off");
    else if (!h->proven)
        no(UNPROVEN);
    else
        request(h, joint, operation, index, value);
}

/* What `do J 2 0` has begun, which takes some seconds. */
static void look_at_calibrations(hub *h) {
    for (int i = 0; i < HUB_ON_CAN; i++) {
        const bool now = joint_group_calibrating(&h->group, i);
        const joint_can_answer *a = &h->group.answer[i];
        if (h->calibrates[i] && !now) {
            words w = {0};
            add(&w, "calibration: ");
            add_joint(&w, i);
            if (heard(h, i) && a->state == JOINT_OFF && a->calibrated && !h->gives_up) {
                add(&w, " is done");
            } else {
                add(&w, " has not finished");
                if (heard(h, i) && a->state == JOINT_FAULT) {
                    add(&w, ", fault ");
                    add_whole(&w, a->fault);
                }
            }
            end(&w);
        }
        h->calibrates[i] = now;
    }
    h->gives_up = false;
}

/* What only somebody at the arm can change, or NULL. */
static const char *power_is_out(const hub *h) {
    switch (h->rail.state) {
    case RAIL_SHORTED:
        return "short circuit behind the switch: clear";
    case RAIL_STUCK:
        return "the switch does not open: pull the plug";
    case RAIL_BLIND:
        return "nobody measures the supply";
    default:
        break;
    }
    if (!h->proven)
        return UNPROVEN;
    return h->servos_shorted ? "short circuit at the servos: clear" : NULL;
}

static void power(const hub *h) {
    words w = {0};
    add(&w, "ok supply ");
    add_tenths(&w, (float)h->seen.in_mv * 1e-3f);
    add(&w, " joints ");
    if (h->seen.known)
        add_tenths(&w, (float)h->seen.out_mv * 1e-3f);
    else
        add(&w, "?");
    add(&w, " servos ");
    add_tenths(&w, (float)h->servos_mv * 1e-3f);
    end(&w);
}

static void out_of_range(const joint_group *g, const float *to) {
    for (int i = 0; i < HUB_JOINTS; i++) {
        const joint_group_member *m = &g->config.member[i];
        if (g->absent[i] || (to[i] >= m->low && to[i] <= m->high))
            continue;
        words w = {0};
        add(&w, "no: ");
        add_joint(&w, i);
        add(&w, " goes from ");
        add_tenths(&w, m->low * DEGREES);
        add(&w, " to ");
        add_tenths(&w, m->high * DEGREES);
        end(&w);
        return;
    }
}

static void ask_servo(hub *h, const char *p, const hub_step *steps) {
    uint32_t number;
    if (!next_whole(&p, 10, &number) || !at_end(p) || number <= HUB_ON_CAN || number > HUB_JOINTS)
        no("a servo: 4, 5 or 6");
    else if (h->group.state != JOINT_GROUP_OFF)
        no("only while off");
    else if (h->stop_open)
        no("the stop is pressed");
    else if (power_is_out(h))
        no(power_is_out(h));
    else if (h->chore.step)
        no("a servo is being asked");
    else
        begin_chore(h, steps, number);
}

static void run_line(hub *h) {
    const char *p = h->line;
    joint_group *g = &h->group;
    float to[HUB_JOINTS];
    if (next_word(&p, "go")) {
        int n = 0;
        while (n < HUB_JOINTS && next_number(&p, &to[n]))
            to[n++] /= DEGREES;
        if (n < HUB_JOINTS || !at_end(p)) {
            no("six numbers in degrees");
        } else if (g->state != JOINT_GROUP_ON) {
            no(g->state == JOINT_GROUP_OFF ? "it is off: start"
               : joint_group_cleared(g)    ? "it is held: start"
                                           : "something stopped it: clear");
        } else if (!joint_group_go(g, to)) {
            out_of_range(g, to);
        } else {
            h->travels = true;
            ok();
        }
    } else if (next_word(&p, "here")) {
        int n = 0;
        while (n < HUB_ON_CAN && next_number(&p, &to[n]))
            n++;
        if (n < HUB_ON_CAN || !at_end(p)) {
            no("three numbers in degrees");
        } else if (g->state != JOINT_GROUP_OFF) {
            no("only while off");
        } else if (!h->proven) {
            no(UNPROVEN);
        } else {
            for (int i = 0; i < HUB_ON_CAN; i++)
                request(h, (uint32_t)i + 1, JOINT_CAN_DO, JOINT_CAN_REFERENCE, joint_can_bits(to[i] / DEGREES));
        }
    } else if (next_word(&p, "set")) {
        ask_joint(h, p, JOINT_CAN_WRITE);
    } else if (next_word(&p, "get")) {
        ask_joint(h, p, JOINT_CAN_READ);
    } else if (next_word(&p, "do")) {
        ask_joint(h, p, JOINT_CAN_DO);
    } else if (next_word(&p, "watch")) {
        uint32_t ms;
        if (!next_whole(&p, 10, &ms) || !at_end(p)) {
            no("milliseconds");
        } else {
            g->config.patience_s = ms ? (float)ms * 1e-3f : FOREVER_S;
            ok();
        }
    } else if (next_word(&p, "servo")) {
        ask_servo(h, p, NUMBER_IT);
    } else if (next_word(&p, "middle")) {
        ask_servo(h, p, SET_MIDDLE);
    } else if (next_word(&p, "speed")) {
        uint32_t percent;
        if (!next_whole(&p, 10, &percent) || !at_end(p) || percent < 1 || percent > 100) {
            no("percent, from 1 to 100");
        } else {
            g->pace = (float)percent * 0.01f;
            ok();
        }
    } else if (next_word(&p, "start")) {
        uint32_t which = at_end(p) ? (1u << HUB_JOINTS) - 1 : 0, joint;
        bool sense = true;
        while (sense && !at_end(p)) {
            sense = next_whole(&p, 10, &joint) && joint >= 1 && joint <= HUB_JOINTS;
            which |= sense ? 1u << (joint - 1) : 0;
        }
        if (!sense) {
            no("joints from 1 to 6, or none for all");
        } else if (h->stop_open) {
            no("the stop is pressed");
        } else if (power_is_out(h)) {
            no(power_is_out(h));
        } else if (h->chore.step) {
            no("a servo is being asked");
        } else if (joint_group_start_some(g, which)) {
            h->travels = false;
            ok();
        } else {
            cannot_start(h, which);
        }
    } else if (next_word(&p, "rest") && at_end(p)) {
        if (g->state == JOINT_GROUP_ON) {
            joint_group_rest(g);
            ok();
        } else {
            no("it is not on");
        }
    } else if (next_word(&p, "off") && at_end(p)) {
        joint_group_release(g);
        h->gives_up = true;
        ok();
    } else if (next_word(&p, "clear") && at_end(p)) {
        joint_group_clear(g);
        h->gives_up = true;
        rail_clear(&h->rail);
        h->servos_shorted = false;
        ok();
    } else if (next_word(&p, "where") && at_end(p)) {
        where(h);
    } else if (next_word(&p, "power") && at_end(p)) {
        power(h);
    } else {
        no("here, start, go, speed, rest, off, clear, where, power, watch, servo, middle, do, set or get");
    }
}

void hub_char(hub *h, char c) {
    if (c == '\r')
        return;
    if (c != '\n') {
        if (h->length < sizeof h->line - 1)
            h->line[h->length++] = c;
        else
            h->too_long = true;
        return;
    }
    h->line[h->length] = 0;
    joint_group_alive(&h->group);
    if (h->too_long)
        no("too long");
    else if (h->length)
        run_line(h);
    h->length = 0;
    h->too_long = false;
}

/* --------------------------------------------------------------------- bus */

void hub_frame(hub *h, const joint_can_frame *in) {
    joint_group_hear(&h->group, in);
    const int node = in->id - JOINT_CAN_REPLY;
    if (node < 1 || node > HUB_ON_CAN || in->length != 8 || in->data[1] != TAG_LINE)
        return;
    const uint32_t value =
        (uint32_t)in->data[4] | (uint32_t)in->data[5] << 8 | (uint32_t)in->data[6] << 16 | (uint32_t)in->data[7] << 24;
    h->waits[node - 1] = 0;
    words w = {0};
    add(&w, in->data[0] & JOINT_CAN_REFUSED ? "no: " : "ok ");
    add_joint(&w, node - 1);
    add(&w, " ");
    add_whole(&w, (uint32_t)in->data[2] | (uint32_t)in->data[3] << 8);
    add(&w, in->data[0] & JOINT_CAN_REFUSED ? " refused " : " ");
    add_hex(&w, value);
    end(&w);
}

static void why_stopped(const hub *h) {
    const joint_group *g = &h->group;
    words w = {0};
    add(&w, "stopped: ");
    switch (g->reason) {
    case JOINT_GROUP_SILENCE:
        add(&w, "no line for too long");
        break;
    case JOINT_GROUP_DROPPED:
        add(&w, h->stop_open ? "the stop is pressed" : "no power");
        break;
    default:
        add_joint(&w, g->who);
        if (g->reason == JOINT_GROUP_LOST)
            add(&w, " says nothing");
        if (g->reason == JOINT_GROUP_ASTRAY)
            add(&w, " is held by something");
        if (g->reason == JOINT_GROUP_FAILED) {
            add(&w, " has fault ");
            add_whole(&w, g->answer[g->who].fault);
        }
    }
    end(&w);
}

/* Whether it is found now. Without it the converter would give its limit for good, 3.3 A, and it is made for 3 A. The
 * joints on CAN keep their supply: they hold the arm. */
static bool finds_servos_short(hub *h) {
    const bool low = rail_is_up(&h->rail) && h->seen.out_mv > SERVOS_FED_MV && h->servos_mv < SERVOS_LOW_MV;
    h->servos_low = low && !h->servos_shorted ? h->servos_low + 1 : 0;
    if (h->servos_low < SERVOS_LOW_TICKS)
        return false;
    h->servos_shorted = true;
    return true;
}

bool hub_feeds_servos(const hub *h) {
    return !h->servos_shorted;
}

static void look_at_power(hub *h) {
    const bool found = finds_servos_short(h);
    const char *out = power_is_out(h);
    if (h->rail.state == h->rail_told && !found)
        return;
    h->rail_told = h->rail.state;
    if (out) {
        words w = {0};
        add(&w, "power: ");
        add(&w, out);
        end(&w);
    }
}

static void forget_requests(hub *h) {
    for (int i = 0; i < HUB_ON_CAN; i++)
        if (h->waits[i] && !--h->waits[i]) {
            words w = {0};
            add(&w, "no: ");
            add_joint(&w, i);
            add(&w, " does not answer");
            end(&w);
        }
}

/* A stop that never opens looks like one that nobody presses. */
static void prove_the_stop(hub *h, bool closed) {
    if (closed && h->opened)
        h->proven = true;
    else if (closed && h->closed_for < CLOSED_TICKS)
        h->closed_for++;
    else if (!closed)
        h->opened = h->closed_for == CLOSED_TICKS;
}

/* An arm that is only partly there, such as one joint on a bench, weighs something else: then the springs bear it
 * alone. One that is not heard is where it was last. */
static void bear_the_weight(hub *h) {
    joint_group *g = &h->group;
    float angle[HUB_JOINTS], torque[HUB_JOINTS] = {0};
    bool whole = g->state != JOINT_GROUP_OFF;
    for (int i = 0; i < HUB_JOINTS; i++) {
        angle[i] = g->answer[i].position;
        whole &= !g->absent[i];
    }
    if (whole)
        arm_weight(HUB_LINKS, HUB_JOINTS, angle, torque);
    for (int i = 0; i < HUB_ON_CAN; i++)
        g->feed[i] = torque[i];
}

bool hub_tick(hub *h, const rail_sight *see) {
    joint_group *g = &h->group;
    joint_can_frame out[JOINT_GROUP_MOST];
    h->seen = *see;
    prove_the_stop(h, see->chain);
    rail_sight allowed = *see;
    allowed.chain = see->chain && h->proven;
    const bool power = rail_tick(&h->rail, &allowed);
    const bool opens = !see->chain && !h->stop_open, was_on = g->state == JOINT_GROUP_ON;
    if ((opens || (h->rail.state == RAIL_SHORTED && h->rail_told != RAIL_SHORTED)) && g->state != JOINT_GROUP_OFF) {
        joint_group_drop(g, out);
        board_frame(&out[0]);
    }
    /* Otherwise it is what stopped the arm, and why_stopped() says so. */
    if (opens && !was_on)
        board_say("stop: pressed\n");
    if (see->chain && h->stop_open)
        board_say("stop: released\n");
    h->stop_open = !see->chain;
    look_at_power(h);
    forget_requests(h);
    look_at_calibrations(h);

    bear_the_weight(h);
    const int n = joint_group_tick(g, out);
    for (int i = 0; i < n; i++)
        board_frame(&out[i]);
    if (h->chore.step) {
        do_chore(h);
    } else {
        if (h->ticks % SERVO_TICKS == 0)
            tell_servos(h);
        if (h->ticks % SERVO_TICKS == 1)
            ask_servos();
    }
    h->ticks++;

    if (h->travels && joint_group_arrived(g)) {
        h->travels = false;
        board_say("there\n");
    }
    if (g->state == JOINT_GROUP_STOPPED && h->told != JOINT_GROUP_STOPPED) {
        h->travels = false;
        why_stopped(h);
    }
    h->told = g->state;
    return power;
}

void hub_init(hub *h) {
    *h = (hub){0};
    /* ARM makes sense: the tests start with it. */
    (void)joint_group_init(&h->group, &ARM);
    h->group.pace = SLOW_PERCENT * 0.01f;
}
