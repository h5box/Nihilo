/* foc.h - the mathematics of a current loop, in portable C without a library.
 *
 * Amplitudes are those of a phase: a vector of 10 A means that each phase carries a sine
 * with a peak of 10 A, and the power is 3/2 (vd id + vq iq). The d axis lies on the north
 * pole of the rotor, q a quarter of an electrical turn ahead of it.
 *
 * Angles are fractions of a turn in 32 bits, so that they wrap by themselves and an angle
 * times the number of pole pairs is exact. */
#ifndef FOC_H
#define FOC_H

#include <stdbool.h>
#include <stdint.h>

/* What is a few instructions long does not pay for a call twenty thousand times a second, whatever the compiler
 * thinks of its size. */
#define FOC_INLINE static inline __attribute__((always_inline))

#define FOC_TAU 6.28318531f
/* One turn in units of 32 bits. */
#define FOC_TURN 4294967296.0f

typedef struct {
    float a, b;
} foc_ab;

typedef struct {
    float d, q;
} foc_dq;

typedef struct {
    float sin, cos;
} foc_angle;

FOC_INLINE float foc_abs(float x) {
    return x < 0 ? -x : x;
}
FOC_INLINE float foc_clamp(float x, float low, float high) {
    return x < low ? low : x > high ? high : x;
}
float foc_sqrt(float x);
/* e to the power of x, for x from -20 to 0. */
float foc_decay(float x);
/* Off by less than 1e-6. */
foc_angle foc_sincos(uint32_t turn);
/* Radians, within half a turn, to the units of an angle. */
FOC_INLINE uint32_t foc_turn(float radians) {
    float x = foc_clamp(radians * (FOC_TURN / FOC_TAU), -2147483648.0f, 2147483520.0f);
    return (uint32_t)(int32_t)x;
}

/* Three phase quantities; what all three have in common falls away. */
FOC_INLINE foc_ab foc_clarke(float u, float v, float w) {
    return (foc_ab){(2.0f * u - v - w) * (1.0f / 3), (v - w) * 0.577350269f};
}
FOC_INLINE void foc_unclarke(foc_ab x, float out[3]) {
    out[0] = x.a;
    out[1] = -0.5f * x.a + 0.866025404f * x.b;
    out[2] = -0.5f * x.a - 0.866025404f * x.b;
}
FOC_INLINE foc_dq foc_park(foc_ab x, foc_angle at) {
    return (foc_dq){x.a * at.cos + x.b * at.sin, x.b * at.cos - x.a * at.sin};
}
FOC_INLINE foc_ab foc_unpark(foc_dq x, foc_angle at) {
    return (foc_ab){x.d * at.cos - x.q * at.sin, x.d * at.sin + x.q * at.cos};
}

/* Space vector modulation: shares of the period for which the high sides are on. All three
 * are shifted so that the largest and the smallest are equally far from one half; `volts`
 * up to bus / sqrt 3 fit. */
void foc_modulate(foc_ab volts, float bus, float duty[3]);

/* The current loop for one axis. What the motor does during a period T with a constant
 * voltage v is i' = a i + (1 - a) v / R with a = exp(-R T / L). The zero of the controller
 * takes away the pole a, so what is left does not depend on the motor. If a voltage takes
 * effect d periods after the sample that it follows from, 0 < d <= 1, and stays for a period:
 *
 *     i[k+1] = i[k] + g (d (r[k-1] - i[k-1]) + (1 - d) (r[k] - i[k]))
 *
 * A gain g = 1 / (1 + sqrt d)^2 is the fastest without overshoot: 1/4 for a whole period, 0.34
 * for half of one. (Within a period the current is taken as a straight line here; the test knows
 * the exact shares.) Seen from the turning rotor the pole turns as well, to a exp(-j w T), and
 * the zero with it: otherwise a current on one axis would push the other. The integral follows
 * the voltage that was possible, not the one that was wanted, and therefore cannot wind up. */
typedef struct {
    float gain, leak;
} foc_tuning;

typedef struct {
    foc_dq integral;
} foc_loop;

foc_tuning foc_tune(float ohms, float henries, float period_s, float delay);
/* What the loop would like to apply. `ahead` is known beforehand, such as the voltage that
 * the turning rotor induces. */
FOC_INLINE foc_dq foc_loop_wants(const foc_loop *l, const foc_tuning *t, foc_dq error, foc_dq ahead) {
    return (foc_dq){t->gain * error.d + l->integral.d + ahead.d, t->gain * error.q + l->integral.q + ahead.q};
}
/* What it got. `turning` is how far the field goes in a period. */
FOC_INLINE void foc_loop_got(foc_loop *l, const foc_tuning *t, foc_dq applied, foc_dq ahead, foc_angle turning) {
    float d = applied.d - ahead.d - l->integral.d, q = applied.q - ahead.q - l->integral.q;
    float along = 1.0f - (1.0f - t->leak) * turning.cos, across = (1.0f - t->leak) * turning.sin;
    l->integral.d += along * d - across * q;
    l->integral.q += along * q + across * d;
}
/* Shortens the vector to `most`, the d axis first in line. */
foc_dq foc_limit(foc_dq x, float most);

/* Follows an encoder: position counted over full turns, and speed. A model of second order
 * with both poles at `hertz`, without an error at constant speed. */
typedef struct {
    int64_t at;  /* turns, 32 bits behind the point */
    float speed; /* rad/s */
    float follow, pull, step;
} foc_tracker;

void foc_tracker_init(foc_tracker *t, float hertz, float period_s, uint32_t at);
/* One period passes without a look at the encoder. */
FOC_INLINE void foc_tracker_move(foc_tracker *t) {
    t->at += (int32_t)foc_clamp(t->speed * t->step, -2.0e9f, 2.0e9f);
}
/* How far a reading is from what was expected, rad. */
FOC_INLINE float foc_tracker_error(const foc_tracker *t, uint32_t reading) {
    return (float)(int32_t)(reading - (uint32_t)t->at) * (FOC_TAU / FOC_TURN);
}
FOC_INLINE void foc_tracker_correct(foc_tracker *t, uint32_t reading) {
    float error = (float)(int32_t)(reading - (uint32_t)t->at);
    t->at += (int32_t)(t->follow * error);
    t->speed += t->pull * error;
}
/* Turns between two positions; exact for small differences. */
FOC_INLINE float foc_turns(int64_t difference) {
    int32_t whole = (int32_t)(difference >> 32);
    return (float)whole + (float)(uint32_t)difference * (1.0f / FOC_TURN);
}

#endif
