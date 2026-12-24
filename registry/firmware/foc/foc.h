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

float foc_abs(float x);
float foc_clamp(float x, float low, float high);
float foc_sqrt(float x);
/* e to the power of x, for x from -20 to 0. */
float foc_decay(float x);
/* Off by less than 1e-6. */
foc_angle foc_sincos(uint32_t turn);
/* Radians, within half a turn, to the units of an angle. */
uint32_t foc_turn(float radians);

/* Three phase quantities; what all three have in common falls away. */
foc_ab foc_clarke(float u, float v, float w);
void foc_unclarke(foc_ab x, float out[3]);
foc_dq foc_park(foc_ab x, foc_angle at);
foc_ab foc_unpark(foc_dq x, foc_angle at);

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
foc_dq foc_loop_wants(const foc_loop *l, const foc_tuning *t, foc_dq error, foc_dq ahead);
/* What it got. `turning` is how far the field goes in a period. */
void foc_loop_got(foc_loop *l, const foc_tuning *t, foc_dq applied, foc_dq ahead, foc_angle turning);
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
void foc_tracker_move(foc_tracker *t);
/* How far a reading is from what was expected, rad. */
float foc_tracker_error(const foc_tracker *t, uint32_t reading);
void foc_tracker_correct(foc_tracker *t, uint32_t reading);
/* Turns between two positions; exact for small differences. */
float foc_turns(int64_t difference);

#endif
