/* Alkaline cells in series: how many, and which way round. */
#include "nh_model.h"

#define OHMS 0.3               /* a cell */
#define HARMLESS_AMPS 1e-3     /* an estimate: what a diode lets back is less */
#define INTERVAL (100 * NH_MS) /* between two looks at the current */

typedef struct cells_state {
    bool said;
} cells_state;

static void place(nh_part *p) {
    bool in = nh_stimulus(p, STIM_CONNECTED) > 0.5, turned = nh_stimulus(p, STIM_TURNED) > 0.5;
    nh_tune(p, ELEM_RIGHT_P_CLOSED, in && !turned);
    nh_tune(p, ELEM_RIGHT_N_CLOSED, in && !turned);
    nh_tune(p, ELEM_WRONG_P_CLOSED, in && turned);
    nh_tune(p, ELEM_WRONG_N_CLOSED, in && turned);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    /* a cell at rest: empty, 20, 40, 60, 80 percent and full */
    static const double VOLTS[] = {0.923, 1.120, 1.214, 1.267, 1.320, 1.520};
    static const int AT[] = {ELEM_PILE_V0, ELEM_PILE_V20, ELEM_PILE_V40, ELEM_PILE_V60, ELEM_PILE_V80, ELEM_PILE_V100};
    double cells = nh_param(p, PARAM_CELLS);
    for (int i = 0; i < 6; i++)
        nh_tune(p, AT[i], cells * VOLTS[i]);
    nh_tune(p, ELEM_PILE_OHMS, cells * OHMS);
    place(p);
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void wake(nh_part *p, void *state) {
    cells_state *s = state;
    /* From plus to minus inside: what goes into them. */
    double amps = nh_amps(p, ELEMENT_PILE);
    if (amps > HARMLESS_AMPS && !s->said) {
        nh_fault(p, "%.1f mA flow into cells that cannot be charged: they leak and may burst", amps * 1e3);
        s->said = true;
    }
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    place(p);
}

const nh_model aaa_cells = {
    .name = "aaa_cells",
    .state_size = sizeof(cells_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
