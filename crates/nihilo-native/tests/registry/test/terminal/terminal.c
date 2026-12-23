/* terminal.c - sends what is typed and shows what arrives, 8N1. */
#include "nh_model.h"

typedef struct state {
    uint8_t queue[256];
    uint32_t first, count;
    uint32_t sending, receiving; /* bits of the frames under way, a 1 behind the
                                    last; 0: none */
    nh_time send_at, look_at;
} state;

static nh_time bits(nh_part *p, double count) {
    return (nh_time)(count * 1e12 / nh_param(p, PARAM_BAUD));
}

static void plan(nh_part *p, const state *s) {
    nh_wake_at(p, s->send_at < s->look_at ? s->send_at : s->look_at);
}

static void send(nh_part *p, state *s) {
    if (s->sending <= 1) {
        s->sending = 0;
        s->send_at = NH_NEVER;
        if (!s->count) {
            return;
        }
        s->sending = (uint32_t)s->queue[s->first] << 1 | 0x600;
        s->first = (s->first + 1) % sizeof s->queue;
        s->count--;
    }
    nh_drive(p, PIN_TX, s->sending & 1 ? NH_HIGH : NH_LOW);
    s->sending >>= 1;
    s->send_at = nh_now(p) + bits(p, 1);
}

static void receive(nh_part *p, state *s) {
    s->receiving = s->receiving >> 1 | (uint32_t)nh_level(p, PIN_RX) << 9;
    s->look_at = nh_now(p) + bits(p, 1);
    if (s->receiving & 1) {
        s->look_at = NH_NEVER;
        if (s->receiving >> 9) {
            nh_console(p, (uint8_t)(s->receiving >> 1));
        } else {
            nh_note(p, "no stop bit");
        }
        s->receiving = 0;
    }
}

static void power(nh_part *p, void *memory, bool on) {
    state *s = memory;
    s->send_at = s->look_at = NH_NEVER;
    if (on) {
        nh_drive(p, PIN_TX, NH_HIGH);
        for (int i = 0; i < nh_param(p, PARAM_GREETS); i++) {
            nh_console(p, '!');
        }
    }
}

static void wake(nh_part *p, void *memory) {
    state *s = memory;
    nh_time now = nh_now(p);
    if (s->send_at == now) {
        send(p, s);
    }
    if (s->look_at == now) {
        receive(p, s);
    }
    plan(p, s);
}

static void edge(nh_part *p, void *memory, int pin, bool high) {
    state *s = memory;
    (void)pin;
    if (!high && !s->receiving) {
        s->receiving = 1u << 9;
        s->look_at = nh_now(p) + bits(p, 1.5);
        plan(p, s);
    }
}

static void console(nh_part *p, void *memory, uint8_t byte) {
    state *s = memory;
    if (s->count == sizeof s->queue) {
        nh_fault(p, "typed faster than it can send");
        return;
    }
    s->queue[(s->first + s->count++) % sizeof s->queue] = byte;
    if (!s->sending) {
        s->send_at = nh_now(p);
        plan(p, s);
    }
}

const nh_model terminal = {
    .name = "terminal",
    .state_size = sizeof(state),
    .power = power,
    .wake = wake,
    .edge = edge,
    .console = console,
};
