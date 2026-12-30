/* A computer that calls a device in the network, for a program outside: one connection, and its bytes both ways, each
 * after its time on the way. */
#include "nh_net.h"

enum {
    ROOM = 32768, /* bytes on their way in one direction */
    PIECES = 512, /* that have set out at different times */
};
#define AGAIN NH_S          /* between two calls */
#define PATIENCE (3 * NH_S) /* for an answer */

typedef struct piece {
    nh_time due;
    uint32_t count;
} piece;

typedef struct way {
    uint32_t first, count;
    uint32_t oldest, pieces;
    piece piece[PIECES];
    uint8_t bytes[ROOM];
} way;

typedef struct computer {
    enum { IDLE, CALLING, TALKS } is;
    nh_time next;    /* another call */
    bool on_its_way; /* a packet that the other side has not taken yet */
    way out, in;
} computer;

static uint32_t address(int last) {
    return 0xc0a80300u + (uint32_t)last;
}

static void say(nh_part *p, nh_packet *m) {
    m->wired = true;
    m->network = (uint16_t)nh_param(p, PARAM_NETWORK);
    m->station = (uint16_t)nh_param(p, PARAM_STATION);
    m->gateway = address((int)nh_param(p, PARAM_HOST));
    nh_net_send(p, m);
}

static void tell(nh_part *p, uint8_t kind) {
    nh_packet m = {.kind = kind};
    say(p, &m);
}

static void empty(way *w) {
    w->first = w->count = w->oldest = w->pieces = 0;
}

static void sets_out(nh_part *p, way *w, uint8_t byte) {
    nh_time due = nh_now(p) + (nh_time)(nh_stimulus(p, STIM_DELAY) * (double)NH_S);
    piece *last = &w->piece[(w->oldest + w->pieces + PIECES - 1) % PIECES];
    if (!w->pieces || last->due < due) {
        if (w->pieces == PIECES) {
            /* The last ones go together. */
            last->due = due;
        } else {
            last = &w->piece[(w->oldest + w->pieces++) % PIECES];
            *last = (piece){.due = due};
        }
    }
    if (w->count == ROOM) {
        nh_fault(p, "more than %d bytes are on their way: a real sender would have to wait, and this one cannot", ROOM);
        return;
    }
    last->count++;
    w->bytes[(w->first + w->count++) % ROOM] = byte;
}

/* The next byte that has arrived. */
static bool arrives(nh_part *p, way *w, uint8_t *byte) {
    while (w->pieces && !w->piece[w->oldest].count) {
        w->oldest = (w->oldest + 1) % PIECES;
        w->pieces--;
    }
    if (!w->pieces || w->piece[w->oldest].due > nh_now(p) || nh_stimulus(p, STIM_HELD) >= 0.5)
        return false;
    *byte = w->bytes[w->first];
    w->first = (w->first + 1) % ROOM;
    w->count--;
    w->piece[w->oldest].count--;
    return true;
}

static void hands_on(nh_part *p, computer *c) {
    uint8_t byte;
    while (arrives(p, &c->in, &byte))
        nh_console(p, byte);
    if (c->is != TALKS || c->on_its_way)
        return;
    nh_packet m = {.kind = NH_NET_DATA};
    while (m.length < NH_NET_BYTES && arrives(p, &c->out, &m.data[m.length]))
        m.length++;
    if (m.length) {
        c->on_its_way = true;
        say(p, &m);
    }
}

static nh_time due(nh_part *p, const way *w) {
    return w->pieces && nh_stimulus(p, STIM_HELD) < 0.5 ? w->piece[w->oldest].due : NH_NEVER;
}

static void plan(nh_part *p, computer *c) {
    hands_on(p, c);
    nh_time in = due(p, &c->in), out = c->is == TALKS && !c->on_its_way ? due(p, &c->out) : NH_NEVER;
    nh_time t = in < out ? in : out;
    nh_wake_at(p, c->next < t ? c->next : t);
}

static void calls(nh_part *p, computer *c) {
    c->is = CALLING;
    c->next = nh_now(p) + PATIENCE;
    nh_packet m = {.kind = NH_NET_OPEN,
                   .address = address(111 + (int)nh_param(p, PARAM_STATION)),
                   .port = (uint16_t)nh_param(p, PARAM_PORT)};
    say(p, &m);
}

/* What is on its way to the program still gets there. */
static void hangs_up(nh_part *p, computer *c, bool calls_again) {
    c->is = IDLE;
    c->on_its_way = false;
    empty(&c->out);
    c->next = calls_again ? nh_now(p) + AGAIN : NH_NEVER;
}

static void turns(nh_part *p, computer *c, bool called) {
    if (called == (c->is != IDLE || c->next != NH_NEVER))
        return;
    if (called) {
        empty(&c->in);
        calls(p, c);
        return;
    }
    if (c->is != IDLE)
        tell(p, NH_NET_CLOSE);
    hangs_up(p, c, false);
}

static void power(nh_part *p, void *state, bool on) {
    computer *c = state;
    if (!on)
        return;
    hangs_up(p, c, false);
    empty(&c->in);
    turns(p, c, nh_stimulus(p, STIM_CALLED) >= 0.5);
    plan(p, c);
}

static void wake(nh_part *p, void *state) {
    computer *c = state;
    if (c->next <= nh_now(p)) {
        if (c->is == CALLING)
            nh_note_once(p, "nobody answers at 192.168.3.%d: keeps calling", 111 + (int)nh_param(p, PARAM_STATION));
        calls(p, c);
    }
    plan(p, c);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    computer *c = state;
    if (index == STIM_CALLED)
        turns(p, c, value >= 0.5);
    plan(p, c);
}

static void console(nh_part *p, void *state, uint8_t byte) {
    computer *c = state;
    if (c->is == TALKS)
        sets_out(p, &c->out, byte);
    else
        nh_note_once(p, "what is typed goes nowhere as long as the device has not answered");
    plan(p, c);
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    computer *c = state;
    nh_packet m;
    if (c->is == IDLE || !nh_net_read(&m, bytes, length) || !m.wired || m.network != nh_param(p, PARAM_NETWORK) ||
        m.station != nh_param(p, PARAM_STATION) || m.address != address((int)nh_param(p, PARAM_HOST)))
        return;
    if (m.kind == NH_NET_OPENED && c->is == CALLING) {
        c->is = TALKS;
        c->next = NH_NEVER;
    } else if (m.kind == NH_NET_REFUSED && c->is == CALLING) {
        nh_note_once(
            p,
            "192.168.3.%d refuses the call at port %d: nobody waits there, or another one is connected; calls again "
            "each second",
            111 + (int)nh_param(p, PARAM_STATION), (int)nh_param(p, PARAM_PORT));
        hangs_up(p, c, true);
    } else if (m.kind == NH_NET_DATA && c->is == TALKS) {
        for (int i = 0; i < m.length; i++)
            sets_out(p, &c->in, m.data[i]);
    } else if (m.kind == NH_NET_TAKEN) {
        c->on_its_way = false;
    } else if (m.kind == NH_NET_CLOSE) {
        hangs_up(p, c, true);
    }
    plan(p, c);
}

const nh_model door = {
    .name = "door",
    .state_size = sizeof(computer),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .console = console,
    .radio = radio,
};
