/* relay.c - a coil moves a contact. */
#include "nh_model.h"

static void edge(nh_part *p, void *memory, int pin, bool high) {
    (void)memory, (void)pin, (void)high;
    nh_wake_at(p, nh_now(p) + 100 * NH_US);
}

static void wake(nh_part *p, void *memory) {
    (void)memory;
    nh_tune(p, ELEM_CONTACT_CLOSED, nh_level(p, PIN_IN));
}

const nh_model relay = {.name = "relay", .edge = edge, .wake = wake};
