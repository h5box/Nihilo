/* Modules on one line: the one that a sound request names answers 5 ms after its last byte. */
#include "nh_model.h"

typedef struct {
    uint8_t in[8], out[9];
    int got, sent, done;
    bool talking;
    nh_time last, runs; /* when their controllers get their supply */
} state;

static unsigned crc16(const uint8_t *bytes, int n) {
    unsigned crc = 0xffff;
    while (n--) {
        crc ^= *bytes++;
        for (int i = 0; i < 8; i++)
            crc = crc & 1 ? crc >> 1 ^ 0xa001 : crc >> 1;
    }
    return crc;
}

static uint32_t bit(nh_part *p) {
    return (uint32_t)(1e12 / nh_param(p, PARAM_BAUD));
}

static void power(nh_part *p, void *v, bool on) {
    state *s = v;
    nh_tune(p, ELEM_ALL_AMPS, 0);
    if (!on)
        return;
    s->runs = nh_now(p) + 120 * NH_MS;
    nh_wake_at(p, s->runs);
    nh_msg as = {.bit_ps = bit(p), .bits = 8};
    nh_listen(p, PORT_OWN, &as);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 40 * NH_NS, true);
}

static void more(nh_part *p, state *s) {
    while (s->sent < (int)sizeof s->out && nh_can_send(p, PORT_OWN)) {
        nh_msg m = nh_character(s->out[s->sent++], bit(p));
        nh_send(p, PORT_OWN, &m);
    }
}

static void wake(nh_part *p, void *v) {
    state *s = v;
    const uint8_t *in = s->in;
    static const uint8_t registers[5] = {3, 0, 0, 0, 2};
    if (nh_now(p) >= s->runs)
        nh_tune(p, ELEM_ALL_AMPS, 0.9);
    if (s->talking || s->got != 8 || crc16(in, 8) != 0)
        return;
    for (int i = 0; i < 5; i++)
        if (in[i + 1] != registers[i])
            return;
    if (in[0] < 1 || in[0] > nh_stimulus(p, STIM_ANSWERING) + 0.5)
        return;
    bool hot = in[0] == (int)(nh_stimulus(p, STIM_HOTTEST) + 0.5);
    int tenths = hot ? (int)(10 * nh_stimulus(p, STIM_DEGREES) + 0.5) : 450;
    const uint8_t answer[7] = {in[0], 3, 4, (uint8_t)(tenths >> 8), (uint8_t)tenths, 0, 0};
    for (int i = 0; i < 7; i++)
        s->out[i] = answer[i];
    unsigned crc = crc16(answer, 7);
    s->out[7] = (uint8_t)crc;
    s->out[8] = (uint8_t)(crc >> 8);
    s->sent = s->done = s->got = 0;
    s->talking = true;
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 40 * NH_NS, false);
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 40 * NH_NS, true);
    more(p, s);
}

static void sent(nh_part *p, void *v, int port, const nh_msg *m, bool good) {
    state *s = v;
    (void)m;
    (void)good;
    if (port != PORT_OWN || !s->talking)
        return;
    s->done++;
    more(p, s);
    if (s->done < (int)sizeof s->out)
        return;
    s->talking = false;
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 40 * NH_NS, false);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 40 * NH_NS, true);
}

/* A pause of 3 ms begins a new frame. A character that is damaged counts, with a wrong value. */
static void heard(nh_part *p, void *v, int port, const nh_msg *m) {
    state *s = v;
    if (port != PORT_OWN || s->talking || nh_now(p) < s->runs)
        return;
    if (nh_now(p) - s->last > 3 * NH_MS)
        s->got = 0;
    s->last = nh_now(p);
    if (s->got < (int)sizeof s->in)
        s->in[s->got] = m->flags & NH_BAD ? (uint8_t)(m->data[0] ^ 0xa5) : m->data[0];
    s->got++;
    nh_wake_at(p, nh_now(p) + 5 * NH_MS);
}

const nh_model modules = {
    .name = "modules", .state_size = sizeof(state), .power = power, .wake = wake, .heard = heard, .sent = sent};
