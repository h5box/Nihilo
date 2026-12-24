/* A controller on SPI whose words are one event each. */
#include "nh_model.h"
#include <stdio.h>
#include <string.h>

enum { ROOM = 1024, END = 0x100 };

typedef enum { RESTING, SELECTING, TALKING, LETTING_GO, PAUSING } phase;

typedef struct node {
    uint16_t queue[ROOM]; /* bytes, and END behind each line */
    uint16_t first, waiting;
    uint16_t lines; /* complete ones in the queue */
    uint8_t phase, underway;
    int8_t digit;  /* the first one of a byte in hex, or -1 */
    bool too_long; /* was said */
} node;

static uint32_t bit(nh_part *p) {
    return (uint32_t)(1e12 / nh_param(p, PARAM_HERTZ) + 0.5);
}

static uint8_t mode(nh_part *p) {
    int m = (int)nh_param(p, PARAM_MODE);
    return (uint8_t)((m & 1 ? NH_CPHA : 0) | (m & 2 ? NH_CPOL : 0));
}

static void enter(nh_part *p, node *n, phase next, nh_time t) {
    n->phase = next;
    nh_wake_at(p, nh_now(p) + t);
}

static void go_on(nh_part *p, node *n) {
    if (nh_stimulus(p, STIM_CONNECTED) < 0.5)
        return;
    if (n->phase == RESTING && n->lines) {
        nh_drive(p, PIN_CS, NH_LOW);
        enter(p, n, SELECTING, bit(p) / 2);
    }
    if (n->phase != TALKING)
        return;
    while (n->waiting && n->queue[n->first] != END && nh_can_send(p, PORT_SPI)) {
        nh_msg m = nh_spi_word(n->queue[n->first], 8, bit(p), mode(p));
        n->first = (uint16_t)((n->first + 1) % ROOM);
        n->waiting--;
        n->underway++;
        nh_send(p, PORT_SPI, &m);
    }
    if (!n->underway)
        enter(p, n, LETTING_GO, bit(p) / 2);
}

/* Its lines at rest; none of them is held while it is not connected. */
static void rest(nh_part *p) {
    if (nh_stimulus(p, STIM_CONNECTED) < 0.5) {
        nh_drive(p, PIN_CS, NH_Z);
        nh_drive(p, PIN_SCK, NH_Z);
        nh_drive(p, PIN_MOSI, NH_Z);
        return;
    }
    nh_drive(p, PIN_CS, NH_HIGH);
    nh_drive(p, PIN_SCK, mode(p) & NH_CPOL ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_MOSI, NH_LOW);
}

static void power(nh_part *p, void *state, bool on) {
    node *n = state;
    n->digit = -1;
    if (on)
        rest(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    node *n = state;
    (void)index, (void)value;
    /* A transfer under way is lost, and with it what waits. */
    n->phase = RESTING;
    n->first = n->waiting = n->lines = 0;
    nh_wake_at(p, NH_NEVER);
    rest(p);
}

static void wake(nh_part *p, void *state) {
    node *n = state;
    switch ((phase)n->phase) {
    case SELECTING:
        n->phase = TALKING;
        go_on(p, n);
        break;
    case LETTING_GO:
        nh_drive(p, PIN_CS, NH_HIGH);
        n->first = (uint16_t)((n->first + 1) % ROOM);
        n->waiting--;
        n->lines--;
        nh_console(p, '\n');
        enter(p, n, PAUSING, (nh_time)(nh_param(p, PARAM_GAP) * 1e12 + 0.5));
        break;
    case PAUSING:
        n->phase = RESTING;
        go_on(p, n);
        break;
    default:
        break;
    }
}

static void put(nh_part *p, node *n, uint16_t what) {
    if (n->waiting == ROOM) {
        if (!n->too_long)
            nh_fault(p, "more than %d bytes are waiting to be sent", ROOM);
        n->too_long = true;
        return;
    }
    n->queue[(n->first + n->waiting++) % ROOM] = what;
    if (what == END)
        n->lines++;
}

static int value(uint8_t c) {
    return c >= '0' && c <= '9'   ? c - '0'
           : c >= 'A' && c <= 'F' ? c - 'A' + 10
           : c >= 'a' && c <= 'f' ? c - 'a' + 10
                                  : -1;
}

static void typed(nh_part *p, void *state, uint8_t byte) {
    node *n = state;
    int v = value(byte);
    if (v < 0) {
        if (byte != ' ' && byte != '\n' && byte != '\r')
            nh_fault(p, "`%c` is no digit of a hexadecimal number", byte);
        if (n->digit >= 0)
            nh_fault(p, "a byte needs two digits");
        n->digit = -1;
        if (byte == '\n') {
            put(p, n, END);
            go_on(p, n);
        }
    } else if (n->digit < 0) {
        n->digit = (int8_t)v;
    } else {
        put(p, n, (uint16_t)(n->digit << 4 | v));
        n->digit = -1;
    }
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    node *n = state;
    (void)port;
    char text[4] = "? ";
    if (!(m->flags & NH_BAD))
        snprintf(text, sizeof text, "%02X ", m->data[0]);
    for (const char *c = text; *c; c++)
        nh_console(p, (uint8_t)*c);
    n->underway--;
    go_on(p, n);
}

const nh_model spi_node = {
    .name = "SPI node",
    .state_size = sizeof(node),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .console = typed,
    .heard = heard,
};
