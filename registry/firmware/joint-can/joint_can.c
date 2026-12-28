#include "joint_can.h"

uint32_t joint_can_bits(float x) {
    union {
        float f;
        uint32_t u;
    } both = {x};
    return both.u;
}

float joint_can_number(uint32_t bits) {
    union {
        uint32_t u;
        float f;
    } both = {bits};
    return both.f;
}

static void put16(uint8_t *at, uint16_t x) {
    at[0] = (uint8_t)x;
    at[1] = (uint8_t)(x >> 8);
}

static void put32(uint8_t *at, uint32_t x) {
    put16(at, (uint16_t)x);
    put16(at + 2, (uint16_t)(x >> 16));
}

static uint16_t get16(const uint8_t *at) {
    return (uint16_t)(at[0] | at[1] << 8);
}

static uint32_t get32(const uint8_t *at) {
    return get16(at) | (uint32_t)get16(at + 2) << 16;
}

/* To the nearest step. What is no number becomes 0. */
static int32_t steps(float x, float per_unit, float low, float high) {
    float y = x * per_unit;
    if (!(y >= low || y <= high)) {
        return 0;
    }
    y = y < low ? low : y > high ? high : y;
    return (int32_t)(y < 0 ? y - 0.5f : y + 0.5f);
}

static void put_signed(uint8_t *at, float x, float per_unit) {
    put16(at, (uint16_t)steps(x, per_unit, -32767, 32767));
}

static void put_unsigned(uint8_t *at, float x, float per_unit) {
    put16(at, (uint16_t)steps(x, per_unit, 0, 65535));
}

static float get_signed(const uint8_t *at, float unit) {
    return (float)(int16_t)get16(at) * unit;
}

/* 2147 rad to either side, the highest that a float has below 2^31. */
static void put_position(uint8_t *at, float x) {
    put32(at, (uint32_t)steps(x, 1e6f, -2147483520.0f, 2147483520.0f));
}

static float get_position(const uint8_t *at) {
    return (float)(int32_t)get32(at) * 1e-6f;
}

void joint_can_put_command(joint_can_frame *f, uint8_t node, const joint_can_command *c) {
    *f = (joint_can_frame){.id = (uint16_t)(JOINT_CAN_COMMAND + node), .length = 16};
    f->data[0] = (uint8_t)((c->kind & 15) | (c->counter & 15) << 4);
    f->data[1] = JOINT_CAN_VERSION;
    put_position(f->data + 2, c->position);
    put_signed(f->data + 6, c->speed, 100);
    put_signed(f->data + 8, c->torque, 100);
    put_unsigned(f->data + 10, c->limit, 100);
    put_unsigned(f->data + 12, c->kp, 10);
    put_unsigned(f->data + 14, c->kd, 100);
}

bool joint_can_get_command(const joint_can_frame *f, joint_can_command *c) {
    if (f->length != 16 || f->data[1] != JOINT_CAN_VERSION || (f->data[0] & 15) > JOINT_CAN_HELD) {
        return false;
    }
    *c = (joint_can_command){
        .kind = f->data[0] & 15,
        .counter = f->data[0] >> 4,
        .position = get_position(f->data + 2),
        .speed = get_signed(f->data + 6, 0.01f),
        .torque = get_signed(f->data + 8, 0.01f),
        .limit = (float)get16(f->data + 10) * 0.01f,
        .kp = (float)get16(f->data + 12) * 0.1f,
        .kd = (float)get16(f->data + 14) * 0.01f,
    };
    return true;
}

void joint_can_put_beat(joint_can_frame *f, uint8_t counter) {
    *f = (joint_can_frame){.id = JOINT_CAN_BEAT, .length = 2, .data = {counter & 15, JOINT_CAN_VERSION}};
}

bool joint_can_get_beat(const joint_can_frame *f, uint8_t *counter) {
    if (f->id != JOINT_CAN_BEAT || f->length != 2 || f->data[1] != JOINT_CAN_VERSION) {
        return false;
    }
    *counter = f->data[0] & 15;
    return true;
}

void joint_can_put_answer(joint_can_frame *f, uint8_t node, const joint_can_answer *a) {
    *f = (joint_can_frame){.id = (uint16_t)(JOINT_CAN_ANSWER + node), .length = 16};
    f->data[0] = (uint8_t)((a->state & 15) | (a->counter & 15) << 4);
    f->data[1] = a->fault;
    put_position(f->data + 2, a->position);
    put_signed(f->data + 6, a->speed, 100);
    put_signed(f->data + 8, a->torque, 100);
    put_unsigned(f->data + 10, a->bus, 100);
    f->data[12] = (uint8_t)a->winding;
    f->data[13] = (uint8_t)a->board;
    f->data[14] = (uint8_t)(a->referenced | a->calibrated << 1 | a->warm << 2 | a->refused << 3);
    f->data[15] = JOINT_CAN_VERSION;
}

bool joint_can_get_answer(const joint_can_frame *f, joint_can_answer *a) {
    if (f->length != 16 || f->data[15] != JOINT_CAN_VERSION) {
        return false;
    }
    *a = (joint_can_answer){
        .state = f->data[0] & 15,
        .counter = f->data[0] >> 4,
        .fault = f->data[1],
        .position = get_position(f->data + 2),
        .speed = get_signed(f->data + 6, 0.01f),
        .torque = get_signed(f->data + 8, 0.01f),
        .bus = (float)get16(f->data + 10) * 0.01f,
        .winding = (int8_t)f->data[12],
        .board = (int8_t)f->data[13],
        .referenced = f->data[14] & 1,
        .calibrated = f->data[14] >> 1 & 1,
        .warm = f->data[14] >> 2 & 1,
        .refused = f->data[14] >> 3 & 1,
    };
    return true;
}

void joint_can_put_request(joint_can_frame *f, uint8_t node, uint8_t operation, uint8_t tag, uint16_t index,
                           uint32_t value) {
    *f = (joint_can_frame){.id = (uint16_t)(JOINT_CAN_REQUEST + node), .length = 8, .data = {operation, tag}};
    put16(f->data + 2, index);
    put32(f->data + 4, value);
}
