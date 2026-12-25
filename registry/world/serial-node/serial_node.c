/* A serial port of 8 data bits whose characters are one event each. */
#include "nh_model.h"
#include <math.h>
#include <stdio.h>
#include <string.h>

enum { ROOM = 1024 };

typedef struct node {
    uint8_t queue[ROOM];
    uint16_t first, waiting, sending;
    int8_t digit;  /* the first one of a byte in hex, or -1 */
    bool too_long; /* was said */
    bool wrong;    /* rate, was said */
} node;

static uint32_t bit(nh_part *p) {
    return (uint32_t)(1e12 / nh_param(p, PARAM_BAUD) + 0.5);
}

/* A byte in the frame of this node */
static nh_msg framed(nh_part *p, uint8_t byte) {
    double parity = nh_param(p, PARAM_PARITY), stop = nh_param(p, PARAM_STOP);
    nh_msg m = nh_character(byte, bit(p));
    m.flags = (uint8_t)((parity == 1 ? NH_ODD : parity == 2 ? NH_EVEN : 0) | (stop == 2 ? NH_STOP2 : 0));
    return m;
}

static bool plugged(nh_part *p) {
#ifdef STIM_CONNECTED
    return nh_stimulus(p, STIM_CONNECTED) >= 0.5;
#else
    (void)p;
    return true;
#endif
}

static void go_on(nh_part *p, node *n) {
    if (!plugged(p))
        return;
#ifdef PORT_WIRES
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 0, n->waiting || n->sending);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 0, !(n->waiting || n->sending));
#endif
    while (n->waiting && nh_can_send(p, PORT_LINE)) {
        nh_msg m = framed(p, n->queue[n->first]);
        n->first = (uint16_t)((n->first + 1) % ROOM);
        n->waiting--;
        n->sending++;
        nh_send(p, PORT_LINE, &m);
    }
}

static void power(nh_part *p, void *state, bool on) {
    node *n = state;
    memset(n, 0, sizeof *n);
    n->digit = -1;
    if (!on)
        return;
#ifdef PIN_TX
    nh_drive(p, PIN_TX, plugged(p) ? NH_HIGH : NH_Z);
#endif
    double parity = nh_param(p, PARAM_PARITY), stop = nh_param(p, PARAM_STOP);
    if ((parity != 0 && parity != 1 && parity != 2) || (stop != 1 && stop != 2))
        nh_fault(p, "`parity` is 0, 1 or 2, not %g, and `stop` 1 or 2, not %g", parity, stop);
    nh_msg as = framed(p, 0);
    nh_listen(p, PORT_LINE, &as);
    go_on(p, n);
}

static void put(nh_part *p, node *n, uint8_t byte) {
    if (n->waiting == ROOM) {
        if (!n->too_long)
            nh_fault(p, "more than %d characters are waiting to be sent", ROOM);
        n->too_long = true;
        return;
    }
    n->queue[(n->first + n->waiting++) % ROOM] = byte;
}

static int value(uint8_t c) {
    return c >= '0' && c <= '9'   ? c - '0'
           : c >= 'A' && c <= 'F' ? c - 'A' + 10
           : c >= 'a' && c <= 'f' ? c - 'a' + 10
                                  : -1;
}

static void typed(nh_part *p, void *state, uint8_t byte) {
    node *n = state;
    if (nh_param(p, PARAM_HEX) <= 0) {
        put(p, n, byte);
        go_on(p, n);
        return;
    }
    int v = value(byte);
    if (v < 0) {
        if (byte != ' ' && byte != '\n' && byte != '\r')
            nh_fault(p, "`%c` is no digit of a hexadecimal number", byte);
        if (n->digit >= 0)
            nh_fault(p, "a byte needs two digits");
        n->digit = -1;
        if (byte == '\n')
            go_on(p, n);
    } else if (n->digit < 0) {
        n->digit = (int8_t)v;
    } else {
        put(p, n, (uint8_t)(n->digit << 4 | v));
        n->digit = -1;
    }
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    node *n = state;
    (void)port, (void)m, (void)good;
    n->sending--;
    go_on(p, n);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    node *n = state;
    (void)port;
    char text[4];
    if (!plugged(p))
        return;
    if (m->flags & NH_BAD) {
        /* Zeros at a lower rate are how a break is sent. */
        double own = nh_param(p, PARAM_BAUD), come = 1e12 / m->bit_ps;
        if (!n->wrong && m->data[0] && fabs(come / own - 1) > 0.02) {
            n->wrong = true;
            nh_note(p, "characters come at %.0f baud, but this node listens at %.0f", come, own);
        }
        snprintf(text, sizeof text, "?");
    } else if (nh_param(p, PARAM_HEX) > 0)
        snprintf(text, sizeof text, "%02X ", m->data[0]);
    else {
        nh_console(p, m->data[0]);
        return;
    }
    for (const char *c = text; *c; c++)
        nh_console(p, (uint8_t)*c);
}

#ifdef STIM_CONNECTED
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    nh_drive(p, PIN_TX, plugged(p) ? NH_HIGH : NH_Z);
    go_on(p, state);
}
#endif

const nh_model serial_node = {
    .name = "serial node",
    .state_size = sizeof(node),
    .power = power,
    .console = typed,
#ifdef STIM_CONNECTED
    .stimulus = stimulus,
#endif
    .sent = sent,
    .heard = heard,
};
