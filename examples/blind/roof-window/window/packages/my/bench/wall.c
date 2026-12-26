/* The wall's side of the talk, as link.h has it. */
#include "nh_model.h"

#define BIT_PS 26041667u /* 38400 baud */

typedef struct {
    uint8_t out[3], sent;
    uint8_t in[8], have;
    uint8_t doing, fault;
    bool above, told;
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

static void say(nh_part *p, const char *text) {
    for (; *text; text++)
        nh_console(p, (uint8_t)*text);
}

static void power(nh_part *p, void *st, bool on) {
    (void)st;
    if (!on)
        return;
    nh_drive(p, PIN_TX, NH_HIGH);
    nh_drive(p, PIN_R, NH_HIGH);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 50 * NH_NS, true);
    nh_wake_at(p, 50 * NH_MS);
}

static void wake(nh_part *p, void *st) {
    static const uint8_t orders[] = {0x11, 0x22, 0x44, 0x88};
    state *s = st;
    int order = nh_stimulus(p, STIM_PRESSED) > 0.5 ? 3 : (int)(nh_stimulus(p, STIM_ORDER) + 0.5);
    s->out[0] = 0xa5;
    s->out[1] = orders[order < 0 ? 0 : order > 3 ? 3 : order];
    s->out[2] = check(s->out, 2);
    s->sent = 0;
    s->have = 0;
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 50 * NH_NS, false);
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 50 * NH_NS, true);
    nh_msg m = nh_character(s->out[0], BIT_PS);
    nh_send(p, PORT_LINE, &m);
    nh_wake_at(p, nh_now(p) + 100 * NH_MS);
}

static void sent(nh_part *p, void *st, int port, const nh_msg *m, bool good) {
    (void)m;
    (void)good;
    state *s = st;
    if (port != PORT_LINE)
        return;
    if (++s->sent < 3) {
        nh_msg next = nh_character(s->out[s->sent], BIT_PS);
        nh_send(p, PORT_LINE, &next);
        return;
    }
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 50 * NH_NS, false);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 50 * NH_NS, true);
}

static void heard(nh_part *p, void *st, int port, const nh_msg *m) {
    state *s = st;
    if (port != PORT_LINE || (m->flags & NH_BAD))
        return;
    uint8_t byte = m->data[0];
    if (s->have == 0 && byte != 0x5a)
        return;
    s->in[s->have++] = byte;
    if (s->have < 8)
        return;
    s->have = 0;
    if (check(s->in, 7) != s->in[7])
        return;
    static const char *const does[] = {"still\n", "opening\n", "closing\n", "back\n", "setup\n", "shut\n"};
    static const char *const wrong[] = {"fine\n",   "HAND\n", "STUCK\n", "BLIND\n",
                                        "MAGNET\n", "SAME\n", "UNSET\n", "WEAK\n"};
    int tenths = (int16_t)(s->in[3] | s->in[4] << 8);
    /* Only what is new, and of the angle only on which side of 2 degrees it is: a number that is read ten times a
     * second skips some of those in between. */
    uint8_t doing = s->in[1] < 6 ? s->in[1] : 0, fault = s->in[2] < 8 ? s->in[2] : 0;
    bool above = s->above ? tenths > 18 : tenths > 22;
    if (!s->told || doing != s->doing)
        say(p, does[doing]);
    if (fault != s->fault)
        say(p, wrong[fault]);
    if (above != s->above)
        say(p, above ? "above 2\n" : "below 2\n");
    s->told = true;
    s->doing = doing;
    s->fault = fault;
    s->above = above;
}

const nh_model wall_stand_in = {
    .name = "wall_stand_in", .state_size = sizeof(state), .power = power, .wake = wake, .sent = sent, .heard = heard};
