#include "foc.h"

float foc_abs(float x) {
    return x < 0 ? -x : x;
}

float foc_clamp(float x, float low, float high) {
    return x < low ? low : x > high ? high : x;
}

float foc_sqrt(float x) {
    if (!(x > 0)) {
        return 0;
    }
    union {
        float f;
        uint32_t u;
    } guess = {x};
    /* Half the exponent is right within 4 %, and each step squares the error. */
    guess.u = (guess.u >> 1) + 0x1fbd1df5u;
    float y = guess.f;
    y = 0.5f * (y + x / y);
    y = 0.5f * (y + x / y);
    return 0.5f * (y + x / y);
}

float foc_decay(float x) {
    /* e^x = (e^(x/64))^64 */
    float y = foc_clamp(x, -20.0f, 0.0f) / 64.0f;
    y = 1.0f + y * (1.0f + y * (0.5f + y * (1.0f / 6 + y * (1.0f / 24 + y * (1.0f / 120)))));
    for (int i = 0; i < 6; i++) {
        y *= y;
    }
    return y;
}

foc_angle foc_sincos(uint32_t turn) {
    /* The nearest quarter, and what is left of it: at most an eighth of a turn. */
    uint32_t quarter = (turn + 0x20000000u) >> 30;
    float x = (float)(int32_t)(turn - (quarter << 30)) * (FOC_TAU / FOC_TURN);
    float y = x * x;
    float s = x * (1.0f - y * (1.0f / 6 - y * (1.0f / 120 - y * (1.0f / 5040))));
    float c = 1.0f - y * (0.5f - y * (1.0f / 24 - y * (1.0f / 720 - y * (1.0f / 40320))));
    switch (quarter) {
    case 0:
        return (foc_angle){s, c};
    case 1:
        return (foc_angle){c, -s};
    case 2:
        return (foc_angle){-s, -c};
    default:
        return (foc_angle){-c, s};
    }
}

uint32_t foc_turn(float radians) {
    float x = foc_clamp(radians * (FOC_TURN / FOC_TAU), -2147483648.0f, 2147483520.0f);
    return (uint32_t)(int32_t)x;
}

foc_ab foc_clarke(float u, float v, float w) {
    return (foc_ab){(2.0f * u - v - w) * (1.0f / 3), (v - w) * 0.577350269f};
}

void foc_unclarke(foc_ab x, float out[3]) {
    out[0] = x.a;
    out[1] = -0.5f * x.a + 0.866025404f * x.b;
    out[2] = -0.5f * x.a - 0.866025404f * x.b;
}

foc_dq foc_park(foc_ab x, foc_angle at) {
    return (foc_dq){x.a * at.cos + x.b * at.sin, x.b * at.cos - x.a * at.sin};
}

foc_ab foc_unpark(foc_dq x, foc_angle at) {
    return (foc_ab){x.d * at.cos - x.q * at.sin, x.d * at.sin + x.q * at.cos};
}

void foc_modulate(foc_ab volts, float bus, float duty[3]) {
    float v[3];
    foc_unclarke(volts, v);
    float low = v[0], high = v[0];
    for (int i = 1; i < 3; i++) {
        low = v[i] < low ? v[i] : low;
        high = v[i] > high ? v[i] : high;
    }
    float middle = 0.5f * (low + high);
    for (int i = 0; i < 3; i++) {
        duty[i] = foc_clamp(0.5f + (v[i] - middle) / bus, 0.0f, 1.0f);
    }
}

foc_tuning foc_tune(float ohms, float henries, float period_s, float delay) {
    float root = 1.0f + foc_sqrt(delay), g = 1.0f / (root * root);
    float leak = 1.0f - foc_decay(-ohms * period_s / henries);
    return (foc_tuning){g * ohms / leak, leak};
}

foc_dq foc_loop_wants(const foc_loop *l, const foc_tuning *t, foc_dq error, foc_dq ahead) {
    return (foc_dq){t->gain * error.d + l->integral.d + ahead.d, t->gain * error.q + l->integral.q + ahead.q};
}

void foc_loop_got(foc_loop *l, const foc_tuning *t, foc_dq applied, foc_dq ahead, foc_angle turning) {
    float d = applied.d - ahead.d - l->integral.d, q = applied.q - ahead.q - l->integral.q;
    float along = 1.0f - (1.0f - t->leak) * turning.cos, across = (1.0f - t->leak) * turning.sin;
    l->integral.d += along * d - across * q;
    l->integral.q += along * q + across * d;
}

foc_dq foc_limit(foc_dq x, float most) {
    if (x.d * x.d + x.q * x.q <= most * most) {
        return x;
    }
    float d = foc_clamp(x.d, -most, most);
    float q = foc_sqrt(most * most - d * d);
    return (foc_dq){d, x.q < 0 ? -q : q};
}

void foc_tracker_init(foc_tracker *t, float hertz, float period_s, uint32_t at) {
    /* Both poles of the error at `pole`: follow = 1 - pole^2, pull = (1 - pole)^2 / T. */
    float pole = foc_decay(-FOC_TAU * hertz * period_s);
    t->follow = 1.0f - pole * pole;
    t->pull = (1.0f - pole) * (1.0f - pole) * (FOC_TAU / FOC_TURN) / period_s;
    t->step = period_s * (FOC_TURN / FOC_TAU);
    /* The nearest turn to zero. */
    t->at = (int32_t)at;
    t->speed = 0;
}

void foc_tracker_move(foc_tracker *t) {
    t->at += (int32_t)foc_clamp(t->speed * t->step, -2.0e9f, 2.0e9f);
}

float foc_tracker_error(const foc_tracker *t, uint32_t reading) {
    return (float)(int32_t)(reading - (uint32_t)t->at) * (FOC_TAU / FOC_TURN);
}

void foc_tracker_correct(foc_tracker *t, uint32_t reading) {
    float error = (float)(int32_t)(reading - (uint32_t)t->at);
    t->at += (int32_t)(t->follow * error);
    t->speed += t->pull * error;
}

float foc_turns(int64_t difference) {
    int32_t whole = (int32_t)(difference >> 32);
    return (float)whole + (float)(uint32_t)difference * (1.0f / FOC_TURN);
}
