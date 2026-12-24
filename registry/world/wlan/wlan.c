/* An access point: lets stations in, and passes on what they and the computers behind it say to each other. */
#include "nh_net.h"

enum { STATIONS = 16 };
#define GATEWAY 0xc0a80301u /* 192.168.3.1 */

static const char *const names[][2] = {{"espressif", "1234567890"}, {"Bolts, \"nuts\" \\ more", "a,b\"c\\d"}};

typedef struct station {
    bool member;
    bool wrong;
    nh_time answer; /* to its wish to get in; NH_NEVER: it has none */
} station;

typedef struct access_point {
    bool on;
    station stations[STATIONS];
    nh_time beacon;
} access_point;

static uint16_t number(nh_part *p) {
    return (uint16_t)nh_param(p, PARAM_NETWORK);
}

static void say(nh_part *p, uint16_t to, uint8_t kind) {
    nh_packet m = {.kind = kind, .network = number(p), .station = to};
    nh_net_send(p, &m);
}

static void plan(nh_part *p, const access_point *a) {
    nh_time t = a->on ? a->beacon : NH_NEVER;
    for (int i = 0; a->on && i < STATIONS; i++)
        t = a->stations[i].answer < t ? a->stations[i].answer : t;
    nh_wake_at(p, t);
}

/* Whoever had been here before is a stranger afterwards. */
static void begin(nh_part *p, access_point *a, bool on) {
    a->on = on;
    for (int i = 0; i < STATIONS; i++)
        a->stations[i] = (station){.answer = NH_NEVER};
    a->beacon = nh_now(p) + NH_MS;
    plan(p, a);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    bool known = number(p) >= 1 && number(p) <= sizeof names / sizeof *names;
    if (!known)
        nh_fault(p, "there is no network %g, only 1 and 2", nh_param(p, PARAM_NETWORK));
    begin(p, state, known && nh_stimulus(p, STIM_CONNECTED) >= 0.5);
}

static void let_in(nh_part *p, station *s, uint16_t who) {
    s->answer = NH_NEVER;
    s->member = !s->wrong;
    if (s->wrong) {
        say(p, who, NH_NET_WRONG_WORD);
        return;
    }
    nh_packet m = {.kind = NH_NET_WELCOME,
                   .network = number(p),
                   .station = who,
                   .address = GATEWAY + 110 + who,
                   .gateway = GATEWAY,
                   .mask = 0xffffff00u};
    nh_net_send(p, &m);
}

static void wake(nh_part *p, void *state) {
    access_point *a = state;
    nh_time now = nh_now(p);
    if (a->beacon <= now) {
        say(p, 0, NH_NET_HERE);
        a->beacon += NH_NET_BEACON;
    }
    for (uint16_t i = 0; i < STATIONS; i++)
        if (a->stations[i].answer <= now)
            let_in(p, &a->stations[i], i);
    plan(p, a);
}

static void pass_on(nh_part *p, nh_packet *m) {
    if (m->kind == NH_NET_OPEN && m->name[0]) {
        if (strcmp(m->name, "server.example") != 0) {
            say(p, m->station, NH_NET_NO_HOST);
            return;
        }
        m->address = GATEWAY + 101;
        m->name[0] = 0;
    }
    if (m->kind == NH_NET_OPEN && m->address == GATEWAY) {
        say(p, m->station, NH_NET_REFUSED);
        return;
    }
    m->wired = !m->wired;
    nh_net_send(p, m);
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    access_point *a = state;
    nh_packet m;
    if (!a->on || !nh_net_read(&m, bytes, length) || m.station >= STATIONS)
        return;
    station *s = &a->stations[m.station];
    if (m.kind == NH_NET_JOIN) {
        const char *const *mine = names[number(p) - 1];
        if (strcmp(m.name, mine[0]) == 0)
            *s = (station){.answer = nh_now(p) + (nh_time)(nh_stimulus(p, STIM_ADMISSION) * (double)NH_S),
                           .wrong = strcmp(m.word, mine[1]) != 0};
    } else if (m.network != number(p) || m.kind == NH_NET_HERE) {
        return;
    } else if (!s->member) {
        if (!m.wired)
            say(p, m.station, NH_NET_LEAVE);
    } else if (m.kind == NH_NET_LEAVE) {
        *s = (station){.answer = NH_NEVER};
    } else if (m.kind >= NH_NET_OPEN) {
        pass_on(p, &m);
    }
    plan(p, a);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    access_point *a = state;
    if (index == STIM_CONNECTED && (value >= 0.5) != a->on)
        begin(p, a, value >= 0.5);
}

const nh_model wlan = {
    .name = "wlan",
    .state_size = sizeof(access_point),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .radio = radio,
};
