/* A reflective sensor above a table. `my/desk` says on the shaft how much light the table gives back: the moment of
 * inertia is 1 for nothing there and 2 for the white card of the datasheet. Nothing turns. */
#include <math.h>

#include "nh_model.h"

/* The light is on for 4 ms. After 20 ms of dark it looks less often. */
#define STEP (2 * NH_MS)
#define REST (10 * NH_MS)

typedef struct {
    double amps;
    int dark;
} eye;

/* Current at 10 mA over the white card, as a share of that at 5 mm, which is 1 mA for a typical piece. */
static double near(double mm) {
    static const double at[][2] = {{0.2, 0.3}, {1, 1.08},  {2.5, 1.3}, {5, 1.0},
                                   {9, 0.54},  {12, 0.35}, {15, 0.26}, {50, 0.024}};
    if (mm <= at[0][0])
        return at[0][1];
    for (int i = 1; i < 8; i++)
        if (mm <= at[i][0]) {
            double s = (mm - at[i - 1][0]) / (at[i][0] - at[i - 1][0]);
            return at[i - 1][1] + s * (at[i][1] - at[i - 1][1]);
        }
    return at[7][1];
}

static void look(nh_part *p, eye *e) {
    double back = nh_on_shaft(p, PIN_TABLE).inertia - 1;
    if (back < 0)
        back = 0;
    double led = nh_amps(p, ELEMENT_LED);
    double amps = nh_stimulus(p, STIM_DAYLIGHT);
    if (led > 1e-5)
        amps += 1e-3 * nh_stimulus(p, STIM_GAIN) * back * near(1e3 * nh_stimulus(p, STIM_HEIGHT)) * led / 10e-3;
    if (fabs(amps - e->amps) > 1e-7 + 0.01 * e->amps) {
        e->amps = amps;
        nh_tune(p, ELEM_PT_AMPS, amps);
    }
    e->dark = led > 1e-5 ? 0 : e->dark < 10 ? e->dark + 1 : 10;
    nh_wake_at(p, nh_now(p) + (e->dark < 10 ? STEP : REST));
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        look(p, state);
}
static void wake(nh_part *p, void *state) {
    look(p, state);
}

const nh_model eye_model = {.name = "eye", .state_size = sizeof(eye), .power = power, .wake = wake};
