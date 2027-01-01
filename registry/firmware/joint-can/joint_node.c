#include "joint_node.h"

#define MARK 0x324e4a4eu /* "NJN2": another layout gets another one */

/* ------------------------------------------------------------- parameters */

/* The first five can be written, and so can what lies in a calibration. */
typedef enum { FLOAT, BOOL, CHOICE, WHOLE, NODE, REST, LIVE, SHORT, SIGN, ANGLE, TIMES, SEEN } place;

typedef struct {
    uint16_t index;
    uint8_t where;
    uint16_t offset;
    float low, high; /* high 0: no more than the firmware was built with */
    char unit[8], name[24];
} parameter;

#define OF(field) (uint16_t) offsetof(joint_config, field)
#define IN(field) (uint16_t) offsetof(joint_node, field)
#define FOUND(field) (uint16_t)(offsetof(joint, motor) + offsetof(joint_calibration, field))
#define NOW(field) (uint16_t) offsetof(joint, field)

#define WRITABLE 29
#define BRAKE_WEAK 27
/* Indices never change their meaning. */
static const parameter ALL[] = {
    {1, NODE, IN(number), 1, JOINT_CAN_NODES, "", "node"},
    {2, FLOAT, OF(amps_max), 0.1f, 0, "A", "amps_max"},
    {3, FLOAT, OF(torque_max), 0.001f, 1e5f, "Nm", "torque_max"},
    {4, FLOAT, OF(speed_max), 0.01f, 1e4f, "rad/s", "speed_max"},
    {5, FLOAT, OF(low), -1000, 1000, "rad", "low"},
    {6, FLOAT, OF(high), -1000, 1000, "rad", "high"},
    {7, FLOAT, OF(patience_s), 0.001f, 10, "s", "patience"},
    {8, CHOICE, OF(silent), JOINT_COAST, JOINT_BRAKE, "", "silent"},
    {9, CHOICE, OF(failed), JOINT_COAST, JOINT_BRAKE, "", "failed"},
    {10, FLOAT, OF(damping), 0, 1e5f, "Nm s/rad", "damping"},
    {11, FLOAT, OF(hold_kp), 0, 1e5f, "Nm/rad", "hold_kp"},
    {12, FLOAT, OF(hold_kd), 0, 1e5f, "Nm s/rad", "hold_kd"},
    {13, FLOAT, OF(ratio), 0.01f, 1e4f, "", "ratio"},
    {14, BOOL, OF(reversed), 0, 1, "", "reversed"},
    {15, FLOAT, OF(kt), 1e-4f, 100, "Nm/A", "kt"},
    {16, FLOAT, OF(volts_min), 1, 1000, "V", "volts_min"},
    {17, FLOAT, OF(volts_soft), 1, 1000, "V", "volts_soft"},
    {18, FLOAT, OF(volts_max), 1, 0, "V", "volts_max"},
    {19, FLOAT, OF(board_warm), 0, 200, "C", "board_warm"},
    {20, FLOAT, OF(board_hot), 0, 0, "C", "board_hot"},
    {21, FLOAT, OF(motor_warm), 0, 250, "C", "motor_warm"},
    {22, FLOAT, OF(motor_hot), 0, 0, "C", "motor_hot"},
    {23, FLOAT, OF(calibration_amps), 0.1f, 1000, "A", "calibration_amps"},
    {24, FLOAT, OF(encoder_hertz), 10, 5000, "Hz", "encoder_hertz"},
    {25, NODE, IN(wakes_at_rest), 0, 1, "", "wakes_at_rest"},
    {26, REST, IN(rest), -1000, 1000, "rad", "rest"},
    {BRAKE_WEAK, NODE, IN(brake_weak), 0, 1, "", "brake_weak"},
    {28, WHOLE, OF(output), 0, 2, "", "output_encoder"},
    {29, REST, IN(output_zero), -1, 1, "turn", "output_zero"},
    /* What a calibration has found. */
    {64, LIVE, FOUND(ohms), 0, 100, "ohm", "ohms"},
    {65, LIVE, FOUND(henries), 0, 1, "H", "henries"},
    {66, SHORT, FOUND(poles), 0, 1000, "", "pole_pairs"},
    {67, SIGN, FOUND(direction), -1, 1, "", "encoder_direction"},
    {68, ANGLE, FOUND(offset), 0, 4294967296.0f, "", "encoder_offset"},
    {69, LIVE, FOUND(dead_s), 0, 1e-4f, "s", "dead_time"},
    /* What the joint measures. */
    {80, LIVE, NOW(amps.q), 0, 0, "A", "amps"},
    {81, LIVE, NOW(amps.d), 0, 0, "A", "amps_along"},
    {82, LIVE, NOW(amps_allowed), 0, 0, "A", "amps_allowed"},
    {83, LIVE, NOW(motor_c), 0, 0, "C", "motor"},
    {86, LIVE, NOW(board_c), 0, 0, "C", "board"},
    {87, SEEN, IN(brake_ohms), 0, 0, "ohm", "brake"},
    /* Since the start. */
    {84, TIMES, IN(saved), 0, 0, "", "saved"},
    {85, TIMES, IN(unsaved), 0, 0, "", "not_saved"},
};
#define COUNT (sizeof ALL / sizeof *ALL)

static const parameter *find(uint16_t index) {
    for (unsigned i = 0; i < COUNT; i++) {
        if (ALL[i].index == index) {
            return &ALL[i];
        }
    }
    return 0;
}

static bool is_found(const parameter *p) {
    return p->index >= 64 && p->index <= 69;
}

static bool is_whole(const parameter *p) {
    return p->where == BOOL || p->where == CHOICE || p->where == SHORT || p->where == ANGLE || p->where == NODE ||
           p->where == TIMES || p->where == WHOLE;
}

static float highest(const joint_node *n, const parameter *p) {
    return p->high != 0 || p->where > REST ? p->high : *(const float *)((const char *)&n->made + p->offset);
}

/* As it goes over the bus. */
static uint32_t value(const joint_node *n, const parameter *p) {
    const char *config = (const char *)&n->joint->config + p->offset;
    const char *live = (const char *)n->joint + p->offset;
    switch (p->where) {
    case FLOAT:
        return joint_can_bits(*(const float *)config);
    case BOOL:
        return *(const bool *)config;
    case CHOICE:
        return (uint32_t) * (const joint_reaction *)config;
    case NODE:
    case TIMES:
        return *(const uint32_t *)((const char *)n + p->offset);
    case WHOLE:
        return *(const uint32_t *)config;
    case REST:
    case SEEN:
        return joint_can_bits(*(const float *)((const char *)n + p->offset));
    case SHORT:
        return *(const uint16_t *)live;
    case SIGN:
        return joint_can_bits((float)*(const int8_t *)live);
    case LIVE:
        return joint_can_bits(*(const float *)live);
    default:
        return *(const uint32_t *)live;
    }
}

static bool within(const joint_node *n, const parameter *p, uint32_t bits) {
    if (p->where == ANGLE) {
        return true;
    }
    if (is_whole(p)) {
        return bits >= (uint32_t)p->low && bits <= (uint32_t)p->high;
    }
    float x = joint_can_number(bits);
    return x >= p->low && x <= highest(n, p);
}

static void set(joint_node *n, joint_config *c, const parameter *p, uint32_t bits) {
    char *at = (char *)c + p->offset;
    switch (p->where) {
    case FLOAT:
        *(float *)at = joint_can_number(bits);
        break;
    case BOOL:
        *(bool *)at = bits != 0;
        break;
    case CHOICE:
        *(joint_reaction *)at = (joint_reaction)bits;
        break;
    case NODE:
        *(uint32_t *)((char *)n + p->offset) = bits;
        break;
    case WHOLE:
        *(uint32_t *)at = bits;
        break;
    default:
        *(float *)((char *)n + p->offset) = joint_can_number(bits);
        break;
    }
}

/* Into what waits for JOINT_CAN_RESTORE. */
static void give(joint_node *n, const parameter *p, uint32_t bits) {
    char *at = (char *)&n->given + (p->offset - offsetof(joint, motor));
    switch (p->where) {
    case SHORT:
        *(uint16_t *)at = (uint16_t)bits;
        break;
    case SIGN: {
        float x = joint_can_number(bits);
        *(int8_t *)at = (int8_t)(x > 0 ? 1 : x < 0 ? -1 : 0);
        break;
    }
    case ANGLE:
        *(uint32_t *)at = bits;
        break;
    default:
        *(float *)at = joint_can_number(bits);
        break;
    }
}

/* 0, or why not. */
static uint32_t write(joint_node *n, const parameter *p, uint32_t bits) {
    if (p->where > REST && !is_found(p)) {
        return JOINT_CAN_READ_ONLY;
    }
    /* A brake that is weak is a fault itself. */
    if (n->joint->state != JOINT_OFF && !(p->index == BRAKE_WEAK && n->joint->state == JOINT_FAULT)) {
        return JOINT_CAN_NOT_NOW;
    }
    if (!within(n, p, bits)) {
        return JOINT_CAN_RANGE;
    }
    if (is_found(p)) {
        give(n, p, bits);
        return 0;
    }
    joint_config c = n->joint->config;
    set(n, &c, p, bits);
    if (p->index == BRAKE_WEAK) {
        n->save = true;
        return 0;
    }
    return joint_configure(n->joint, &c) ? 0 : JOINT_CAN_RANGE;
}

/* ------------------------------------------------------------------ frames */

static void answer(const joint_node *n, joint_can_frame *out) {
    const joint *j = n->joint;
    joint_can_answer a = {
        .state = (uint8_t)j->state,
        .counter = n->counter,
        .fault = (uint8_t)j->fault,
        .position = j->position,
        .speed = j->speed,
        .torque = j->torque,
        .bus = j->bus,
        .winding = (int8_t)foc_clamp(j->winding_c, -128, 127),
        .board = (int8_t)foc_clamp(j->board_c, -128, 127),
        .referenced = j->referenced,
        .calibrated = j->motor.valid,
        .warm = j->amps_allowed < 0.99f * j->config.amps_max,
        .refused = n->refused,
    };
    joint_can_put_answer(out, (uint8_t)n->number, &a);
}

static bool command(joint_node *n, const joint_can_frame *in, joint_can_frame *out) {
    joint_can_command c;
    if (!joint_can_get_command(in, &c)) {
        return false;
    }
    bool fresh = !n->heard || c.counter != n->counter;
    n->heard = true;
    n->counter = c.counter;
    n->moves = c.kind != JOINT_CAN_OFF;
    n->called |= n->moves;
    n->holds = false;
    if (c.kind == JOINT_CAN_OFF) {
        n->refused = !joint_order(n->joint, &(joint_command){.kind = JOINT_COMMAND_OFF});
    } else if (fresh) {
        joint_command order = {
            .kind = JOINT_COMMAND_TORQUE,
            .position = c.position,
            .speed = c.speed,
            .kp = c.kp,
            .kd = c.kd,
            .torque = c.torque,
            .limit = c.limit,
        };
        if (c.kind == JOINT_CAN_HELD) {
            n->held = order;
            n->holds = true;
        } else {
            n->refused = !joint_order(n->joint, &order);
        }
    }
    answer(n, out);
    return true;
}

static void put32(uint8_t *at, uint32_t x) {
    for (int i = 0; i < 4; i++) {
        at[i] = (uint8_t)(x >> 8 * i);
    }
}

static uint32_t act(joint_node *n, uint16_t what, uint32_t bits) {
    joint *j = n->joint;
    switch (what) {
    case JOINT_CAN_CLEAR:
        if (j->state != JOINT_FAULT) {
            return JOINT_CAN_NOT_NOW;
        }
        joint_clear(j);
        return 0;
    case JOINT_CAN_CALIBRATE:
        if (!joint_calibrate(j)) {
            return JOINT_CAN_NOT_NOW;
        }
        n->calibrating = true;
        return 0;
    case JOINT_CAN_REFERENCE: {
        float at = joint_can_number(bits);
        if (!(foc_abs(at) <= 1000)) {
            return JOINT_CAN_RANGE;
        }
        return joint_reference(j, at, n->zero_turn) ? 0 : JOINT_CAN_NOT_NOW;
    }
    case JOINT_CAN_ZERO_HERE:
        if ((j->config.output && n->steady == 0) || !joint_reference(j, 0, j->reading)) {
            return JOINT_CAN_NOT_NOW;
        }
        n->zero_turn = j->reading;
        n->output_zero = j->config.output ? foc_turns(n->output_turn) : -1;
        n->save = true;
        return 0;
    case JOINT_CAN_SAVE:
        /* The flash may hold up the processor. */
        if (j->state != JOINT_OFF) {
            return JOINT_CAN_NOT_NOW;
        }
        n->save = true;
        return 0;
    case JOINT_CAN_RESTORE:
        if (j->state != JOINT_OFF) {
            return JOINT_CAN_NOT_NOW;
        }
        if (!joint_restore(j, &n->given)) {
            return JOINT_CAN_RANGE;
        }
        n->save = true;
        return 0;
    default:
        return JOINT_CAN_UNKNOWN;
    }
}

static bool request(joint_node *n, const joint_can_frame *in, joint_can_frame *out) {
    if (in->length != 8) {
        return false;
    }
    uint8_t operation = in->data[0];
    uint16_t index = (uint16_t)(in->data[2] | in->data[3] << 8);
    uint32_t bits = 0, wrong = 0;
    for (int i = 0; i < 4; i++) {
        bits |= (uint32_t)in->data[4 + i] << 8 * i;
    }
    *out = (joint_can_frame){.id = (uint16_t)(in->id - JOINT_CAN_REQUEST + JOINT_CAN_REPLY), .length = 8};
    const parameter *p = operation == JOINT_CAN_DO ? 0 : find(index);
    if (operation == JOINT_CAN_DO) {
        wrong = act(n, index, bits);
    } else if (!p || operation < JOINT_CAN_READ || operation > JOINT_CAN_DESCRIBE) {
        wrong = JOINT_CAN_UNKNOWN;
    } else if (operation == JOINT_CAN_WRITE) {
        wrong = write(n, p, bits);
        bits = is_found(p) ? bits : value(n, p);
    } else if (operation == JOINT_CAN_READ) {
        bits = value(n, p);
    } else {
        out->length = 48;
        bits = 0;
        out->data[4] = is_whole(p) ? JOINT_CAN_WHOLE : JOINT_CAN_NUMBER;
        out->data[5] = p->where <= REST || is_found(p);
        put32(out->data + 8, joint_can_bits(p->low));
        put32(out->data + 12, joint_can_bits(highest(n, p)));
        for (unsigned i = 0; i < sizeof p->unit; i++) {
            out->data[16 + i] = (uint8_t)p->unit[i];
        }
        for (unsigned i = 0; i < sizeof p->name; i++) {
            out->data[24 + i] = (uint8_t)p->name[i];
        }
    }
    out->data[0] = (uint8_t)(operation | (wrong ? JOINT_CAN_REFUSED : 0));
    out->data[1] = in->data[1];
    out->data[2] = in->data[2];
    out->data[3] = in->data[3];
    if (out->length == 8) {
        put32(out->data + 4, wrong ? wrong : bits);
    }
    return true;
}

bool joint_node_hear(joint_node *n, const joint_can_frame *in, joint_can_frame *out) {
    if (in->id == JOINT_CAN_STOP || in->id == JOINT_CAN_STOP + n->number) {
        n->moves = n->holds = false;
        joint_stop(n->joint);
        return false;
    }
    uint8_t counter;
    if (joint_can_get_beat(in, &counter)) {
        if (n->holds && counter == n->counter) {
            n->refused = !joint_order(n->joint, &n->held);
        }
        n->holds = false;
        return false;
    }
    if (in->id == JOINT_CAN_COMMAND + n->number) {
        return command(n, in, out);
    }
    if (in->id == JOINT_CAN_REQUEST + n->number) {
        return request(n, in, out);
    }
    return false;
}

bool joint_node_calibrates(joint_node *n, const joint_can_frame *in) {
    if (in->id != JOINT_CAN_REQUEST + n->number || in->length != 8 || in->data[0] != JOINT_CAN_DO ||
        in->data[2] != JOINT_CAN_CALIBRATE || in->data[3] != 0 || n->joint->state != JOINT_OFF) {
        return false;
    }
    n->called = n->moves = true;
    return true;
}

bool joint_node_speaks(joint_node *n, joint_can_frame *out) {
    joint *j = n->joint;
    if (n->wakes_at_rest && !n->rested && joint_reference(j, n->rest, n->zero_turn)) {
        n->rested = true;
    }
    if (n->calibrating && j->state != JOINT_CALIBRATING) {
        n->calibrating = false;
        n->save = n->save || j->motor.valid;
    }
    if (j->state != JOINT_FAULT) {
        n->told = false;
        return false;
    }
    if (n->told) {
        return false;
    }
    n->told = true;
    answer(n, out);
    return true;
}

/* ------------------------------------------------------- an encoder behind the gear */

#define BLIND 10 /* readings in a row that are none */
#define STEADY 4 /* that are, before they count after waking up */
#define ASTRAY 3 /* that disagree with the encoder on the rotor */

/* What the encoder behind the gear says, rad, within the range of the joint. */
static float told(const joint_node *n) {
    const joint_config *c = &n->joint->config;
    int32_t turn = (int32_t)(n->output_turn - (uint32_t)(int64_t)(n->output_zero * 4294967296.0f));
    float middle = (c->low + c->high) * 0.5f;
    float at = foc_turns(turn) * FOC_TAU * (c->output == 2 ? -1.0f : 1.0f);
    return at < middle - FOC_TAU / 2 ? at + FOC_TAU : at > middle + FOC_TAU / 2 ? at - FOC_TAU : at;
}

void joint_node_output(joint_node *n, bool ok, uint32_t turn) {
    joint *j = n->joint;
    const joint_config *c = &j->config;
    n->output_turn = ok ? turn : n->output_turn;
    n->steady = !ok ? 0 : n->steady < STEADY ? n->steady + 1 : STEADY;
    n->blind = ok ? 0 : n->blind < BLIND ? n->blind + 1 : BLIND;
    /* Before anybody has said where its 0 is, a joint may still lie on the bench, without a gear. */
    if (!c->output || n->output_zero < 0 || j->state == JOINT_CALIBRATING) {
        n->astray = 0;
        return;
    }
    if (n->blind == BLIND) {
        joint_doubt(j);
    }
    if (n->steady < STEADY || !j->seen || !j->motor.valid) {
        return;
    }
    const float at = told(n);
    const bool woke = !j->referenced;
    /* In more than a turn there are two places that look the same from here. */
    if (woke && (c->high - c->low > FOC_TAU || !joint_reference(j, at, n->zero_turn))) {
        return;
    }
    float off = (j->position - at) / FOC_TAU;
    off -= (float)(int32_t)(off + (off < 0 ? -0.5f : 0.5f));
    /* The rotor says where the joint is within one of its turns: what is half of that off could as well be the next
     * one, so a quarter is the most that can be believed. */
    if (foc_abs(off) * c->ratio < 0.25f) {
        n->astray = 0;
        return;
    }
    j->referenced = !woke;
    n->astray = n->astray < ASTRAY ? n->astray + 1 : ASTRAY;
    if (n->astray == ASTRAY) {
        joint_doubt(j);
    }
}

/* ------------------------------------------------------------------- flash */

/* CRC-32 of IEEE 802.3 over everything before `check`. */
static uint32_t check(const joint_stored *s) {
    const uint8_t *at = (const uint8_t *)s;
    uint32_t crc = 0xffffffffu;
    for (unsigned i = 0; i < offsetof(joint_stored, check); i++) {
        crc ^= at[i];
        for (int k = 0; k < 8; k++) {
            crc = crc >> 1 ^ (crc & 1 ? 0xedb88320u : 0);
        }
    }
    return ~crc;
}

void joint_node_store(const joint_node *n, joint_stored *out) {
    /* Byte by byte, so that what lies between the fields is 0 as well. */
    for (unsigned i = 0; i < sizeof *out; i++) {
        ((uint8_t *)out)[i] = 0;
    }
    out->mark = MARK;
    out->zero_turn = n->zero_turn;
    out->used = WRITABLE;
    for (unsigned i = 0; i < WRITABLE; i++) {
        out->settings[i] = value(n, &ALL[i]);
    }
    const joint_calibration *m = &n->joint->motor;
    out->motor.ohms = m->ohms;
    out->motor.henries = m->henries;
    out->motor.dead_s = m->dead_s;
    out->motor.offset = m->offset;
    out->motor.poles = m->poles;
    out->motor.direction = m->direction;
    out->motor.valid = m->valid;
    for (int i = 0; i < JOINT_BINS; i++) {
        out->motor.bent[i] = m->bent[i];
    }
    out->check = check(out);
}

bool joint_node_init(joint_node *n, joint *j, const joint_config *config, uint8_t number, const joint_stored *stored) {
    *n = (joint_node){.joint = j, .made = *config, .number = number, .output_zero = -1};
    joint_init(j, config, 0);
    if (!stored || stored->mark != MARK || stored->check != check(stored) || stored->used > WRITABLE) {
        return false;
    }
    joint_config c = *config;
    joint_node with = *n;
    for (unsigned i = 0; i < stored->used; i++) {
        /* What the firmware was built with is right even outside of the range. */
        if (!within(n, &ALL[i], stored->settings[i]) && stored->settings[i] != value(n, &ALL[i])) {
            return false;
        }
        set(&with, &c, &ALL[i], stored->settings[i]);
    }
    if (!joint_sane(&c)) {
        return false;
    }
    *n = with;
    n->zero_turn = stored->zero_turn;
    joint_init(j, &c, &stored->motor);
    return true;
}
