/* A lithium battery: what depends on how large it is, and its plug. */
#include "nh_model.h"

#define OHMS_OF_AN_AMPERE_HOUR 5e-3 /* a cell */
#define HENRIES_PER_METRE 1e-6
#define OHMS_PER_METRE 0.0105
#define LEAST_METRES 0.01 /* the plug alone */

typedef struct pack_state {
    char nothing;
} pack_state;

static void plug(nh_part *p) {
    nh_tune(p, ELEM_PLUG_CLOSED, nh_stimulus(p, STIM_CONNECTED) > 0.5);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    /* a cell at rest: empty, 20, 40, 60, 80 percent and full */
    static const double VOLTS[] = {3.0, 3.55, 3.68, 3.82, 3.98, 4.2};
    static const int AT[] = {ELEM_PACK_V0, ELEM_PACK_V20, ELEM_PACK_V40, ELEM_PACK_V60, ELEM_PACK_V80, ELEM_PACK_V100};
    double cells = nh_param(p, PARAM_CELLS);
    for (int i = 0; i < 6; i++)
        nh_tune(p, AT[i], cells * VOLTS[i]);
    double hours = nh_param(p, PARAM_AMP_HOURS), metres = nh_param(p, PARAM_LEAD);
    metres = metres > LEAST_METRES ? metres : LEAST_METRES;
    nh_tune(p, ELEM_PACK_COULOMBS, hours * 3600);
    nh_tune(p, ELEM_PACK_OHMS, cells * OHMS_OF_AN_AMPERE_HOUR / hours);
    nh_tune(p, ELEM_LINE_HENRIES, metres * HENRIES_PER_METRE);
    nh_tune(p, ELEM_LINE_DCR, metres * OHMS_PER_METRE);
    plug(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    plug(p);
}

const nh_model lithium_pack = {
    .name = "lithium_pack",
    .state_size = sizeof(pack_state),
    .power = power,
    .stimulus = stimulus,
};
