/* The computer that leads the arm: it asks all servos where they are, and then tells them every 20 ms where
 * to go from there and asks again, in the packets of LeRobot (SYNC WRITE and SYNC READ). Ten times a
 * second it asks the board how it is. It says in words what it sees. */
#include "nh_model.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

/* The USB port is that of world/computer. What it hears goes to the program below and not to the console, and
 * both share the one alarm clock. `h` is the name of the state wherever it does either. */
static void leader_hears(nh_part *p, void *state, uint8_t byte);
static void leader_wakes(nh_part *p, void *state, nh_time at);
#define nh_console(p, byte) leader_hears(p, h, byte)
#define nh_wake_at(p, at) leader_wakes(p, h, at)
#define computer usb_port
#include "world/computer/computer.c"
#undef nh_console
#undef nh_wake_at

/* No constant of an enum: it is more than an int holds, and on Windows an enum is no larger. */
#define CYCLE (20 * NH_MS)
#define SLOW (5 * NH_MS) /* for an answer of the board */

enum {
    SERVOS = 6,
    BOARD = 200, /* guard.h */
    BOARD_STATE = 16,
    BOARD_EVERY = 5, /* cycles */
    ROUND = 100,     /* cycles */
    BEHIND = 114,    /* steps, 10 degrees: a servo that is further away does not follow */
    NOWHERE = -1,
};

/* How far each goes out and back, in steps: up from the pose in which the arm lies folded. 44, 70, -62,
 * -35, 44 and 44 degrees. */
static const int WAY[SERVOS + 1] = {0, 500, 800, -700, -400, 500, 500};

typedef struct {
    host usb;       /* first, so that its address is that of the whole */
    nh_time usb_at; /* when that wants to go on */
    nh_time cycle_at;
    uint32_t cycle;
    uint8_t packet[64];
    int got;
    int start[SERVOS + 1], goal[SERVOS + 1];
    int known; /* servos that have said where they start */
    int worst; /* of this round, in steps */
    bool answered[SERVOS + 1], silent[SERVOS + 1];
    bool going;
    uint32_t round_from;
    int board[3];  /* state, why, servo as last told */
    nh_time asked; /* the board, how it is */
    bool slow;     /* it took longer than SLOW */
} leader;

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
    nh_console(p, '\n');
}

static void leader_wakes(nh_part *p, void *state, nh_time at) {
    leader *l = state;
    l->usb_at = at;
    nh_wake_at(p, at < l->cycle_at ? at : l->cycle_at);
}

static void send(nh_part *p, leader *l, uint8_t id, uint8_t instruction, const uint8_t *data, int n) {
    if (l->usb.phase != READY || nh_stimulus(p, STIM_OPEN) < 0.5)
        return;
    uint8_t sum = (uint8_t)(id + n + 2 + instruction);
    const uint8_t head[] = {0xff, 0xff, id, (uint8_t)(n + 2), instruction};
    for (int i = 0; i < 5; i++)
        usb_port.console(p, &l->usb, head[i]);
    for (int i = 0; i < n; i++) {
        usb_port.console(p, &l->usb, data[i]);
        sum = (uint8_t)(sum + data[i]);
    }
    usb_port.console(p, &l->usb, (uint8_t)~sum);
}

static void clear_board(nh_part *p, leader *l) {
    send(p, l, BOARD, 3, (const uint8_t[]){32, 1}, 2);
}

/* Goals, then the question where they are. */
static void lead(nh_part *p, leader *l) {
    uint8_t data[2 + 3 * SERVOS] = {42, 2};
    double turn = 6.283185307179586 * (l->cycle - l->round_from) / ROUND;
    for (int i = 1; i <= SERVOS; i++) {
        l->goal[i] = l->start[i] + (int)(WAY[i] * (1 - cos(turn)) / 2);
        uint8_t *at = data + 2 + 3 * (i - 1);
        at[0] = (uint8_t)i, at[1] = (uint8_t)l->goal[i], at[2] = (uint8_t)(l->goal[i] >> 8);
    }
    send(p, l, 254, 0x83, data, sizeof data);
    if (nh_stimulus(p, STIM_TELL) >= 0.5) {
        char text[120];
        int n = snprintf(text, sizeof text, "goals %.3f", (double)nh_now(p) * 1e-12);
        for (int i = 1; i <= SERVOS; i++)
            n += snprintf(text + n, sizeof text - (size_t)n, " %d", l->goal[i]);
        say(p, text);
    }
}

static void tell_all(nh_part *p, leader *l, uint8_t address, uint8_t value) {
    uint8_t data[2 + 2 * SERVOS] = {address, 1};
    for (int i = 0; i < SERVOS; i++)
        data[2 + 2 * i] = (uint8_t)(i + 1), data[3 + 2 * i] = value;
    send(p, l, 254, 0x83, data, sizeof data);
}

/* LeRobot does both whenever it connects: answers without a pause, and more than the 50 of the factory, which
 * are too gentle for a leader. */
static void prepare(nh_part *p, leader *l) {
    tell_all(p, l, 7, 0);
    tell_all(p, l, 85, 254);
}

static void ask_where(nh_part *p, leader *l) {
    send(p, l, 254, 0x82, (const uint8_t[]){56, 2, 1, 2, 3, 4, 5, 6}, 8);
}

static void sum_up(nh_part *p, leader *l) {
    char text[80];
    for (int i = 1; i <= SERVOS; i++) {
        if (l->answered[i] == l->silent[i]) {
            l->silent[i] = !l->answered[i];
            snprintf(text, sizeof text, l->silent[i] ? "servo %d is silent" : "servo %d is there", i);
            say(p, text);
        }
        l->answered[i] = false;
    }
}

static void round_over(nh_part *p, leader *l) {
    char text[80];
    snprintf(text, sizeof text, "round %sfollowed, %.1f degrees behind at most", l->worst > BEHIND ? "not " : "",
             l->worst * 360.0 / 4096);
    say(p, text);
    l->worst = 0;
}

static void told_by_board(nh_part *p, leader *l, const uint8_t *data) {
    static const char *const states[] = {"off", "running", "holding", "sinking"};
    static const char *const whys[] = {
        "",
        "emergency stop",
        "supply too low",
        "supply too high",
        "too much current",
        "short circuit",
        "is blocked",
        "is hot",
        "answers no more",
        "garbled answers",
        "reports a fault",
        "computer gone",
        "asked for",
        "no monitor",
        "started anew",
        "the supply broke down",
        "the switch does not open",
        "is made for less volts",
        "supply too weak",
        "too much for one socket",
        "the two ways to stop do not agree",
    };
    if (l->board[0] == data[0] && l->board[1] == data[1] && l->board[2] == data[2])
        return;
    char text[80], servo[16] = "";
    for (int i = 0; i < 3; i++)
        l->board[i] = data[i];
    if (data[2])
        snprintf(servo, sizeof servo, "servo %d ", data[2]);
    snprintf(text, sizeof text, "board %s%s%s%s", data[0] < 4 ? states[data[0]] : "?", data[1] ? ": " : "", servo,
             data[1] < sizeof whys / sizeof *whys ? whys[data[1]] : "?");
    say(p, text);
}

static void answers_after(nh_part *p, leader *l, nh_time took) {
    if ((took > SLOW) == l->slow)
        return;
    char text[80];
    l->slow = !l->slow;
    snprintf(text, sizeof text, "board answers %s, after %.1f ms", l->slow ? "late" : "in time", (double)took / NH_MS);
    say(p, text);
}

static void leader_hears(nh_part *p, void *state, uint8_t byte) {
    leader *l = state;
    if (nh_stimulus(p, STIM_PROGRAM) < 0.5) {
        nh_console(p, byte);
        return;
    }
    if (l->got < 2 && byte != 0xff) {
        l->got = 0;
        return;
    }
    if (l->got == 2 && byte == 0xff)
        return;
    l->packet[l->got++] = byte;
    if (l->got == sizeof l->packet || (l->got > 3 && l->packet[3] < 2)) {
        l->got = 0;
        return;
    }
    if (l->got < 4 || l->got < l->packet[3] + 4)
        return;
    uint8_t sum = 0;
    for (int i = 2; i < l->got; i++)
        sum = (uint8_t)(sum + l->packet[i]);
    l->got = 0;
    if (sum != 0xff)
        return;
    uint8_t id = l->packet[2], n = (uint8_t)(l->packet[3] - 2);
    const uint8_t *data = l->packet + 5;
    if (id == BOARD && n == 3) {
        answers_after(p, l, nh_now(p) - l->asked);
        told_by_board(p, l, data);
    } else if (id >= 1 && id <= SERVOS && n == 2) {
        int at = data[0] | data[1] << 8, off = abs(at - l->goal[id]);
        l->answered[id] = true;
        if (l->known < SERVOS) {
            l->known += l->start[id] == NOWHERE;
            l->start[id] = l->goal[id] = at;
            return;
        }
        l->worst = off > l->worst ? off : l->worst;
    }
}

static void cycle(nh_part *p, leader *l) {
    /* The rest of an answer that is not there by the next question does not come any more: a servo that loses its
     * supply in the middle of it would swallow up to 254 bytes of what others say. */
    l->got = 0;
    bool go = nh_stimulus(p, STIM_GO) >= 0.5;
    if (l->going && l->cycle > l->round_from) {
        sum_up(p, l);
        if ((l->cycle - l->round_from) % ROUND == 0)
            round_over(p, l);
    }
    if (go && !l->going) {
        l->known = 0;
        for (int i = 1; i <= SERVOS; i++)
            l->start[i] = NOWHERE;
    }
    if (go && l->known < SERVOS) {
        l->round_from = l->cycle;
        l->worst = 0;
        prepare(p, l);
    }
    l->going = go;
    if (go && l->known == SERVOS)
        lead(p, l);
    if (go)
        ask_where(p, l);
    if (l->cycle % BOARD_EVERY == 0) {
        l->asked = nh_now(p);
        send(p, l, BOARD, 2, (const uint8_t[]){BOARD_STATE, 3}, 2);
    }
    l->cycle++;
}

static void leader_power(nh_part *p, void *state, bool on) {
    leader *l = state;
    if (on) {
        l->cycle_at = nh_now(p) + CYCLE;
        l->board[0] = -1;
    }
    usb_port.power(p, &l->usb, on);
}

static void leader_wake(nh_part *p, void *state) {
    leader *l = state;
    nh_time now = nh_now(p);
    if (l->cycle_at <= now) {
        l->cycle_at += CYCLE;
        if (nh_stimulus(p, STIM_PROGRAM) >= 0.5)
            cycle(p, l);
    }
    if (l->usb_at <= now)
        usb_port.wake(p, &l->usb);
    else
        leader_wakes(p, l, l->usb_at);
}

static void leader_edge(nh_part *p, void *state, int pin, bool high) {
    leader *l = state;
    usb_port.edge(p, &l->usb, pin, high);
}

static void leader_heard(nh_part *p, void *state, int port, const nh_msg *m) {
    leader *l = state;
    usb_port.heard(p, &l->usb, port, m);
}

static void leader_stimulus(nh_part *p, void *state, int index, double value) {
    leader *l = state;
    if (index == STIM_CLEAR && value >= 0.5)
        clear_board(p, l);
    if (index == STIM_SOCKETS)
        send(p, l, BOARD, 3, (const uint8_t[]){33, (uint8_t)value}, 2);
    if (index == STIM_CONNECTED && value < 0.5)
        l->board[0] = -1; /* asked once more afterwards */
    usb_port.stimulus(p, &l->usb, index, value);
}

/* Somebody at the terminal takes the place of the program. */
static void leader_console(nh_part *p, void *state, uint8_t byte) {
    leader *l = state;
    if (nh_stimulus(p, STIM_PROGRAM) < 0.5)
        usb_port.console(p, &l->usb, byte);
}

const nh_model leader_model = {
    .name = "leader",
    .state_size = sizeof(leader),
    .power = leader_power,
    .wake = leader_wake,
    .edge = leader_edge,
    .heard = leader_heard,
    .stimulus = leader_stimulus,
    .console = leader_console,
};
