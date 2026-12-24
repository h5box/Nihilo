#include "foc.h"

/* All of it runs in every period. Behind a flash with wait states the core would spend half of the period waiting:
 * these functions stand in RAM where the linker script knows `.ramcode`. */
#if defined(__clang__) && defined(__arm__)
#pragma clang section text = ".ramcode"
#endif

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
