/* RS-485 transceivers for half duplex. Characters pass as transfers with the typical delays of the
 * datasheet; levels that last, of a line at rest or a break, are in the circuit: four switches
 * drive A and B, and the receiver compares their voltages.
 *
 * The model expects `supply VCC` and in the part the elements `switch high_a VCC A; switch low_a A GND;
 * switch high_b VCC B; switch low_b B GND`. The receiver gives high above `rises` and low below
 * `falls`, and in between it stays as it was. Where 0 V lies in between, a bus with a resistor at its end
 * and nobody who drives it says nothing sure, which is noted once.
 *
 * Left out: the current of the driver while characters pass. */
#include "nh_model.h"

/* Some call them so. */
#ifndef PIN_DI
#define PIN_DI PIN_D
#define PIN_RO PIN_R
#endif

typedef struct transceiver {
    nh_time drives, hears; /* when what DE and RE ask for has come; NH_NEVER: it is here */
    nh_time follow;        /* A and B go where DI is */
    nh_time compare;
    bool driver, receiver, high;
    bool noted;
} transceiver;

/* Between changes of its own pins the receiver looks at the bus this often. */
#define LOOK (500 * NH_US)
/* After its own driver has changed something; the circuit needs a step. */
#define SETTLE (100 * NH_NS)

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

static void set_wires(nh_part *p, transceiver *s) {
    bool high = nh_level(p, PIN_DI);
    nh_tune(p, ELEM_HIGH_A_CLOSED, s->driver && high);
    nh_tune(p, ELEM_LOW_B_CLOSED, s->driver && high);
    nh_tune(p, ELEM_LOW_A_CLOSED, s->driver && !high);
    nh_tune(p, ELEM_HIGH_B_CLOSED, s->driver && !high);
}

static void set_loads(nh_part *p, const transceiver *s) {
    nh_load(p, PIN_VCC,
            nh_param(p, s->driver ? (s->receiver ? PARAM_AMPS_BOTH : PARAM_AMPS_DRIVER)
                                  : (s->receiver ? PARAM_AMPS_RECEIVER : PARAM_AMPS_OFF)));
}

static void set_driver(nh_part *p, transceiver *s, bool on) {
    s->driver = on;
    nh_pass(p, PORT_LINE, PORT_BUS, ticks(nh_param(p, PARAM_SEND)), on);
    set_wires(p, s);
    set_loads(p, s);
}

static void set_receiver(nh_part *p, transceiver *s, bool on) {
    s->receiver = on;
    nh_pass(p, PORT_BUS, PORT_LINE, ticks(nh_param(p, PARAM_RECEIVE)), on);
    nh_drive(p, PIN_RO, !on ? NH_Z : s->high ? NH_HIGH : NH_LOW);
    set_loads(p, s);
}

static void compare(nh_part *p, transceiver *s) {
    double volts = nh_volts(p, PIN_A) - nh_volts(p, PIN_B);
    bool was = s->high;
    if (volts >= nh_param(p, PARAM_RISES))
        s->high = true;
    else if (volts <= nh_param(p, PARAM_FALLS))
        s->high = false;
    else if (s->receiver && !s->driver && !s->noted) {
        s->noted = true;
        nh_note(p,
                "nobody drives the bus and A is only %.0f mV above B: this receiver may see anything. "
                "Resistors from A to the supply and from B to ground hold it at rest",
                volts * 1e3);
    }
    if (s->receiver && s->high != was)
        nh_drive(p, PIN_RO, s->high ? NH_HIGH : NH_LOW);
}

static void ask(nh_part *p, const transceiver *s) {
    nh_time next = s->drives < s->hears ? s->drives : s->hears;
    next = s->follow < next ? s->follow : next;
    nh_wake_at(p, s->compare < next ? s->compare : next);
}

/* Out of shutdown, where neither is on, both take longer. */
static void turn(nh_part *p, transceiver *s) {
    nh_time now = nh_now(p);
    bool drives = nh_level(p, PIN_DE), hears = !nh_level(p, PIN_RE), asleep = !s->driver && !s->receiver;
    nh_time on = asleep ? ticks(nh_param(p, PARAM_AWAKE)) : ticks(nh_param(p, PARAM_ON));
    if (drives == s->driver)
        s->drives = NH_NEVER;
    else if (s->drives == NH_NEVER)
        s->drives = now + (drives ? on : ticks(nh_param(p, PARAM_OFF)));
    if (hears == s->receiver)
        s->hears = NH_NEVER;
    else if (s->hears == NH_NEVER)
        s->hears = now + (hears ? on : ticks(nh_param(p, PARAM_OFF)));
}

static void power(nh_part *p, void *state, bool on) {
    transceiver *s = state;
    *s = (transceiver){.drives = NH_NEVER, .hears = NH_NEVER, .follow = NH_NEVER, .high = true};
    if (!on) {
        /* The switches of the circuit stay as they are when the supply goes. */
        set_wires(p, s);
        return;
    }
    if (nh_param(p, PARAM_PULLS) > 0) {
        nh_pull(p, PIN_DE, NH_LOW);
        nh_pull(p, PIN_RE, NH_HIGH);
    }
    set_driver(p, s, nh_level(p, PIN_DE));
    set_receiver(p, s, !nh_level(p, PIN_RE));
    s->compare = nh_now(p) + LOOK;
    ask(p, s);
}

static void wake(nh_part *p, void *state) {
    transceiver *s = state;
    nh_time now = nh_now(p);
    if (s->compare <= now) {
        compare(p, s);
        s->compare = now + LOOK;
    }
    if (s->follow <= now) {
        s->follow = NH_NEVER;
        set_wires(p, s);
        s->compare = now + SETTLE;
    }
    if (s->drives <= now) {
        s->drives = NH_NEVER;
        set_driver(p, s, nh_level(p, PIN_DE));
        s->compare = now + SETTLE;
    }
    if (s->hears <= now) {
        s->hears = NH_NEVER;
        compare(p, s);
        set_receiver(p, s, !nh_level(p, PIN_RE));
    }
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    transceiver *s = state;
    (void)high;
    if (pin == PIN_DI)
        s->follow = nh_now(p) + ticks(nh_param(p, PARAM_SEND));
    turn(p, s);
    ask(p, s);
}

const nh_model rs485_transceiver = {
    .name = "rs-485 transceiver",
    .state_size = sizeof(transceiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
