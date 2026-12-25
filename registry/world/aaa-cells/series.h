/* Alkaline cells in series: how many, and which way round. Before it is read, CELL_VOLTS are the volts of a cell at
 * rest, empty, with 20, 40, 60 and 80 percent and full, and CELL_OHMS its resistance. */
#ifndef ALKALINE_SERIES_H
#define ALKALINE_SERIES_H

#include "nh_model.h"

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
    static const double VOLTS[] = CELL_VOLTS;
    static const int AT[] = {ELEM_PILE_V0, ELEM_PILE_V20, ELEM_PILE_V40, ELEM_PILE_V60, ELEM_PILE_V80, ELEM_PILE_V100};
    double cells = nh_param(p, PARAM_CELLS);
    for (int i = 0; i < 6; i++)
        nh_tune(p, AT[i], cells * VOLTS[i]);
    nh_tune(p, ELEM_PILE_OHMS, cells * CELL_OHMS);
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

#endif
