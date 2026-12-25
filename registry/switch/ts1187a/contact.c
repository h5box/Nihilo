/* A push button whose contact bounces, `button` with one that closes and `opener` with one that opens. How long is not
 * specified by XKB; the package has the limit of a comparable switch, the same for pressing and releasing. */
#include "nh_model.h"

typedef struct contact {
    bool opens;   /* when it is pressed */
    bool pressed; /* by the finger */
    bool moved;   /* the contact, away from where it rests */
    uint8_t bounces;
    uint32_t noise;
    nh_time rest; /* when the last bounce is over */
} contact;

/* 32 bits that look random (xorshift). */
static uint32_t noise(contact *c) {
    c->noise ^= c->noise << 13;
    c->noise ^= c->noise >> 17;
    c->noise ^= c->noise << 5;
    return c->noise;
}

static void set_contact(nh_part *p, contact *c, bool moved) {
    c->moved = moved;
    nh_tune(p, ELEM_CONTACT_CLOSED, moved != c->opens);
}

/* Up to the limit, and at least a quarter of it. */
static nh_time bouncing_time(nh_part *p, contact *c) {
    double seconds = nh_stimulus(p, STIM_BOUNCE);
    if (!(seconds > 0))
        return 0;
    nh_time limit = seconds < 1 ? (nh_time)(seconds * (double)NH_S) : NH_S;
    return limit / 4 + limit * 3 / 4 / 1024 * (noise(c) % 1025);
}

/* The changes to come lie at random distances, the last one at the end. */
static void plan(nh_part *p, contact *c) {
    nh_time left = c->rest - nh_now(p);
    if (c->bounces > 1)
        left = left / c->bounces * (1 + noise(c) % 15) / 8;
    nh_wake_at(p, c->bounces ? nh_now(p) + left : NH_NEVER);
}

/* The contact follows the finger at once, and then lets go and comes back a few
 * times. */
static void move(nh_part *p, contact *c, bool pressed) {
    c->pressed = pressed;
    if (c->moved != pressed)
        set_contact(p, c, pressed);
    nh_time time = bouncing_time(p, c);
    c->bounces = time ? (uint8_t)(2 + 2 * (noise(c) % 4)) : 0;
    c->rest = nh_now(p) + time;
    plan(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    contact *c = state;
    if (!on)
        return;
    c->noise = 0x9e3779b9;
    c->pressed = nh_stimulus(p, STIM_PRESSED) >= 0.5;
    set_contact(p, c, c->pressed);
}

static void power_opener(nh_part *p, void *state, bool on) {
    ((contact *)state)->opens = true;
    power(p, state, on);
}

static void wake(nh_part *p, void *state) {
    contact *c = state;
    set_contact(p, c, !c->moved);
    c->bounces--;
    plan(p, c);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    contact *c = state;
    bool pressed = value >= 0.5;
    if (index == STIM_PRESSED && pressed != c->pressed)
        move(p, c, pressed);
}

const nh_model button = {
    .name = "button",
    .state_size = sizeof(contact),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};

const nh_model opener = {
    .name = "opener",
    .state_size = sizeof(contact),
    .power = power_opener,
    .wake = wake,
    .stimulus = stimulus,
};
