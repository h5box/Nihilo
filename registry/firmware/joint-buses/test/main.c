/* One of two chips with 16 joints on two buses. Lines from the computer, which both chips hear at once:
 *
 *     start        all joints that answer are held where they are
 *     go 1         to the first of the places below; 0: home. All 32 begin with the same beat
 *     clear        what stopped a bus is forgotten
 *     time         the longest that a beat took, in us: until the commands stand, and until the last answer is there
 */
#include "board.h"
#include "hal.h"
#include "hal_can.h"
#include "joint_beat.h"
#include "joint_buses.h"

#ifndef HERTZ
#define HERTZ 500
#endif

enum { BUSES = 2, JOINTS = 8, PERIOD_US = 1000000 / HERTZ, BAUD = 921600, CHARACTER_US = 12 };
enum { PLACES = 3 };

static const float PLACE[PLACES][JOINTS] = {
    {0},
    {0.5f, -0.4f, 0.1f, 0.3f, -0.2f, 0.45f, 0.05f, -0.5f},
    {-0.3f, 0.2f, 0.4f, -0.1f, 0.25f, -0.45f, 0.15f, 0.35f},
};

static joint_buses all;
static joint_beat beat;
static bool dead[BUSES], arrived, alone;
static uint32_t computes, answers; /* us, the longest */
static bool open[BUSES];

/* ---------------------------------------------------------------- text, one character at a time: a beat waits for none
 */

static char text[512];
static uint32_t written, gone, said_at;

static void say(const char *s) {
    while (*s && written - gone < sizeof text)
        text[written++ % sizeof text] = *s++;
}

static void say_number(uint32_t x) {
    char digits[11];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do
        digits[--at] = (char)('0' + x % 10);
    while (x /= 10);
    say(digits + at);
}

static void say_bus(int bus, const char *what) {
    say("bus ");
    say_number((uint32_t)bus + 1);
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

static void send(int bus) {
    const joint_can_frame *f;
    while (open[bus] && (f = joint_buses_next(&all, bus))) {
        hal_can_frame out = {.id = f->id, .fd = true, .fast = true, .length = f->length};
        for (int i = 0; i < f->length; i++)
            out.data[i] = f->data[i];
        if (hal_can_send(wire(bus), &out))
            return;
        joint_buses_sent(&all, bus);
    }
}

static void listen(int bus, uint32_t now) {
    hal_can_frame f;
    while (hal_can_get(wire(bus), &f)) {
        if (f.extended || f.remote)
            continue;
        joint_can_frame in = {.id = (uint16_t)f.id, .length = f.length};
        for (int i = 0; i < f.length; i++)
            in.data[i] = f.data[i];
        joint_buses_hear(&all, bus, &in);
        if (now - beat.last > answers)
            answers = now - beat.last;
    }
}

/* --------------------------------------------------------------------------------------------------------- computer */

static bool is(const char *line, const char *word) {
    while (*word)
        if (*line++ != *word++)
            return false;
    return true;
}

static void obey(const char *line) {
    if (is(line, "start")) {
        uint32_t which = 0;
        for (int bus = 0; bus < BUSES; bus++)
            if (joint_group_start(&all.bus[bus].group))
                which |= 1u << bus;
        say("started ");
        say_number(which);
        say("\n");
    } else if (is(line, "go ") && line[3] >= '0' && line[3] < '0' + PLACES) {
        float to[BUSES][JOINT_GROUP_MOST];
        for (int bus = 0; bus < BUSES; bus++)
            for (int i = 0; i < JOINTS; i++)
                to[bus][i] = PLACE[line[3] - '0'][i];
        /* Both chips hear the line at once, and one of them may have beaten once more: the next multiple of 32 but one
         * is the same for both unless the line comes just there. A real computer asks for the number and names one. */
        const uint8_t when = (uint8_t)((beat.number + 48) & ~31);
        say("go ");
        say_number(joint_buses_go(&all, (const float(*)[JOINT_GROUP_MOST])to, 0.6f, when));
        say("\n");
        arrived = false;
    } else if (is(line, "clear")) {
        for (int bus = 0; bus < BUSES; bus++)
            if (all.bus[bus].group.state == JOINT_GROUP_STOPPED)
                joint_group_clear(&all.bus[bus].group);
    } else if (is(line, "time")) {
        say("commands ");
        say_number(computes);
        say(" us, answers ");
        say_number(answers);
        say(" us\n");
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
        if (stop >> bus & 1) {
            say_bus(bus, " stopped, joint ");
            say_number((uint32_t)g->who + 1);
            say(g->reason == JOINT_GROUP_LOST ? " is lost" : " is in trouble");
            say(", all was well ");
            say_number(all.beats - all.bus[bus].good);
            say(" beats ago\n");
        }
        dead[bus] = is_dead;
        there &= g->state == JOINT_GROUP_STOPPED || joint_group_arrived(g);
    }
    if (there && !arrived)
        say("arrived\n");
    arrived = there;
    if (beat.alone != alone)
        say(beat.alone ? "alone\n" : "in step\n");
    alone = beat.alone;
}

int main(void) {
    static joint_group_config plan = {.period_s = 1.0f / HERTZ, .missing = 5, .patience_s = 1e6f, .joints = JOINTS};
    for (int i = 0; i < JOINTS; i++)
        plan.member[i] = (joint_group_member){.node = (uint8_t)(i + 1),
                                              .low = -2,
                                              .high = 2,
                                              .limits = {3, 20, 400},
                                              .kp = 60,
                                              .kd = 1.5f,
                                              .torque = 6,
                                              .inertia = 0.03f,
                                              .astray = 0.12f};
    hal_init();
    hal_pin_mode(BOARD_MINE, HAL_OUT);
    hal_pin_mode(BOARD_THEIRS, HAL_IN);
    hal_uart_init(BOARD_COMPUTER, BAUD);
    if (!joint_buses_init(&all, (const joint_group_config[BUSES]){plan, plan}, BUSES))
        say("wrong plan\n");
    for (int bus = 0; bus < BUSES; bus++) {
        open[bus] = join(bus);
        dead[bus] = true;
    }
    joint_beat_init(&beat, PERIOD_US, LEADS);
    alone = beat.alone;
    arrived = true;
    for (;;) {
        const uint32_t now = hal_micros();
        const bool due = joint_beat_due(&beat, now, hal_pin_read(BOARD_THEIRS));
        hal_pin_write(BOARD_MINE, joint_beat_line(&beat, now));
        if (due) {
            joint_buses_beat(&all);
            for (int bus = 0; bus < BUSES; bus++) {
                if (joint_buses_stuck(&all, bus))
                    open[bus] = join(bus);
                send(bus);
            }
            tell(joint_buses_tick(&all, beat.number));
            if (hal_micros() - now > computes)
                computes = hal_micros() - now;
        }
        for (int bus = 0; bus < BUSES; bus++) {
            send(bus);
            listen(bus, now);
        }
        /* Whoever computes sees the wire late. */
        if (joint_beat_left(&beat, now) > 100)
            (void)joint_buses_think(&all);
        hear_computer();
        talk(now);
    }
}
