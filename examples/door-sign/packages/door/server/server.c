/* server/door_server.py for the simulation: it keeps a page and gives it to whoever asks with a line `sign ..`. What it
 * hears is on the console. What is typed there is a new page, line by line, and counts from its line `end` on. After
 * world/wlan/server.c. */
#include "nh_net.h"

#include <string.h>

enum { PAGE = 1024, LINE = 64 };

typedef struct server_state {
    bool open;
    bool on_its_way; /* a packet that the other side has not taken yet */
    uint16_t with;
    nh_time speaks;
    uint16_t said; /* bytes of the page that have gone out */
    bool saying;

    uint16_t length, drafted, line; /* of the page, of the next one, and where the last line of that begins */
    char page[PAGE], draft[PAGE];

    uint16_t heard;
    char asks[LINE];

    /* An answer to somebody who wants to connect. */
    nh_time answers;
    uint8_t answer;
    uint16_t asked_by;
} server_state;

static nh_time soon(nh_part *p) {
    return nh_now(p) + (nh_time)(nh_stimulus(p, STIM_DELAY) * (double)NH_S);
}

static void say(nh_part *p, uint16_t to, uint8_t kind) {
    nh_packet m = {.kind = kind, .wired = true, .network = (uint16_t)nh_param(p, PARAM_NETWORK), .station = to};
    nh_net_send(p, &m);
}

static void plan(nh_part *p, const server_state *s) {
    nh_wake_at(p, s->answers < s->speaks ? s->answers : s->speaks);
}

static void forget(server_state *s) {
    s->open = s->on_its_way = s->saying = false;
    s->heard = 0;
    s->speaks = NH_NEVER;
}

static void power(nh_part *p, void *state, bool on) {
    server_state *s = state;
    (void)p;
    if (on) {
        forget(s);
        s->answers = NH_NEVER;
    }
}

static void speak(nh_part *p, server_state *s) {
    s->speaks = NH_NEVER;
    if (!s->open || s->on_its_way || !s->saying)
        return;
    nh_packet m = {
        .kind = NH_NET_DATA, .wired = true, .network = (uint16_t)nh_param(p, PARAM_NETWORK), .station = s->with};
    while (s->said < s->length && m.length < NH_NET_BYTES)
        m.data[m.length++] = (uint8_t)s->page[s->said++];
    s->saying = s->said < s->length;
    if (!m.length)
        return;
    s->on_its_way = true;
    nh_net_send(p, &m);
}

static void wake(nh_part *p, void *state) {
    server_state *s = state;
    nh_time now = nh_now(p);
    if (s->answers <= now) {
        s->answers = NH_NEVER;
        if (s->answer == NH_NET_OPENED) {
            forget(s);
            s->open = true;
            s->with = s->asked_by;
        }
        say(p, s->asked_by, s->answer);
    }
    if (s->speaks <= now)
        speak(p, s);
    plan(p, s);
}

static void hears(nh_part *p, server_state *s, uint8_t byte) {
    nh_console(p, byte);
    if (byte != '\n') {
        if (s->heard < LINE)
            s->asks[s->heard++] = (char)byte;
        return;
    }
    if (s->heard >= 5 && !memcmp(s->asks, "sign ", 5) && nh_stimulus(p, STIM_SILENT) < 0.5) {
        s->said = 0;
        s->saying = true;
        s->speaks = soon(p);
    }
    s->heard = 0;
}

static void radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    server_state *s = state;
    nh_packet m;
    if (!nh_net_read(&m, bytes, length) || !m.wired || m.network != nh_param(p, PARAM_NETWORK))
        return;
    bool mine = s->open && s->with == m.station;
    if (m.kind == NH_NET_OPEN && m.address == 0xc0a80300u + (uint32_t)nh_param(p, PARAM_HOST)) {
        /* One that comes anew has forgotten the connection that it had. */
        bool takes = nh_stimulus(p, STIM_CONNECTED) >= 0.5 && m.port == nh_param(p, PARAM_PORT) && (!s->open || mine);
        s->answer = takes ? NH_NET_OPENED : NH_NET_REFUSED;
        s->asked_by = m.station;
        s->answers = soon(p);
    } else if (mine && m.kind == NH_NET_DATA) {
        for (int i = 0; i < m.length; i++)
            hears(p, s, m.data[i]);
    } else if (mine && m.kind == NH_NET_TAKEN) {
        s->on_its_way = false;
        speak(p, s);
    } else if (mine && m.kind == NH_NET_CLOSE) {
        forget(s);
    }
    plan(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    server_state *s = state;
    if (index == STIM_CONNECTED && value < 0.5) {
        if (s->open)
            say(p, s->with, NH_NET_CLOSE);
        if (s->answers != NH_NEVER)
            s->answer = NH_NET_REFUSED;
        forget(s);
        plan(p, s);
    }
}

static void console(nh_part *p, void *state, uint8_t byte) {
    server_state *s = state;
    if (s->drafted == PAGE) {
        nh_fault(p, "a page of more than %d bytes", PAGE);
        return;
    }
    s->draft[s->drafted++] = (char)byte;
    if (byte != '\n')
        return;
    if (s->drafted - s->line == 4 && !memcmp(s->draft + s->line, "end\n", 4)) {
        memcpy(s->page, s->draft, s->drafted);
        s->length = s->drafted;
        s->drafted = s->line = 0;
    } else {
        s->line = s->drafted;
    }
}

const nh_model door_server = {
    .name = "door server",
    .state_size = sizeof(server_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .console = console,
    .radio = radio,
};
