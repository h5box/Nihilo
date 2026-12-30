/* A hub with one joint on each of its two buses. Lines from the computer:
 *
 *     here         the joints get the calibration that a jig has found, and are at 0
 *     start        those that answer are held where they are
 *     go 23        both set out with the same beat, for 23 degrees, and arrive together
 */
#include "board.h"
#include "hal.h"
#include "hal_can.h"
#include "joint_beat.h"
#include "joint_buses.h"

enum { BUSES = 2, NODE = 1, HERTZ = 500, PERIOD_US = 1000000 / HERTZ, BAUD = 921600, CHARACTER_US = 12 };

static joint_buses all;
static joint_beat beat;
static bool dead[BUSES], open[BUSES], arrived;

/* ---------------------------------------------------------------- text, one character at a time: a beat waits for none
 */

static char text[256];
static uint32_t written, gone, said_at;

static void say(const char *s) {
    while (*s && written - gone < sizeof text)
        text[written++ % sizeof text] = *s++;
}

static void say_bus(int bus, const char *what) {
    say(bus ? "bus 2" : "bus 1");
    say(what);
}

static void talk(uint32_t now) {
    if (written != gone && now - said_at >= CHARACTER_US) {
        hal_uart_write(BOARD_COMPUTER, &text[gone++ % sizeof text], 1);
        said_at = now;
    }
}

/* ------------------------------------------------------------------------------------------------------------ buses */

static hal_can wire(int bus) {
    return bus ? BOARD_SECOND : BOARD_FIRST;
}

static bool join(int bus) {
    return !hal_can_init(wire(bus), 1000000, 5000000) && !hal_can_accept(wire(bus), 0, 0, false);
}

static bool put(int bus, const joint_can_frame *f) {
    hal_can_frame out = {.id = f->id, .fd = true, .fast = true, .length = f->length};
    for (int i = 0; i < f->length; i++)
        out.data[i] = f->data[i];
    return !hal_can_send(wire(bus), &out);
}

static void send(int bus) {
    const joint_can_frame *f;
    while (open[bus] && (f = joint_buses_next(&all, bus)) && put(bus, f))
        joint_buses_sent(&all, bus);
}

static void listen(int bus) {
    hal_can_frame f;
    while (hal_can_get(wire(bus), &f)) {
        if (f.extended || f.remote)
            continue;
        joint_can_frame in = {.id = (uint16_t)f.id, .length = f.length};
        for (int i = 0; i < f.length; i++)
            in.data[i] = f.data[i];
        joint_buses_hear(&all, bus, &in);
    }
}

/* What the jig wrote down of the two joints of this bench, one request in each beat: examples/joint24/alone has them
 * too. */
static const struct {
    uint8_t operation;
    uint16_t index;
    uint32_t value;
} JIG[] = {
    {JOINT_CAN_WRITE, 64, 0x3e03126f},
    {JOINT_CAN_WRITE, 65, 0x37efea08},
    {JOINT_CAN_WRITE, 66, 7},
    {JOINT_CAN_WRITE, 67, 0xbf800000},
    {JOINT_CAN_WRITE, 68, 0},
    {JOINT_CAN_WRITE, 69, 0x34d9f837},
    {JOINT_CAN_DO, JOINT_CAN_RESTORE, 0},
    {JOINT_CAN_DO, JOINT_CAN_REFERENCE, 0},
};
enum { REQUESTS = sizeof JIG / sizeof *JIG };
static int asked = REQUESTS;

static void ask(void) {
    if (asked == REQUESTS)
        return;
    joint_can_frame f;
    joint_can_put_request(&f, NODE, JIG[asked].operation, (uint8_t)asked, JIG[asked].index, JIG[asked].value);
    for (int bus = 0; bus < BUSES; bus++)
        if (open[bus] && !put(bus, &f))
            say_bus(bus, " takes no request\n");
    asked++;
}

/* --------------------------------------------------------------------------------------------------------- computer */

static bool is(const char *line, const char *word) {
    while (*word)
        if (*line++ != *word++)
            return false;
    return true;
}

static float whole(const char *c) {
    const bool below_0 = *c == '-';
    float x = 0;
    for (c += below_0; *c >= '0' && *c <= '9'; c++)
        x = x * 10 + (float)(*c - '0');
    return below_0 ? -x : x;
}

static void say_which(const char *what, uint32_t which) {
    say(what);
    say(which == 3 ? " both\n" : which == 2 ? " bus 2\n" : which == 1 ? " bus 1\n" : " none\n");
}

static void obey(const char *line) {
    if (is(line, "here")) {
        asked = 0;
    } else if (is(line, "start")) {
        uint32_t which = 0;
        for (int bus = 0; bus < BUSES; bus++)
            if (joint_group_start(&all.bus[bus].group))
                which |= 1u << bus;
        say_which("started", which);
    } else if (is(line, "go ")) {
        const float degrees = whole(line + 3);
        float to[BUSES][JOINT_GROUP_MOST] = {{0}};
        to[0][0] = to[1][0] = degrees * 0.017453293f;
        say_which("go", joint_buses_go(&all, (const float(*)[JOINT_GROUP_MOST])to, 0, (uint8_t)(beat.number + 8)));
        arrived = false;
    } else if (is(line, "bear ")) {
        /* Nm that the right joint has to give for what it carries. A real machine knows it from masses and angles,
         * firmware/arm-weight. */
        all.bus[1].group.feed[0] = whole(line + 5);
        say("bears it\n");
    } else {
        say("what?\n");
    }
}

static void hear_computer(void) {
    static char line[16];
    static uint8_t n;
    const int c = hal_uart_get(BOARD_COMPUTER);
    if (c < 0)
        return;
    if (c != '\n') {
        if (n < sizeof line - 1)
            line[n++] = (char)c;
        return;
    }
    line[n] = 0;
    n = 0;
    obey(line);
}

/* What has changed, once. */
static void tell(uint32_t stop) {
    bool there = true;
    for (int bus = 0; bus < BUSES; bus++) {
        const joint_group *g = &all.bus[bus].group;
        const bool is_dead = joint_buses_dead(&all, bus);
        if (is_dead != dead[bus])
            say_bus(bus, is_dead ? " is dead\n" : " answers\n");
        if (stop >> bus & 1)
            say_bus(bus, g->reason == JOINT_GROUP_LOST     ? " stopped: lost\n"
                         : g->reason == JOINT_GROUP_ASTRAY ? " stopped: held by something\n"
                                                           : " stopped: a fault\n");
        dead[bus] = is_dead;
        there &= g->state == JOINT_GROUP_STOPPED || joint_group_arrived(g);
    }
    if (there && !arrived)
        say("arrived\n");
    arrived = there;
}

int main(void) {
    /* A disc of 0.05 kg m2 and what the rotor adds behind its gear. */
    static const joint_group_config ONE = {
        .period_s = 1.0f / HERTZ,
        .missing = 5,
        .patience_s = 1e6f,
        .joints = 1,
        .member = {{.node = NODE,
                    .low = -2,
                    .high = 2,
                    .limits = {2, 8, 100},
                    .kp = 120,
                    .kd = 3,
                    .torque = 8,
                    .astray = 0.12f}},
    };
    hal_init();
    hal_uart_init(BOARD_COMPUTER, BAUD);
    if (!joint_buses_init(&all, (const joint_group_config[BUSES]){ONE, ONE}, BUSES))
        say("wrong plan\n");
    for (int bus = 0; bus < BUSES; bus++) {
        open[bus] = join(bus);
        dead[bus] = true;
    }
    joint_beat_init(&beat, PERIOD_US, true);
    arrived = true;
    for (;;) {
        const uint32_t now = hal_micros();
        if (joint_beat_due(&beat, now, false)) {
            joint_buses_beat(&all);
            for (int bus = 0; bus < BUSES; bus++) {
                if (joint_buses_stuck(&all, bus))
                    open[bus] = join(bus);
                send(bus);
            }
            tell(joint_buses_tick(&all, beat.number));
            ask();
        }
        for (int bus = 0; bus < BUSES; bus++) {
            send(bus);
            listen(bus);
        }
        if (joint_beat_left(&beat, now) > 100)
            (void)joint_buses_think(&all);
        hear_computer();
        talk(now);
    }
}
