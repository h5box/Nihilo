/* The walker: four servos on one wire, led by the words of a computer.
 *
 *     walk 6         six steps ahead; walk -6 goes back
 *     stop           ends with the step that is under way, both feet beside each other
 *     go 10 5 10 5   left hip, left ankle, right hip, right ankle in degrees; all arrive together
 *     where          where they stand
 *     free           no torque, so that a hand can move them; the button does the same
 *
 * After power on nothing moves until somebody asks for it. */
#include "board.h"
#include "button.h"
#include "hal.h"
#include "hal_half.h"
#include "sts_servo.h"

#define STEPS(degrees) ((degrees) * 4096 / 360)

enum { LEFT_HIP, LEFT_ANKLE, RIGHT_HIP, RIGHT_ANKLE, JOINTS };

/* Number on the bus, which way its shaft turns when the joint goes up, and how far the joint may go, degrees. */
static const struct {
    uint8_t id;
    int8_t way;
    int16_t low, high;
} joints[JOINTS] = {{1, -1, -20, 20}, {2, 1, -35, 35}, {3, -1, -20, 20}, {4, 1, -35, 35}};

enum {
    LIMIT = 330,       /* how hard each may push, in 0.1 % of the 2.94 Nm that the servo gives at most */
    SPEED = STEPS(60), /* a second, of the one that has the longest way */
    ACCELERATION = 10, /* 100 steps/s2 each */
    MIDDLE = 2048,     /* what its encoder says when a joint is at 0 */
    NEAR = STEPS(2),   /* as good as there */
    STILL_MS = 100,    /* what has not moved for so long stands */
    LATE_MS = 1500,    /* after so long beyond its time something is in the way */
    ANSWER_US = 3000,  /* a servo answers within 1 ms */
    ROUND_MS = 20,
};

/* A step, degrees: how far the foot that stands leans the trunk over itself, how far the other one is turned, and
 * whether the hips are where this step brings them. First the outer edge of the other foot pushes the trunk over, then
 * that foot hangs level and goes ahead, then it lands on its edge. */
static const struct {
    int16_t stands, hangs;
    bool ahead;
    uint16_t ms;
} step[] = {{12, 33, false, 400}, {17, 17, false, 250}, {17, 17, true, 400}, {12, 33, true, 250}, {0, 0, true, 400}};

enum {
    KEYS = sizeof step / sizeof *step,
    TURN = 20, /* of the hips, degrees to either side: a step is 44 mm x sin 20 = 15 mm */
    MOST_STEPS = 200,
};

static servo_reader reader;

static bool ask(uint8_t id, const uint8_t *packet, size_t n) {
    while (hal_half_get(BOARD_SERVO) >= 0) {
    }
    reader.got = 0;
    hal_half_write(BOARD_SERVO, packet, n);
    for (uint32_t since = hal_micros(); hal_micros() - since < ANSWER_US;) {
        int byte = hal_half_get(BOARD_SERVO);
        if (byte >= 0 && servo_feed(&reader, (uint8_t)byte) && servo_id(reader.bytes) == id)
            return true;
    }
    return false;
}

static void write_number(int32_t number) {
    char text[12];
    int at = sizeof text;
    uint32_t left = (uint32_t)(number < 0 ? -number : number);
    text[--at] = 0;
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (number < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_PC, " ");
    hal_uart_puts(BOARD_PC, text + at);
}

/* Where the joints stand and where they are to go, steps. */
static int32_t at[JOINTS], goal[JOINTS];
static bool moving;
static uint32_t due, still_since;

static void tell(const char *before) {
    hal_uart_puts(BOARD_PC, before);
    for (int i = 0; i < JOINTS; i++)
        write_number((at[i] * 360 + (at[i] < 0 ? -2048 : 2048)) / 4096);
    hal_uart_puts(BOARD_PC, "\n");
}

/* The number of a joint that does not answer, or 0. */
static int look(void) {
    for (int i = 0; i < JOINTS; i++) {
        uint8_t out[8];
        if (!ask(joints[i].id, out, servo_read(out, joints[i].id, SERVO_REG_POSITION, 2)))
            return i + 1;
        int32_t now = joints[i].way * (servo_signed(servo_word(servo_data(reader.bytes))) - MIDDLE);
        if (now - at[i] > 2 || at[i] - now > 2)
            still_since = hal_millis();
        at[i] = now;
    }
    return 0;
}

static int32_t far(int i) {
    return goal[i] < at[i] ? at[i] - goal[i] : goal[i] - at[i];
}

/* One packet for all: they start together. Goal, speed and limit go with each other, so none moves with an old limit.
 * `longest` is the longest way of one, by which each gets a speed of its own, or 0: as fast as they can. */
static void send_goals(int32_t longest) {
    enum { EACH = 9 };
    uint8_t data[JOINTS * EACH], ids[JOINTS], out[SERVO_PACKET];
    for (int i = 0; i < JOINTS; i++) {
        uint16_t to = (uint16_t)(MIDDLE + joints[i].way * goal[i]);
        /* Speed 0 would be as fast as it can. */
        uint16_t speed = longest ? (uint16_t)(1 + SPEED * far(i) / longest) : 0;
        uint8_t faster = longest ? (uint8_t)(1 + ACCELERATION * far(i) / longest) : 0;
        const uint8_t one[EACH] = {
            faster,         (uint8_t)to,           (uint8_t)(to >> 8), 0,          0,
            (uint8_t)speed, (uint8_t)(speed >> 8), LIMIT & 255,        LIMIT >> 8,
        };
        for (int k = 0; k < EACH; k++)
            data[i * EACH + k] = one[k];
        ids[i] = joints[i].id;
    }
    hal_half_write(BOARD_SERVO, out, servo_sync_write(out, ids, JOINTS, SERVO_REG_ACCELERATION, data, EACH));
}

static void go(void) {
    int32_t longest = 1;
    for (int i = 0; i < JOINTS; i++)
        if (far(i) > longest)
            longest = far(i);
    send_goals(longest);
    moving = true;
    due = hal_millis() + (uint32_t)(longest * 1000 / SPEED) + LATE_MS;
    hal_pin_write(BOARD_LAMP, true);
}

/* ---------------------------------------------------------------- walking */

static struct {
    int32_t left; /* steps, the one under way included */
    int8_t way;   /* 1 ahead, -1 back */
    int8_t side;  /* 1: the left foot stands */
    bool ends;    /* with this step the feet come to stand beside each other */
    uint8_t key;
    int32_t hips; /* where they were before this step, degrees */
    int32_t from[JOINTS];
    uint32_t since;
} walk;

/* Where the servos are to be at the end of a part of the step, steps of the encoder. */
static void key_at(int32_t *to) {
    int32_t hips = !step[walk.key].ahead ? walk.hips : walk.ends ? 0 : -walk.side * walk.way * TURN;
    int32_t stands = walk.side * step[walk.key].stands, hangs = walk.side * step[walk.key].hangs;
    to[LEFT_HIP] = to[RIGHT_HIP] = STEPS(hips);
    to[LEFT_ANKLE] = STEPS(walk.side > 0 ? stands : hangs);
    to[RIGHT_ANKLE] = STEPS(walk.side > 0 ? hangs : stands);
}

static void walk_on(void) {
    int32_t to[JOINTS];
    key_at(to);
    uint32_t gone = hal_millis() - walk.since, all = step[walk.key].ms;
    if (gone >= all) {
        for (int i = 0; i < JOINTS; i++)
            walk.from[i] = to[i];
        walk.since += all;
        gone -= all;
        if (++walk.key == KEYS) {
            walk.key = 0;
            walk.hips = to[LEFT_HIP] * 360 / 4096;
            walk.side = (int8_t)-walk.side;
            walk.left--;
            if (walk.ends) {
                walk.left = 0;
                for (int i = 0; i < JOINTS; i++)
                    goal[i] = to[i];
                send_goals(0);
                moving = true; /* until the servos are there as well */
                due = hal_millis() + LATE_MS;
                return;
            }
            walk.ends = walk.left <= 1;
        }
        key_at(to);
        all = step[walk.key].ms;
    }
    /* Slowly away and slowly there. */
    uint32_t part = gone * 1024 / all;
    int32_t share = (int32_t)(part * part / 1024 * (3 * 1024 - 2 * part) / 1024);
    for (int i = 0; i < JOINTS; i++)
        goal[i] = walk.from[i] + (to[i] - walk.from[i]) * share / 1024;
    send_goals(0);
}

static void walk_begin(int32_t steps) {
    walk.way = steps < 0 ? -1 : 1;
    walk.left = (steps < 0 ? -steps : steps) + 1; /* the first and the last are half as long */
    walk.side = 1;
    walk.ends = false;
    walk.key = 0;
    walk.hips = 0;
    walk.since = hal_millis();
    for (int i = 0; i < JOINTS; i++)
        walk.from[i] = at[i];
    hal_pin_write(BOARD_LAMP, true);
}

static void let_go(void) {
    const uint8_t off = 0;
    uint8_t out[8];
    hal_half_write(BOARD_SERVO, out, servo_write(out, SERVO_EVERYBODY, SERVO_REG_TORQUE, &off, 1));
    moving = false;
    walk.left = 0;
    hal_pin_write(BOARD_LAMP, false);
    hal_uart_puts(BOARD_PC, "free\n");
}

/* The rest of `line` if it begins with `word`, else none. */
static const char *after(const char *word, const char *line) {
    while (*word)
        if (*word++ != *line++)
            return 0;
    return line;
}

/* Reads so many numbers. What comes behind a point counts for nothing. */
static bool numbers(const char *line, int32_t *to, int count) {
    for (int i = 0; i < count; i++) {
        while (*line == ' ')
            line++;
        bool below = *line == '-';
        line += below;
        if (*line < '0' || *line > '9')
            return false;
        for (to[i] = 0; *line >= '0' && *line <= '9'; line++)
            if (to[i] < 1000)
                to[i] = to[i] * 10 + *line - '0';
        if (*line == '.')
            for (line++; *line >= '0' && *line <= '9'; line++) {
            }
        if (below)
            to[i] = -to[i];
    }
    return true;
}

static void obey(const char *line) {
    const char *rest = after("go ", line), *steps = after("walk ", line);
    int32_t to[JOINTS];
    if (after("where", line)) {
        tell("at");
    } else if (after("free", line)) {
        let_go();
    } else if (after("stop", line)) {
        /* Before the other foot goes ahead this step can still be the last, else it is the next. */
        if (walk.left && step[walk.key].ahead)
            walk.left = 2;
        else
            walk.ends = true;
    } else if (walk.left) {
        hal_uart_puts(BOARD_PC, "error: it walks, say stop first\n");
    } else if (steps && numbers(steps, to, 1) && to[0] && to[0] >= -MOST_STEPS && to[0] <= MOST_STEPS) {
        moving = false;
        walk_begin(to[0]);
    } else if (rest && numbers(rest, to, JOINTS)) {
        for (int i = 0; i < JOINTS; i++)
            if (to[i] < joints[i].low || to[i] > joints[i].high) {
                hal_uart_puts(BOARD_PC, "error: too far for joint");
                write_number(i + 1);
                hal_uart_puts(BOARD_PC, "\n");
                return;
            }
        for (int i = 0; i < JOINTS; i++)
            goal[i] = STEPS(to[i]);
        go();
    } else {
        hal_uart_puts(BOARD_PC, "error: say walk 6, stop, go 10 5 10 5, where or free\n");
    }
}

/* The switch of the servos' supply stays open after a short, until it is told to close once more. */
static void switch_again(void) {
    static uint32_t since;
    uint32_t gone = hal_millis() - since;
    if (gone > 500)
        since = hal_millis();
    hal_pin_write(BOARD_OFF, gone <= 50 || gone > 500);
}

int main(void) {
    static button_state key;
    char line[40];
    size_t n = 0;
    int silent = 0;
    hal_init();
    hal_uart_init(BOARD_PC, 115200);
    hal_half_init(BOARD_SERVO, 1000000, HAL_NO_PIN);
    hal_watchdog_start(200);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_mode(BOARD_OFF, HAL_OUT);
    hal_sleep_ms(50); /* the servos wake up */
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_puts(BOARD_PC, "walker: ready\n");
    for (uint32_t round = hal_millis();;) {
        if (hal_millis() - round < ROUND_MS) {
            hal_idle();
            continue;
        }
        round += ROUND_MS;
        hal_watchdog_feed();
        int lost = look();
        if (lost && lost != silent) {
            hal_uart_puts(BOARD_PC, "error: no answer from joint");
            write_number(lost);
            hal_uart_puts(BOARD_PC, "\n");
        }
        if (!lost && silent)
            hal_uart_puts(BOARD_PC, "every joint answers again\n");
        silent = lost;
        if (lost) {
            moving = false;
            walk.left = 0;
            switch_again();
        } else {
            hal_pin_write(BOARD_OFF, false);
        }
        if (button_pressed(&key))
            let_go();
        for (int byte; (byte = hal_uart_get(BOARD_PC)) >= 0;) {
            if (byte != '\n' && byte != '\r') {
                if (n < sizeof line - 1)
                    line[n++] = (char)byte;
            } else if (n) {
                line[n] = 0;
                n = 0;
                obey(line);
            }
        }
        if (walk.left)
            walk_on();
        if (moving && !lost) {
            bool there = hal_millis() - still_since >= STILL_MS;
            for (int i = 0; i < JOINTS; i++)
                there = there && far(i) < NEAR;
            if (there || (int32_t)(hal_millis() - due) > 0) {
                moving = false;
                tell(there ? "at" : "error: something is in the way, at");
            }
        }
    }
}
