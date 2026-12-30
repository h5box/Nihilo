/* A round cell without a protection, in a holder: it can be missing or lie there the wrong way round, and it says when
 * it is treated as it must not be. The package has the circuit: `battery cell CELL BOTTOM`, a resistor `gauge` across
 * it that shows its voltage, `ends` for the contacts of the holder, and four switches that put it in either way round.
 *
 * Parameters: `contacts`, what the holder adds; `charge_amps` and `charge_volts`, the most that its maker lets in, 0 A
 * for one that cannot be charged at all; `coldest` and `warmest`, C, where he allows a charge; `empty_volts`, below
 * which one that is charged again is damaged.
 *
 * Left out: that it warms itself, grows weak in the cold and recovers when it rests. */
#include "nh_model.h"

#define CHARGER_OFF 0.05    /* V, what a plain charger is off, 1.2 % of 4.2 V */
#define CHARGED_AMPS 0.01   /* less is leakage of what lies beside it; an estimate */
#define HARMLESS_AMPS 10e-6 /* the same for one that cannot be charged: what a diode lets back is less; an estimate */
#define LEAST_OHMS 1e-6
#define GAUGE_OHMS 10e6 /* of the resistor in the package that shows the voltage */
#define INTERVAL (20 * NH_MS)
#define LATE 5 /* looks in a row, so that a peak is no charge */

typedef struct cell_state {
    uint8_t amps_for, high_for, low_for, air_for;
    bool said_amps, said_high, said_low, said_air;
} cell_state;

static void place(nh_part *p) {
    bool in = nh_stimulus(p, STIM_CONNECTED) > 0.5, turned = nh_stimulus(p, STIM_TURNED) > 0.5;
    nh_tune(p, ELEM_RIGHT_P_CLOSED, in && !turned);
    nh_tune(p, ELEM_RIGHT_N_CLOSED, in && !turned);
    nh_tune(p, ELEM_WRONG_P_CLOSED, in && turned);
    nh_tune(p, ELEM_WRONG_N_CLOSED, in && turned);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(cell_state *)state = (cell_state){0};
    double ohms = nh_param(p, PARAM_CONTACTS);
    nh_tune(p, ELEM_ENDS_OHMS, ohms > LEAST_OHMS ? ohms : LEAST_OHMS);
    place(p);
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

/* True once, when `wrong` has lasted. */
static bool tell(uint8_t *count, bool *said, bool wrong) {
    *count = wrong ? (uint8_t)(*count < LATE ? *count + 1 : LATE) : 0;
    if (*count < LATE || *said)
        return false;
    return *said = true;
}

static void wake(nh_part *p, void *state) {
    cell_state *s = state;
    /* From plus to minus inside: what goes into it. */
    double into = nh_amps(p, ELEMENT_CELL), volts = nh_amps(p, ELEMENT_GAUGE) * GAUGE_OHMS;
    double most = nh_param(p, PARAM_CHARGE_AMPS), end = nh_param(p, PARAM_CHARGE_VOLTS);
    if (most <= 0) {
        if (tell(&s->amps_for, &s->said_amps, into > HARMLESS_AMPS))
            nh_fault(p, "%.0f uA flow into a cell that cannot be charged: it swells and may burst", into * 1e6);
    } else {
        double air = nh_ambient(p), coldest = nh_param(p, PARAM_COLDEST), warmest = nh_param(p, PARAM_WARMEST);
        double empty = nh_param(p, PARAM_EMPTY_VOLTS);
        if (tell(&s->amps_for, &s->said_amps, into > most))
            nh_fault(p, "%.1f A charge a cell that bears %.1f A", into, most);
        if (tell(&s->high_for, &s->said_high, into > 0 && volts > end + CHARGER_OFF))
            nh_fault(p, "charged up to %.2f V, and %.2f V is its end: it may burn", volts, end);
        if (tell(&s->air_for, &s->said_air, into > CHARGED_AMPS && (air < coldest || air > warmest)))
            nh_fault(p, "charged with %.2f A at %.0f C, and its maker allows that from %.0f to %.0f C", into, air,
                     coldest, warmest);
        if (tell(&s->low_for, &s->said_low, into < 0 && volts < empty))
            nh_fault(p, "emptied below %.1f V, to %.2f V: it is damaged, and nothing in it opens the circuit", empty,
                     volts);
    }
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    place(p);
}

const nh_model cell_model = {
    .name = "cell",
    .state_size = sizeof(cell_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
