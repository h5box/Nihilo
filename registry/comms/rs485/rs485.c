/* RS-485 transceivers for half duplex. Characters pass as transfers with the typical delays of the
 * datasheet; levels that last, of a line at rest or a break, are in the circuit: four switches
 * drive A and B, and the receiver compares their voltages.
 *
 * The model expects `supply VCC` and in the part the elements `switch high_a UP_A A; switch low_a A DOWN_A;
 * switch high_b UP_B B; switch low_b B DOWN_B`, each with a diode to its supply or ground: a wire that is held above
 * the supply or below ground gets nothing through the driver, and gives nothing back into the supply.
 *
 * TIA-485 allows a driver 250 mA into whatever holds a wire. A real one keeps to that and switches off when it is hot;
 * this one lets the current flow for as long as it takes to notice, and then goes off for the time of cooling down. The
 * receiver gives high above `rises` and low below `falls`, and in between it stays as it was. Where 0 V lies in
 * between, a bus with a resistor at its end and nobody who drives it says nothing sure, which is noted once.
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
    nh_time cool; /* the driver is off until then, for it was too hot */
    bool driver, receiver, high;
    bool doubted; /* the last look saw another level, the next one decides */
    bool noted, told;
} transceiver;

/* Between changes of its own pins the receiver looks at the bus this often. */
#define LOOK (500 * NH_US)
/* While it drives it looks at its current as often as this: 24 V make 0.7 mJ in that time, 0.1 K in the chip. */
#define FEEL (20 * NH_US)
/* The most that TIA-485 allows a driver, 250 mA. */
#define MOST 0.25
/* From hot to cool; an estimate, no datasheet says it. */
#define COOL (20 * NH_MS)
/* After its own driver has changed something; the circuit needs a step. */
#define SETTLE (100 * NH_NS)

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

static void set_wires(nh_part *p, transceiver *s) {
    bool high = nh_level(p, PIN_DI), on = s->driver && s->cool == NH_NEVER;
    nh_tune(p, ELEM_HIGH_A_CLOSED, on && high);
    nh_tune(p, ELEM_LOW_B_CLOSED, on && high);
    nh_tune(p, ELEM_LOW_A_CLOSED, on && !high);
    nh_tune(p, ELEM_HIGH_B_CLOSED, on && !high);
}

static void set_loads(nh_part *p, const transceiver *s) {
    nh_load(p, PIN_VCC,
            nh_param(p, s->driver ? (s->receiver ? PARAM_AMPS_BOTH : PARAM_AMPS_DRIVER)
                                  : (s->receiver ? PARAM_AMPS_RECEIVER : PARAM_AMPS_OFF)));
}

static void set_driver(nh_part *p, transceiver *s, bool on) {
    s->driver = on;
    s->cool = NH_NEVER;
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
    s->doubted = false;
    /* What a look finds in the middle of a character is one of its bits. */
    if (nh_shows(p, PORT_LINE))
        return;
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

/* Whether another level is there than before, for the first time. It may be the first bit of a character, which shows
 * at RO a little later. */
static bool doubts(nh_part *p, transceiver *s) {
    double volts = nh_volts(p, PIN_A) - nh_volts(p, PIN_B);
    bool other = s->high ? volts <= nh_param(p, PARAM_FALLS) : volts >= nh_param(p, PARAM_RISES);
    s->doubted = other && !s->doubted;
    return s->doubted;
}

static void feel(nh_part *p, transceiver *s) {
    static const int all[4] = {ELEMENT_HIGH_A, ELEMENT_LOW_A, ELEMENT_HIGH_B, ELEMENT_LOW_B};
    for (int i = 0; i < 4; i++)
        if (nh_amps(p, all[i]) > MOST)
            s->cool = nh_now(p) + COOL;
    if (s->cool == NH_NEVER)
        return;
    set_wires(p, s);
    nh_pass(p, PORT_LINE, PORT_BUS, 0, false);
    if (!s->told)
        nh_note(p, "something holds the bus against the driver, which takes more than 250 mA and switches off until it "
                   "is cool");
    s->told = true;
}

static void ask(nh_part *p, const transceiver *s) {
    nh_time next = s->drives < s->hears ? s->drives : s->hears;
    next = s->follow < next ? s->follow : next;
    next = s->cool < next ? s->cool : next;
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
    *s = (transceiver){.drives = NH_NEVER, .hears = NH_NEVER, .follow = NH_NEVER, .cool = NH_NEVER, .high = true};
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
    if (s->cool <= now) {
        set_driver(p, s, true);
        s->compare = now + SETTLE;
    }
    if (s->compare <= now) {
        if (s->driver && s->cool == NH_NEVER)
            feel(p, s);
        if (doubts(p, s)) {
            s->compare = now + ticks(nh_param(p, PARAM_RECEIVE)) + SETTLE;
        } else {
            compare(p, s);
            s->compare = now + (s->driver ? FEEL : LOOK);
        }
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
