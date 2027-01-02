/* The motor board as the grip sees it: takes `v rpm`, says `s rpm a amps v volts t celsius e error` every 50 ms, and
 * draws what the fan at this speed needs. What it hears and does goes to the console, a line each, so that scenarios
 * can wait for it. What somebody types into that console goes down TELL as it is: a board whose program has gone wrong
 * says anything. */
#include "nh_model.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define TICK NH_MS
#define BIT_PS 8680556u /* 115200 baud */
#define BOOT_MS 20      /* from 3.3 V to the first line */
#define SAY_MS 50
#define SILENCE_MS 300  /* without an order for so long it stops */
#define LATE_MS 105     /* the grip has promised 100 ms */
#define RPM_PER_MS 40.0 /* from 0 to 20000 rpm within half a second: an estimate */
#define RPM_PER_VOLT 2200.0
#define EFFICIENCY 0.75
#define UP_VOLTS 3.0
#define DOWN_VOLTS 2.7
#define ENABLE_OHMS 100e3 /* of the resistor in the package that shows the level */
#define ENABLE_HIGH 1.5
#define ENABLE_LOW 0.8
#define LOST_ROTOR 5
#define TYPED_ROOM 4096

enum { CUT_GND = 1, CUT_CMD, CUT_TELL, CUT_HOLD };

typedef struct board {
    bool awake, heard_any, enabled;
    uint32_t ms, heard_at; /* since it woke up */
    double rpm, wanted, drawn;
    uint8_t error;
    int said; /* the last target that it has told as reached */
    char in[24], out[64];
    uint8_t in_length, out_at, out_length;
    uint8_t typed[TYPED_ROOM];
    uint16_t typed_first, typed_waiting;
    bool typing; /* the character on its way is one of these */
} board;

static void tell(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
    nh_console(p, '\n');
}

static int cut(nh_part *p) {
    return (int)(nh_stimulus(p, STIM_CUT) + 0.5);
}

/* A line that has begun goes to its end first. */
static void send_next(nh_part *p, board *b) {
    b->typing = false;
    bool line = b->out_at < b->out_length;
    if ((!line && !b->typed_waiting) || cut(p) == CUT_TELL || !nh_can_send(p, PORT_UART))
        return;
    b->typing = !line;
    nh_msg m = nh_character(line ? (uint8_t)b->out[b->out_at] : b->typed[b->typed_first], BIT_PS);
    nh_send(p, PORT_UART, &m);
}

static void draw(nh_part *p, board *b, double amps) {
    if (amps == b->drawn)
        return;
    b->drawn = amps;
    nh_tune(p, ELEM_BRIDGE_AMPS, amps);
}

static void sleep(nh_part *p, board *b) {
    if (b->awake)
        tell(p, "dark");
    *b = (board){0};
    nh_tune(p, ELEM_BRIDGE_AMPS, 0);
    nh_drive(p, PIN_TELL, NH_Z);
    nh_listen(p, PORT_UART, NULL);
}

static void wake_up(nh_part *p, board *b) {
    *b = (board){.awake = true, .said = -1};
    nh_drive(p, PIN_TELL, NH_HIGH);
    nh_msg as = nh_character(0, BIT_PS);
    nh_listen(p, PORT_UART, &as);
    tell(p, "awake");
}

static void order(nh_part *p, board *b) {
    char *end;
    if (b->in[0] != 'v' || b->in[1] != ' ') {
        tell(p, "garbage");
        return;
    }
    long rpm = strtol(b->in + 2, &end, 10);
    if (*end || rpm < 0 || rpm > 60000) {
        tell(p, "garbage");
        return;
    }
    if (b->heard_any && b->ms - b->heard_at > LATE_MS)
        tell(p, "late");
    b->heard_any = true;
    b->heard_at = b->ms;
    if (rpm == 0 && nh_stimulus(p, STIM_ERROR) < 0.5)
        b->error = 0;
    if ((double)rpm != b->wanted) {
        char line[24];
        snprintf(line, sizeof line, "told %ld", rpm);
        tell(p, line);
    }
    b->wanted = (double)rpm;
}

static void run(nh_part *p, board *b) {
    double volts = nh_volts(p, PIN_BAT) - nh_volts(p, PIN_GND);
    if (b->heard_any && b->wanted > 0 && b->ms - b->heard_at > SILENCE_MS) {
        tell(p, "nobody talks");
        b->wanted = 0;
        b->heard_any = false;
    }
    double enable = nh_amps(p, ELEMENT_ENABLE) * ENABLE_OHMS;
    if (b->enabled ? enable < ENABLE_LOW : enable > ENABLE_HIGH) {
        b->enabled = !b->enabled;
        if (!b->enabled)
            tell(p, "lets go");
    }
    int now = (int)(nh_stimulus(p, STIM_ERROR) + 0.5);
    if (!b->enabled && b->wanted > 0 && b->ms > BOOT_MS)
        now = LOST_ROTOR;
    if (now && now != b->error) {
        b->error = (uint8_t)now;
        tell(p, "error");
    }
    double most = volts * RPM_PER_VOLT, goal = b->error ? 0 : b->wanted < most ? b->wanted : most;
    if (b->rpm < goal)
        b->rpm = b->rpm + RPM_PER_MS < goal ? b->rpm + RPM_PER_MS : goal;
    else
        b->rpm = b->rpm - RPM_PER_MS > goal ? b->rpm - RPM_PER_MS : goal;
    double w = b->rpm * (2 * 3.14159265358979 / 60);
    double watts = b->enabled ? nh_param(p, PARAM_K) * w * w * w / EFFICIENCY * nh_stimulus(p, STIM_AIR) : 0;
    /* In steps of 20 mA, so that not every millisecond is a new circuit. */
    double amps = volts > 4 ? (int)(watts / volts / 0.02 + 0.5) * 0.02 + nh_stimulus(p, STIM_EXTRA) : 0;
    draw(p, b, amps);
    if (b->rpm == goal && b->said != (int)b->wanted) {
        char line[24];
        b->said = (int)b->wanted;
        snprintf(line, sizeof line, b->said ? "runs %d" : "stands", b->said);
        tell(p, line);
    }
}

static void say(nh_part *p, board *b) {
    double volts = nh_volts(p, PIN_BAT) - nh_volts(p, PIN_GND);
    if (b->out_at < b->out_length || b->typed_waiting || nh_stimulus(p, STIM_MUTE) >= 0.5 || cut(p) == CUT_TELL)
        return;
    int n = snprintf(b->out, sizeof b->out, "s %d a %.2f v %.2f t %d e %d\n", (int)(b->rpm + 0.5),
                     b->drawn * nh_stimulus(p, STIM_RECKONS) + 0.02, volts, (int)(nh_ambient(p) + 15), b->error);
    b->out_length = (uint8_t)n;
    b->out_at = 0;
    send_next(p, b);
}

static void wake(nh_part *p, void *state) {
    board *b = state;
    double own = nh_volts(p, PIN_V3V3) - nh_volts(p, PIN_GND);
    if (!b->awake && own > UP_VOLTS)
        wake_up(p, b);
    else if (b->awake && own < DOWN_VOLTS)
        sleep(p, b);
    if (b->awake) {
        b->ms++;
        run(p, b);
        if (b->ms >= BOOT_MS && b->ms % SAY_MS == 0)
            say(p, b);
    }
    nh_wake_at(p, nh_now(p) + TICK);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)port;
    board *b = state;
    if (!b->awake || cut(p) == CUT_CMD)
        return;
    if (m->flags & NH_BAD) {
        tell(p, "noise");
        b->in_length = 0;
        return;
    }
    char c = (char)m->data[0];
    if (c == '\r')
        return;
    if (c == '\n') {
        b->in[b->in_length] = 0;
        if (b->in_length)
            order(p, b);
        b->in_length = 0;
    } else if (b->in_length < sizeof b->in - 1) {
        b->in[b->in_length++] = c;
    }
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)port, (void)m, (void)good;
    board *b = state;
    if (b->typing) {
        b->typed_first = (uint16_t)((b->typed_first + 1) % TYPED_ROOM);
        b->typed_waiting--;
    } else if (b->out_at < b->out_length) {
        b->out_at++;
    }
    send_next(p, b);
}

static void console(nh_part *p, void *state, uint8_t byte) {
    board *b = state;
    if (!b->awake)
        return;
    if (b->typed_waiting == TYPED_ROOM) {
        nh_fault(p, "more than %d bytes typed ahead: 0x%02x is lost", TYPED_ROOM, byte);
        return;
    }
    b->typed[(b->typed_first + b->typed_waiting++) % TYPED_ROOM] = byte;
    if (!b->typing && b->out_at == b->out_length)
        send_next(p, b);
}

static void wires(nh_part *p) {
    nh_tune(p, ELEM_THIN_CLOSED, cut(p) != CUT_GND);
    nh_tune(p, ELEM_HOLD_CLOSED, cut(p) != CUT_HOLD);
    /* A broken TELL hangs on the pull-down of the grip. */
    if (cut(p) == CUT_TELL)
        nh_drive(p, PIN_TELL, NH_Z);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    wires(p);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    wires(p);
    sleep(p, state);
    nh_wake_at(p, nh_now(p) + TICK);
}

const nh_model drive = {
    .name = "drive",
    .state_size = sizeof(board),
    .power = power,
    .wake = wake,
    .heard = heard,
    .sent = sent,
    .stimulus = stimulus,
    .console = console,
};
