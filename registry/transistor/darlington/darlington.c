/* What the circuit elements do not know: that the outputs bear 50 V.
 *
 * Every output leads to COM through its clamp diode. With COM open these diodes keep the highest voltage that any
 * output has had, so that a look now and then finds a coil's kick of some microseconds. */
#include "nh_model.h"

#define OUTPUT_MAX 50.0
#ifndef PIN_E /* UMW calls it GND */
#define PIN_E PIN_GND
#endif
#define INTERVAL (1000703 * NH_NS)

static void wake(nh_part *p, void *state) {
    (void)state;
    double kept = nh_volts(p, PIN_COM) - nh_volts(p, PIN_E);
    if (kept > OUTPUT_MAX)
        nh_fault(p, "an output, or COM, reached %.0f V: they bear %.0f V", kept, OUTPUT_MAX);
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + INTERVAL);
}

const nh_model darlington = {
    .name = "darlington",
    .power = power,
    .wake = wake,
};
