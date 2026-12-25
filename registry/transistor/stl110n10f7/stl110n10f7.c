/* STMicroelectronics STL110N10F7, DS9392 Rev. 6 (March 2020).
 * Enforces |VGS| <= 20 V oxide limit (Table 1, p. 2) and faults if the gate rests inside the
 * piece-to-piece threshold spread VGS(th) = 2.5 V to 4.5 V (Table 3, p. 3) while loaded. */
#include <math.h>

#include "nh_model.h"

#define VGS_MAX 20.0
#define VTH_MIN 2.5
#define VTH_MAX 4.5
#define RESTS 2
#define SAME_VOLTS 0.02
#define LOAD_VOLTS 0.3
#define LOAD_AMPS 50e-6
#define SOON (101 * NH_US)

static const nh_time INTERVALS[3] = {10007013 * NH_NS, 11003019 * NH_NS, 9001037 * NH_NS};

typedef struct gate_state {
    double vgs;
    uint8_t rests;
    uint8_t turn;
} gate_state;

static void power(nh_part *p, void *state, bool on) {
    gate_state *g = state;
    if (!on)
        return;
    g->vgs = nh_volts(p, PIN_G) - nh_volts(p, PIN_S);
    g->rests = 0;
    g->turn = 0;
    nh_wake_at(p, nh_now(p) + SOON);
}

static void wake(nh_part *p, void *state) {
    gate_state *g = state;
    double vgs = nh_volts(p, PIN_G) - nh_volts(p, PIN_S);
    double dv = vgs - g->vgs;
    bool between = vgs > VTH_MIN && vgs < VTH_MAX;
    bool same = dv > -SAME_VOLTS && dv < SAME_VOLTS;
    g->vgs = vgs;
    g->rests = (!between || !same) ? 0 : (g->rests < RESTS ? g->rests + 1 : RESTS);

    if (fabs(vgs) > VGS_MAX)
        nh_fault(p, "%.1f V between gate and source exceeds +/-%.0f V oxide maximum", vgs, VGS_MAX);

    double vds = nh_volts(p, PIN_D) - nh_volts(p, PIN_S);
    bool loaded = fabs(vds) > LOAD_VOLTS || fabs(nh_amps(p, ELEMENT_M)) > LOAD_AMPS;
    if (g->rests == RESTS && loaded)
        nh_fault(p, "gate rests at %.2f V inside threshold spread %.2f V to %.2f V", vgs, VTH_MIN, VTH_MAX);

    g->turn = (uint8_t)((g->turn + 1) % 3);
    nh_wake_at(p, nh_now(p) + INTERVALS[g->turn]);
}

const nh_model gate_model = {
    .name = "stl110n10f7",
    .state_size = sizeof(gate_state),
    .power = power,
    .wake = wake,
};
