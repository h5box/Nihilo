/* The window's side of the talk, as link.h has it, and a motor that takes 0.3 A while it turns. */
#include "nh_model.h"

#define BIT_PS 26041667u /* 38400 baud */

typedef struct {
    uint8_t in[3], have;
    uint8_t out[8], sent;
    uint8_t order;
    bool answering;
    nh_time until, last;
    double angle;
} state;

static uint8_t check(const uint8_t *b, int n) {
    uint8_t crc = 0xff;
    while (n--) {
        crc ^= *b++;
        for (int i = 0; i < 8; i++)
            crc = crc & 0x80 ? (uint8_t)(crc << 1 ^ 0x07) : (uint8_t)(crc << 1);
    }
    return crc;
}

static bool alive(nh_part *p) {
    return nh_stimulus(p, STIM_CONNECTED) > 0.5 && nh_volts(p, PIN_V) > 10;
}

static void power(nh_part *p, void *st, bool on) {
    (void)st;
    if (!on)
        return;
    nh_drive(p, PIN_TX, NH_HIGH);
    nh_drive(p, PIN_R, NH_HIGH);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 50 * NH_NS, true);
    nh_wake_at(p, NH_MS);
}

static void begin(nh_part *p, state *s, int motion) {
    if (s->angle < 0.7 && nh_stimulus(p, STIM_AJAR) > 0.5)
        s->angle = 0.7;
    int tenths = (int)(s->angle * 10 + 0.5);
    s->out[0] = 0x5a;
    s->out[1] = (uint8_t)(!motion && s->angle < 0.2 ? 5 : motion); /* 5: shut */
    s->out[2] = (uint8_t)(nh_stimulus(p, STIM_SAYS) + 0.5);
    s->out[3] = (uint8_t)tenths;
    s->out[4] = (uint8_t)(tenths >> 8);
    s->out[5] = motion ? 30 : 0;
    s->out[6] = 23;
    s->out[7] = check(s->out, 7);
    s->sent = 0;
    s->answering = true;
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 50 * NH_NS, false);
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 50 * NH_NS, true);
    nh_msg m = nh_character(s->out[0], BIT_PS);
    nh_send(p, PORT_LINE, &m);
}

static void wake(nh_part *p, void *st) {
    state *s = st;
    double dt = (double)(nh_now(p) - s->last) / (double)NH_S;
    s->last = nh_now(p);
    int motion = 0;
    if (alive(p) && nh_now(p) < s->until) {
        if (s->order == 0x22 && s->angle < 38.4) {
            s->angle += 12 * dt;
            motion = 1;
        } else if (s->order == 0x44 && s->angle > 0) {
            s->angle -= 12 * dt;
            motion = 2;
            if (s->angle < 0)
                s->angle = 0;
        }
    }
    nh_tune(p, ELEM_EATS_OHMS, motion ? 80 : 4700);
    if (s->have == 3) {
        s->have = 0;
        if (alive(p) && check(s->in, 2) == s->in[2]) {
            s->order = s->in[1];
            s->until = nh_now(p) + 300 * NH_MS;
            begin(p, s, motion);
        }
    }
    nh_wake_at(p, nh_now(p) + NH_MS);
}

static void sent(nh_part *p, void *st, int port, const nh_msg *m, bool good) {
    (void)m;
    (void)good;
    state *s = st;
    if (port != PORT_LINE)
        return;
    if (++s->sent < 8) {
        nh_msg next = nh_character(s->out[s->sent], BIT_PS);
        nh_send(p, PORT_LINE, &next);
        return;
    }
    s->answering = false;
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 50 * NH_NS, false);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 50 * NH_NS, true);
}

static void heard(nh_part *p, void *st, int port, const nh_msg *m) {
    (void)p;
    state *s = st;
    if (port != PORT_LINE || s->answering || s->have == 3 || (m->flags & NH_BAD))
        return;
    if (s->have == 0 && m->data[0] != 0xa5)
        return;
    s->in[s->have++] = m->data[0];
}

const nh_model window_stand_in = {
    .name = "window_stand_in", .state_size = sizeof(state), .power = power, .wake = wake, .sent = sent, .heard = heard};
