/* A step-down converter of which every number is a parameter: what the maker's table says and, where it says nothing,
 * the estimates that the package names. How it decides stands in model/converter.
 *
 * STEP_DOWN_DIODE, in step-down/diode.c, is for a part whose lower switch is a diode on the board. */
#ifdef STEP_DOWN_DIODE
#define CONVERTER_DIODE STEP_DOWN_DIODE
#endif

/* The names that makers give to these pins. */
#if !defined PIN_VIN
#if defined PIN_IN
#define PIN_VIN PIN_IN
#elif defined PIN_PVIN
#define PIN_VIN PIN_PVIN
#endif
#endif
#if !defined PIN_SW
#if defined PIN_LX
#define PIN_SW PIN_LX
#elif defined PIN_PH
#define PIN_SW PIN_PH
#elif defined PIN_VSW
#define PIN_SW PIN_VSW
#endif
#endif
#if !defined PIN_FB
#if defined PIN_VSENSE
#define PIN_FB PIN_VSENSE
#elif defined PIN_VFB
#define PIN_FB PIN_VFB
#elif defined PIN_FEEDBACK
#define PIN_FB PIN_FEEDBACK
#endif
#endif
#if !defined PIN_EN
#if defined PIN_EN_UVLO
#define PIN_EN PIN_EN_UVLO
#elif defined PIN_EN_SYNC
#define PIN_EN PIN_EN_SYNC
#elif defined PIN_CE
#define PIN_EN PIN_CE
#elif defined PIN_RUN
#define PIN_EN PIN_RUN
#elif defined PIN_ON_OFF
#define PIN_EN PIN_ON_OFF
#endif
#endif
#if defined PIN_PG
#define CONVERTER_GOOD PIN_PG
#elif defined PIN_PGOOD
#define CONVERTER_GOOD PIN_PGOOD
#elif defined PIN_PWRGD
#define CONVERTER_GOOD PIN_PWRGD
#endif
#ifdef PARAM_SLOW
#ifdef PIN_SS_TR
#define CONVERTER_SS PIN_SS_TR
#else
#define CONVERTER_SS PIN_SS
#endif
#define CONVERTER_SS_OHMS 1e3
#define CONVERTER_SS_SHARE nh_param(p, PARAM_SLOW_SHARE)
#endif

#include "model/converter/converter.h"

typedef struct step_down {
    converter_numbers numbers;
    converter_state control;
} step_down;

static void power(nh_part *p, void *state, bool on) {
    step_down *s = state;
    s->numbers = (converter_numbers){
        .hertz = nh_param(p, PARAM_HERTZ),
        .every = 1,
        .volts = nh_param(p, PARAM_FEEDBACK),
        .gain = nh_param(p, PARAM_GAIN),
        .lag = nh_param(p, PARAM_LAG),
        .henries = nh_param(p, PARAM_COIL),
        .most = nh_param(p, PARAM_MOST),
        .most_after = nh_param(p, PARAM_MOST_AFTER),
        .least = nh_param(p, PARAM_LEAST),
        .pulses = 1,
        .rise = nh_param(p, PARAM_RISE),
        .patience = nh_param(p, PARAM_PATIENCE),
        .lost = 0.5,
        .grace = 1.5 * nh_param(p, PARAM_RISE),
        .rest = nh_param(p, PARAM_REST),
        .shortest = nh_param(p, PARAM_SHORTEST),
        .widest = nh_param(p, PARAM_WIDEST),
        .good = {nh_param(p, PARAM_GOOD_FALL), nh_param(p, PARAM_GOOD_RISE), 9, 10},
        .quiet = nh_param(p, PARAM_QUIET),
        .off = nh_param(p, PARAM_REST_AMPS),
        .transition = nh_param(p, PARAM_EDGE),
        .charge = nh_param(p, PARAM_CHARGE),
        .high = nh_param(p, PARAM_HIGH),
        .low = nh_param(p, PARAM_LOW),
#ifdef CONVERTER_SS
        .slow = nh_param(p, PARAM_SLOW),
#endif
    };
    converter_power(p, &s->numbers, &s->control, on);
#ifdef ELEM_DISCHARGE_CLOSED
    nh_tune(p, ELEM_DISCHARGE_CLOSED, on && !nh_level(p, CONVERTER_EN));
#endif
}

static void wake(nh_part *p, void *state) {
    step_down *s = state;
    converter_wake(p, &s->numbers, &s->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    step_down *s = state;
    converter_edge(p, &s->numbers, &s->control, pin, high);
#ifdef ELEM_DISCHARGE_CLOSED
    if (pin == CONVERTER_EN)
        nh_tune(p, ELEM_DISCHARGE_CLOSED, !high);
#endif
}

const nh_model step_down_model = {
    .name = "step-down",
    .state_size = sizeof(step_down),
    .power = power,
    .wake = wake,
    .edge = edge,
};
