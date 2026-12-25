/* A round lithium cell that nothing protects: it says when it is treated as it must not be. */
#include "nh_model.h"

#define CHARGE_AMPS 9.0
#define CHARGE_VOLTS 4.25  /* 4.2 V and the 50 mV that a plain charger is off */
#define COLDEST_CHARGE 0.0 /* C, and the next: where its maker allows a charge */
#define WARMEST_CHARGE 60.0
#define CHARGED_AMPS 0.01 /* less is leakage of what lies beside it; an estimate */
#define EMPTY_VOLTS 2.5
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
    double into = nh_amps(p, ELEMENT_CELL);
    double volts = nh_amps(p, ELEMENT_GAUGE) * GAUGE_OHMS;
    if (tell(&s->amps_for, &s->said_amps, into > CHARGE_AMPS))
        nh_fault(p, "%.1f A charge a cell that bears %.0f A", into, CHARGE_AMPS);
    if (tell(&s->high_for, &s->said_high, into > 0 && volts > CHARGE_VOLTS))
        nh_fault(p, "charged up to %.2f V, and 4.2 V is its end: lithium plates out, and it may burn", volts);
    double air = nh_ambient(p);
    if (tell(&s->air_for, &s->said_air, into > CHARGED_AMPS && (air < COLDEST_CHARGE || air > WARMEST_CHARGE)))
        nh_fault(p, "charged with %.2f A at %.0f C, and its maker allows that from %.0f to %.0f C", into, air,
                 COLDEST_CHARGE, WARMEST_CHARGE);
    if (tell(&s->low_for, &s->said_low, into < 0 && volts < EMPTY_VOLTS))
        nh_fault(p, "emptied below %.1f V, to %.2f V: it is damaged, and nothing in it opens the circuit", EMPTY_VOLTS,
                 volts);
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    place(p);
}

const nh_model inr18650_p30b = {
    .name = "inr18650_p30b",
    .state_size = sizeof(cell_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
