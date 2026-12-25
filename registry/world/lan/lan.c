/* A switch says that it is there, and that it is gone. What the others say on the wire they hear themselves. */
#include "nh_net.h"

typedef struct lan_state {
    bool there;
} lan_state;

static void say(nh_part *p, uint8_t kind) {
    nh_packet m = {.kind = kind, .wired = true, .network = (uint16_t)nh_param(p, PARAM_NETWORK)};
    nh_net_send(p, &m);
}

static void plug(nh_part *p, lan_state *s, bool in) {
    if (s->there && !in)
        say(p, NH_NET_LEAVE);
    s->there = in;
    nh_wake_at(p, in ? nh_now(p) + NH_MS : NH_NEVER);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        plug(p, state, nh_stimulus(p, STIM_CONNECTED) >= 0.5);
}

static void wake(nh_part *p, void *state) {
    (void)state;
    say(p, NH_NET_HERE);
    nh_wake_at(p, nh_now(p) + NH_NET_BEACON);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    lan_state *s = state;
    if (index == STIM_CONNECTED && (value >= 0.5) != s->there)
        plug(p, s, value >= 0.5);
}

const nh_model lan = {
    .name = "lan",
    .state_size = sizeof(lan_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
