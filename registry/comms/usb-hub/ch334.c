/* WCH CH334F after its data sheet V2.91, as far as its supplies go: what it takes, its reset, and the power of
 * the ports. Data, LEDs and the memory with its names are left out. */
#include "nh_model.h"

#define STARTS (6 * NH_MS) /* 5 to 7 ms, or 12 ms for some lots */
#define PRESSED (4 * NH_US)
#define EVERY NH_MS

typedef struct hub {
    bool running, tripped, told;
    nh_time ready, pressed; /* NH_NEVER: not on the way there */
} hub;

static void show(nh_part *p, const hub *h) {
    bool computer = h->running && nh_stimulus(p, STIM_COMPUTER) >= 0.5;
    double devices = nh_stimulus(p, STIM_DEVICES);
    double amps = nh_param(p, PARAM_QUIET);
    if (computer)
        amps = nh_param(p, PARAM_IDLE);
    if (computer && devices >= 1)
        amps = nh_param(p, PARAM_FIRST) + (devices - 1) / 3 * (nh_param(p, PARAM_ALL) - nh_param(p, PARAM_FIRST));
    nh_load(p, PIN_VDD33, amps);
    nh_drive(p, PIN_PWREN, computer && !h->tripped ? NH_LOW : NH_HIGH);
}

static void attach(nh_part *p, hub *h, bool on) {
    h->running = on;
    h->tripped = false;
    nh_tune(p, ELEM_PULL_CLOSED, on);
}

static void go_on(nh_part *p, hub *h) {
    nh_time now = nh_now(p);
    if (h->pressed <= now) {
        h->pressed = NH_NEVER;
        h->ready = NH_NEVER;
        attach(p, h, false);
    }
    if (h->ready <= now) {
        h->ready = NH_NEVER;
        attach(p, h, true);
    }
    bool computer = nh_stimulus(p, STIM_COMPUTER) >= 0.5;
    if (h->running && computer && !h->tripped && !nh_level(p, PIN_OVCUR)) {
        /* USB 2.0, 11.12.5: the ports go off, and only the computer puts them on again. */
        h->tripped = true;
        nh_note(p, "its ports take too much, and it switches them off");
    }
    if (!computer)
        h->tripped = false;
    double volts = nh_volts(p, PIN_V5);
    if (h->running && volts > 3.5 && volts < 4.5 && !h->told) {
        nh_fault(p, "%.2f V at V5 is too little for its regulator and too much without it", volts);
        h->told = true;
    }
    show(p, h);
    nh_time next = now + EVERY;
    next = h->ready < next ? h->ready : next;
    nh_wake_at(p, h->pressed < next ? h->pressed : next);
}

static void power(nh_part *p, void *state, bool on) {
    hub *h = state;
    nh_tune(p, ELEM_PULL_CLOSED, 0);
    if (!on)
        return;
    nh_pull(p, PIN_OVCUR, NH_HIGH);
    nh_pull(p, PIN_RESET, NH_HIGH);
    nh_pull(p, PIN_PSELF, NH_HIGH);
    h->pressed = NH_NEVER;
    h->ready = nh_now(p) + STARTS;
    go_on(p, h);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    hub *h = state;
    if (pin == PIN_RESET) {
        h->pressed = high ? NH_NEVER : nh_now(p) + PRESSED;
        if (high && !h->running && h->ready == NH_NEVER)
            h->ready = nh_now(p) + STARTS;
    }
    if (pin == PIN_RESET || pin == PIN_OVCUR)
        go_on(p, h);
}

const nh_model ch334 = {
    .name = "ch334",
    .state_size = sizeof(hub),
    .power = power,
    .wake = wake,
    .edge = edge,
};
