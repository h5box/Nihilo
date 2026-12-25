/* A PLC with the usual loop: ask, wait up to 60 ms, say what came, ask the next. */
#include "node.h"

typedef struct {
    node n;
    int address;
    bool waiting, drill;
    nh_time tick, limit;
} state;

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}

static void say_number(nh_part *p, int value) {
    char digits[12];
    int n = 0;
    if (value < 0) {
        say(p, "-");
        value = -value;
    }
    do
        digits[n++] = (char)('0' + value % 10);
    while (value /= 10);
    while (n)
        nh_console(p, (uint8_t)digits[--n]);
}

static void begin(nh_part *p, const state *s) {
    say_number(p, s->address);
    say(p, ": ");
}

/* "1: 85.1 near 85": within the 3 K that the customer allows, for the temperatures that the scenarios use; else "off".
 */
static void say_temperature(nh_part *p, int tenths) {
    static const int marks[] = {-10, 25, 40, 60, 85, 100, 120, 130};
    if (tenths < 0)
        say(p, "-");
    int size = tenths < 0 ? -tenths : tenths;
    say_number(p, size / 10);
    say(p, ".");
    say_number(p, size % 10);
    bool near = false;
    for (int i = 0; i < (int)(sizeof marks / sizeof *marks); i++) {
        int off = tenths - 10 * marks[i];
        if (off < -30 || off > 30)
            continue;
        say(p, " near ");
        say_number(p, marks[i]);
        near = true;
    }
    say(p, near ? "\n" : " off\n");
}

static void judge(nh_part *p, state *s) {
    const uint8_t *in = s->n.in;
    int got = s->n.got;
    s->waiting = false;
    begin(p, s);
    /* A line on which a broken module weighs gives a wrong character when the last talker lets go. */
    if (got > 5 && in[1] & 0x80)
        got = 5;
    if (got > 9)
        got = 9;
    if (got == 0 || (got == 1 && in[0] == 0)) {
        say(p, "silent\n");
    } else if (got < 5 || node_crc(in, got - 2) != (in[got - 2] | in[got - 1] << 8) || in[0] != s->address) {
        say(p, "garbled\n");
    } else if (in[1] == 0x83) {
        say(p, "error ");
        say_number(p, in[2]);
        say(p, "\n");
    } else if (in[1] != 3 || in[2] != 4 || got != 9) {
        say(p, "garbled\n");
    } else if (in[3] == 0x7f && in[4] == 0xff) {
        say(p, "no temperature, state ");
        say_number(p, in[5] << 8 | in[6]);
        say(p, "\n");
    } else {
        say_temperature(p, (int16_t)(in[3] << 8 | in[4]));
    }
}

static void power(nh_part *p, void *v, bool on) {
    state *s = v;
    if (!on)
        return;
    node_on(p);
    s->address = 2;
    s->tick = (nh_time)(nh_param(p, PARAM_EVERY) * 1e12);
    nh_wake_at(p, s->tick);
}

static void wake(nh_part *p, void *v) {
    state *s = v;
    if (s->waiting) {
        judge(p, s);
        nh_wake_at(p, s->tick);
        return;
    }
    s->tick += (nh_time)(nh_param(p, PARAM_EVERY) * 1e12);
    if (nh_stimulus(p, STIM_ASKING) < 0.5) {
        nh_wake_at(p, s->tick);
        return;
    }
    static const uint8_t write[6] = {1, 6, 0, 240, 0xde, 0xad};
    s->address = 3 - s->address;
    const uint8_t read[6] = {(uint8_t)s->address, 3, 0, 0, 0, 2};
    bool drill = s->drill && s->address == 1;
    if (drill)
        s->drill = false;
    for (int i = 0; i < 6; i++)
        s->n.out[i] = drill ? write[i] : read[i];
    node_talk(p, &s->n, 6);
}

static void stimulus(nh_part *p, void *v, int index, double value) {
    state *s = v;
    (void)p;
    if (index == STIM_DRILL && value >= 0.5)
        s->drill = true; /* kept until the turn of address 1 */
}

static void sent(nh_part *p, void *v, int port, const nh_msg *m, bool good) {
    state *s = v;
    (void)m;
    (void)good;
    if (port != PORT_OWN || !node_sent(p, &s->n))
        return;
    s->waiting = true;
    s->limit = nh_now(p) + 60 * NH_MS;
    nh_wake_at(p, s->limit);
}

static void heard(nh_part *p, void *v, int port, const nh_msg *m) {
    state *s = v;
    if (port != PORT_OWN || !s->waiting)
        return;
    node_heard(p, &s->n, m);
    /* complete after 3 ms of silence */
    nh_time done = nh_now(p) + 3 * NH_MS;
    nh_wake_at(p, done < s->limit ? done : s->limit);
}

const nh_model plc = {.name = "plc",
                      .state_size = sizeof(state),
                      .power = power,
                      .wake = wake,
                      .stimulus = stimulus,
                      .heard = heard,
                      .sent = sent};
