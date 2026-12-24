/* A program that calls, like `nc` in a loop. What it hears is on the console, and what is typed there it says; before
 * the device has answered, it keeps that. While a connection lasts it asks whether the other side is still there, as
 * TCP does with "keepalive": a device that has lost its supply says no goodbye. */
#include "nh_net.h"

enum { TYPED = 8192 };
/* Between two calls, and as long as it waits for an answer. */
#define AGAIN NH_S
/* Between two questions, and how long it bears silence: set by the program, a system by itself waits for hours. */
#define ASKS NH_S
#define SILENCE (5 * NH_S)

typedef struct client_state {
    bool open;
    bool on_its_way; /* a packet that the device has not taken yet */
    nh_time calls, speaks, asks, heard;
    uint16_t first, typed;
    uint8_t text[TYPED];
} client_state;

static uint16_t own(nh_part *p) {
    /* Eight numbers for each address; a caller of this kind needs one. */
    return (uint16_t)(NH_NET_ON_WIRE | ((uint32_t)nh_param(p, PARAM_ADDRESS) & 0xff) << 3);
}
static nh_time soon(nh_part *p) {
    double s = nh_stimulus(p, STIM_DELAY);
    return nh_now(p) + (nh_time)((s > 1e-3 ? s < 0.2 ? s : 0.2 : 1e-3) * (double)NH_S);
}
static nh_packet packet(nh_part *p, uint8_t kind) {
    return (nh_packet){.kind = kind, .wired = true, .network = (uint16_t)nh_param(p, PARAM_NETWORK), .station = own(p)};
}
static void say(nh_part *p, uint8_t kind) {
    nh_packet m = packet(p, kind);
    nh_net_send(p, &m);
}
static void plan(nh_part *p, const client_state *s) {
    nh_time next = s->calls < s->speaks ? s->calls : s->speaks;
    nh_wake_at(p, s->asks < next ? s->asks : next);
}

static void rest(client_state *s, nh_time calls) {
    s->open = s->on_its_way = false;
    s->speaks = s->asks = NH_NEVER;
    s->calls = calls;
}

static void power(nh_part *p, void *state, bool on) {
    client_state *s = state;
    if (!on)
        return;
    rest(s, nh_stimulus(p, STIM_CONNECTED) >= 0.5 ? soon(p) : NH_NEVER);
    plan(p, s);
}

static void speak(nh_part *p, client_state *s) {
    s->speaks = NH_NEVER;
    if (!s->open || s->on_its_way || !s->typed)
        return;
    nh_packet m = packet(p, NH_NET_DATA);
    while (s->typed && m.length < NH_NET_BYTES) {
        m.data[m.length++] = s->text[s->first];
        s->first = (uint16_t)((s->first + 1) % TYPED);
        s->typed--;
    }
    s->on_its_way = true;
    nh_net_send(p, &m);
}

static void wake(nh_part *p, void *state) {
    client_state *s = state;
    nh_time now = nh_now(p);
    if (s->asks <= now && s->heard + SILENCE <= now) {
        rest(s, now);
    } else if (s->asks <= now) {
        say(p, NH_NET_ALIVE);
        s->asks = now + ASKS;
    }
    if (s->calls <= now) {
        s->calls = now + AGAIN;
        nh_packet m = packet(p, NH_NET_OPEN);
        m.port = (uint16_t)nh_param(p, PARAM_PORT);
        m.address = 0xc0a80300u + (uint32_t)nh_param(p, PARAM_HOST);
        m.gateway = 0xc0a80300u + (uint32_t)nh_param(p, PARAM_ADDRESS);
        nh_net_send(p, &m);
    }
    if (s->speaks <= now)
        speak(p, s);
    plan(p, s);
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    client_state *s = state;
    nh_packet m;
    if (!nh_net_read(&m, bytes, length) || !m.wired || m.network != nh_param(p, PARAM_NETWORK) || m.station != own(p))
        return;
    s->heard = nh_now(p);
    if (m.kind == NH_NET_OPENED && s->calls != NH_NEVER && !s->open) {
        rest(s, NH_NEVER);
        s->open = true;
        s->asks = s->heard + ASKS;
        if (s->typed)
            s->speaks = soon(p);
    } else if (m.kind == NH_NET_DATA && s->open) {
        for (int i = 0; i < m.length; i++)
            nh_console(p, m.data[i]);
        say(p, NH_NET_TAKEN);
    } else if (m.kind == NH_NET_DATA) {
        say(p, NH_NET_CLOSE);
    } else if (m.kind == NH_NET_TAKEN && s->on_its_way) {
        s->on_its_way = false;
        speak(p, s);
    } else if (m.kind == NH_NET_CLOSE && s->open) {
        rest(s, nh_now(p) + AGAIN);
    }
    plan(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    client_state *s = state;
    if (index != STIM_CONNECTED)
        return;
    bool runs = s->open || s->calls != NH_NEVER;
    if (value >= 0.5 && !runs) {
        rest(s, soon(p));
    } else if (value < 0.5 && runs) {
        if (s->open)
            say(p, NH_NET_CLOSE);
        rest(s, NH_NEVER);
    }
    plan(p, s);
}

static void console(nh_part *p, void *state, uint8_t byte) {
    client_state *s = state;
    if (s->typed == TYPED) {
        nh_fault(p, "more than %d bytes typed ahead: 0x%02x is lost", TYPED, byte);
        return;
    }
    s->text[(s->first + s->typed++) % TYPED] = byte;
    if (s->open && s->speaks == NH_NEVER && !s->on_its_way)
        s->speaks = soon(p);
    plan(p, s);
}

const nh_model client = {
    .name = "client",
    .state_size = sizeof(client_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .console = console,
    .radio = radio,
};
