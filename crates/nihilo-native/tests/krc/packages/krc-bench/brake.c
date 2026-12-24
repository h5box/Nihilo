/* Lets the shaft turn freely, or holds it with a large machine that controls its speed. */
#include "nh_model.h"

#define STEP (10 * NH_US)
#define FREE_INERTIA 1e-4 /* kg m2 */
#define HELD_INERTIA 0.01
#define STIFFNESS 50.0 /* Nm for each rad/s */
#define SMOOTHING 0.01 /* of the torque that is shown, in each step */

typedef struct brake {
    double push; /* Nm */
} brake;

static void wake(nh_part *p, void *state) {
    brake *b = state;
    bool drives = nh_stimulus(p, STIM_DRIVES) > 0;
    double torque = drives ? -STIFFNESS * nh_speed(p, PIN_SHAFT) : 0;
    nh_inertia(p, PIN_SHAFT, drives ? HELD_INERTIA : FREE_INERTIA);
    nh_torque(p, PIN_SHAFT, torque);
    b->push += (-torque - b->push) * SMOOTHING;
    nh_tune(p, ELEM_TORQUE_VOLTS, b->push * 10);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, FREE_INERTIA);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model brake_model = {.name = "brake", .state_size = sizeof(brake), .power = power, .wake = wake};
