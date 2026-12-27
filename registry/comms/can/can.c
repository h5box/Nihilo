/* CAN transceivers. What the controller sends goes to the bus and what is on the bus comes back,
 * as transfers with the typical delays of the datasheet; the voltages on the bus while they last
 * are those of rt/talk.c.
 *
 * TXD that stays low, because a program holds the pin or crashed, makes the bus dominant in the
 * circuit, so that nobody else gets through, until the time-out of the transceiver ends it.
 *
 * Which pin 8 or 5 a part has decides what it can do: S and RS switch the driver off, STB and SHDN
 * both directions. The model expects `supply VCC`, and in the part these elements:
 *     switch dominant_h VCC CANH; switch dominant_l CANL GND;
 *     switch middle_h VCC m; switch middle_l m GND; resistor in_h m CANH; resistor in_l m CANL;
 *
 * Left out: the current of dominant bits of transfers, the difference between the delays of the two
 * edges, waking up by the bus in standby, slower edges by a resistor at RS. */
#include "nh_model.h"

/* Some call them so. */
#ifndef PIN_TXD
#define PIN_TXD PIN_D
#define PIN_RXD PIN_R
#endif

/* What an open pin counts as: PARAM_RESTS_OTHERWISE is there in a part of which STB or S rests the other way round. */
#ifdef PARAM_RESTS_OTHERWISE
#define STB_REST NH_LOW
#define S_REST NH_HIGH
#else
#define STB_REST NH_HIGH
#define S_REST NH_LOW
#endif

typedef enum { OFF, STANDBY, SILENT, NORMAL } mode;

typedef struct transceiver {
    nh_time ready;    /* the mode that was asked for has come; NH_NEVER: it is here */
    nh_time stuck;    /* TXD has been low for too long; NH_NEVER: it is high, or it was said */
    nh_time follow;   /* the bus goes where TXD is */
    nh_time look;     /* at VIO */
    uint8_t is, next; /* mode */
    bool blocked;     /* the time-out holds the driver off until TXD is high */
    bool dominant;    /* by a TXD that stays low */
    bool told;        /* that its wires are too far apart */
} transceiver;

/* VIO has to be looked at, more often while it is missing; so do the wires. */
#define LOOK_WHILE_OFF (100 * NH_US)
#define LOOK_WHILE_ON (5 * NH_MS)

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

static mode wanted(nh_part *p) {
#ifdef PIN_VIO
    if (nh_volts(p, PIN_VIO) < nh_param(p, PARAM_IO_ON))
        return OFF;
#endif
#ifdef PIN_SHDN
    if (nh_level(p, PIN_SHDN))
        return OFF;
#endif
#ifdef PIN_STB
    if (nh_level(p, PIN_STB))
        return STANDBY;
#endif
#ifdef PIN_S
    if (nh_level(p, PIN_S))
        return SILENT;
#endif
#ifdef PIN_RS
    if (nh_level(p, PIN_RS))
        return SILENT;
#endif
    return NORMAL;
}

static void ask(nh_part *p, const transceiver *s) {
    nh_time next = s->ready < s->stuck ? s->ready : s->stuck;
    next = s->follow < next ? s->follow : next;
    nh_wake_at(p, s->look < next ? s->look : next);
}

/* The two transistors of the driver, and RXD, which hears them. */
static void set_bus(nh_part *p, transceiver *s) {
    s->dominant = s->is == NORMAL && !s->blocked && !nh_level(p, PIN_TXD);
    nh_tune(p, ELEM_DOMINANT_H_CLOSED, s->dominant);
    nh_tune(p, ELEM_DOMINANT_L_CLOSED, s->dominant);
    nh_drive(p, PIN_RXD, s->is == OFF ? NH_Z : s->dominant ? NH_LOW : NH_HIGH);
}

static void set_mode(nh_part *p, transceiver *s) {
    bool hears = s->is >= SILENT;
    nh_pass(p, PORT_CAN, PORT_BUS, ticks(nh_param(p, PARAM_SEND)), s->is == NORMAL && !s->blocked);
    nh_pass(p, PORT_BUS, PORT_CAN, ticks(nh_param(p, PARAM_RECEIVE)), hears);
    /* The bus rests at half of the supply, and in standby at ground. */
    nh_tune(p, ELEM_MIDDLE_H_CLOSED, hears);
    nh_tune(p, ELEM_MIDDLE_L_CLOSED, s->is != OFF);
    static const int amps[] = {PARAM_AMPS_OFF, PARAM_AMPS_STANDBY, PARAM_AMPS_SILENT, PARAM_AMPS_NORMAL};
    nh_load(p, PIN_VCC, nh_param(p, amps[s->is]));
#ifdef PIN_VIO
    nh_load(p, PIN_VIO, s->is == OFF ? 0 : nh_param(p, s->is == STANDBY ? PARAM_IO_STANDBY : PARAM_IO_NORMAL));
#endif
    set_bus(p, s);
}

/* TXD that is low when the driver comes on counts from then. */
static void watch(nh_part *p, transceiver *s) {
    double limit = nh_param(p, PARAM_TIMEOUT);
    bool low = s->is == NORMAL && !nh_level(p, PIN_TXD);
    s->stuck = low && !s->blocked && limit > 0 ? nh_now(p) + ticks(limit) : NH_NEVER;
}

static void turn(nh_part *p, transceiver *s, bool at_once) {
    mode next = wanted(p);
    if (next == s->next)
        return;
    s->next = next;
    s->ready = next == s->is ? NH_NEVER : nh_now(p) + (at_once || next == OFF ? 0 : ticks(nh_param(p, PARAM_TURN)));
}

/* The limits of the pins are against ground. */
static void judge(nh_part *p, transceiver *s) {
#ifdef PARAM_APART
    double apart = nh_volts(p, PIN_CANH) - nh_volts(p, PIN_CANL), most = nh_param(p, PARAM_APART);
    if (!s->told && (apart > most || apart < -most)) {
        s->told = true;
        nh_fault(p, "CANH is %.0f V away from CANL, it bears %.0f V", apart, most);
    }
#else
    (void)p, (void)s;
#endif
}

static nh_time next_look(nh_part *p, const transceiver *s) {
#ifdef PIN_VIO
    return nh_now(p) + (s->next == OFF ? LOOK_WHILE_OFF : LOOK_WHILE_ON);
#else
    (void)p, (void)s;
    return NH_NEVER;
#endif
}

static void power(nh_part *p, void *state, bool on) {
    transceiver *s = state;
    if (!on) {
        /* The switches of the circuit stay as they are when the supply goes. */
        s->is = s->next = OFF;
        set_mode(p, s);
        return;
    }
    *s = (transceiver){.follow = NH_NEVER, .ready = NH_NEVER};
    nh_pull(p, PIN_TXD, NH_HIGH);
#ifdef PIN_STB
    nh_pull(p, PIN_STB, STB_REST);
#endif
#ifdef PIN_S
    nh_pull(p, PIN_S, S_REST);
#endif
#ifdef PIN_SHDN
    nh_pull(p, PIN_SHDN, NH_LOW);
#endif
    s->is = s->next = wanted(p);
    set_mode(p, s);
    watch(p, s);
    s->look = next_look(p, s);
    ask(p, s);
}

static void wake(nh_part *p, void *state) {
    transceiver *s = state;
    nh_time now = nh_now(p);
    if (s->look <= now) {
        judge(p, s);
        turn(p, s, true);
        s->look = next_look(p, s);
    }
    if (s->ready <= now) {
        s->ready = NH_NEVER;
        s->is = s->next;
        s->blocked = false;
        set_mode(p, s);
        watch(p, s);
    }
    if (s->follow <= now) {
        s->follow = NH_NEVER;
        set_bus(p, s);
    }
    if (s->stuck <= now) {
        s->stuck = NH_NEVER;
        s->blocked = true;
        set_mode(p, s);
        nh_fault(p, "TXD has been low for %.2g ms: the driver lets go of the bus until TXD is high",
                 nh_param(p, PARAM_TIMEOUT) * 1e3);
    }
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    transceiver *s = state;
    if (pin == PIN_TXD) {
        if (high && s->blocked) {
            s->blocked = false;
            set_mode(p, s);
        }
        watch(p, s);
        s->follow = nh_now(p) + ticks(nh_param(p, PARAM_SEND));
    }
    turn(p, s, false);
    ask(p, s);
}

const nh_model can_transceiver = {
    .name = "can transceiver",
    .state_size = sizeof(transceiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
