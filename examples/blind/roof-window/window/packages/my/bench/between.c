/* What lies in the gap is a spring, at the front edge 600 mm from the hinge or nearer to it: a pencil or a saucer of
 * 100 N/mm, a finger of 10 N/mm, a towel of 1 N/mm. A seal begins 3 mm above the frame and takes 6 Nm to lie flat. It
 * tells each newton that presses on the thing when it gets so far for the first time, the weight of the window among
 * them, and when the window has left it, for how long it was pressed. Where nothing lies nothing pushes, also when the
 * window goes a hair below 0 as it meets its frame. */
#include "nh_model.h"

#include <math.h>

#define HARD 100e3 /* N/m */
#define FINGER 10e3
#define SEAL_HIGH 0.005 /* rad, 3 mm */
#define SEAL_NM 6.0

typedef struct {
    double said;
    int most;
    nh_time since;
    bool held;
} state;

static void say(nh_part *p, int value, const char *text) {
    char digits[8];
    int n = 0;
    do {
        digits[n++] = (char)('0' + value % 10);
        value /= 10;
    } while (value && n < 8);
    while (n)
        nh_console(p, (uint8_t)digits[--n]);
    for (; *text; text++)
        nh_console(p, (uint8_t)*text);
}

static void hold(nh_part *p, state *s) {
    double where = nh_stimulus(p, STIM_WHERE), soft = nh_stimulus(p, STIM_SOFT);
    double up = nh_stimulus(p, STIM_THICK) / where, at = nh_angle(p, PIN_SHAFT), speed = nh_speed(p, PIN_SHAFT);
    double stiff = where * where * (soft > 0.1 ? FINGER / soft : HARD);
    double nm = 0;
    if (up > 0 && at < up) /* and it does not ring: 20 Nm s/rad for a finger at the front edge, 60 for a pencil */
        nm = stiff * (up - at) - (soft > 0.1 ? 20 * sqrt(stiff / 3600) : 60) * speed;
    if (nm < 0)
        nm = 0;
    while (s->most < 99 && nm / where >= s->most + 1)
        say(p, ++s->most, " N\n");
    if (nm > 0 && !s->held) {
        s->held = true;
        s->since = nh_now(p);
    } else if (s->held && at > up + 0.002) {
        s->held = false;
        say(p, (int)((nh_now(p) - s->since) / (10 * NH_MS)), "0 ms\n");
    }
    if (nh_stimulus(p, STIM_SEAL) > 0.5 && at < SEAL_HIGH)
        nm += SEAL_NM * (SEAL_HIGH - at) / SEAL_HIGH - (speed < 0 ? 5 * speed : 0);
    if (nm - s->said > 0.02 || s->said - nm > 0.02) {
        s->said = nm;
        nh_torque(p, PIN_SHAFT, nm);
    }
    bool near = up > 0 || nh_stimulus(p, STIM_SEAL) > 0.5;
    nh_wake_at(p, nh_now(p) + (near && at < up + 0.01 ? NH_MS / 5 : 5 * NH_MS));
}

static void power(nh_part *p, void *st, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, 0.001);
    hold(p, st);
}

static void wake(nh_part *p, void *st) {
    hold(p, st);
}

const nh_model between = {.name = "between", .state_size = sizeof(state), .power = power, .wake = wake};
