/* The arm: three servos on one wire, led by the words of a computer.
 *
 *     go 20 30 40   turn, shoulder and elbow in degrees; all arrive together
 *     where         where they stand
 *     free          no torque, so that a hand can move them; the button does the same
 *
 * After power on nothing moves until somebody asks for it. */
#include "board.h"
#include "button.h"
#include "hal.h"
#include "hal_half.h"
#include "sts_servo.h"

#define STEPS(degrees) ((degrees) * 4096 / 360)

enum { JOINTS = 3 };

/* Number on the bus, which way its shaft turns when the joint goes up, and how far the joint may go, degrees. */
static const struct {
    uint8_t id;
    int8_t way;
    int16_t low, high;
} joints[JOINTS] = {{1, 1, -120, 120}, {2, 1, -60, 80}, {3, -1, -110, 110}};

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
 */
static void go(void) {
    enum { EACH = 9 };
    uint8_t data[JOINTS * EACH], ids[JOINTS], out[SERVO_PACKET];
    int32_t longest = 1;
    for (int i = 0; i < JOINTS; i++)
        if (far(i) > longest)
            longest = far(i);
    for (int i = 0; i < JOINTS; i++) {
        uint16_t to = (uint16_t)(MIDDLE + joints[i].way * goal[i]);
        /* Speed 0 would be as fast as it can. */
        uint16_t speed = (uint16_t)(1 + SPEED * far(i) / longest);
        uint8_t faster = (uint8_t)(1 + ACCELERATION * far(i) / longest);
        const uint8_t one[EACH] = {
            faster,         (uint8_t)to,           (uint8_t)(to >> 8), 0,          0,
            (uint8_t)speed, (uint8_t)(speed >> 8), LIMIT & 255,        LIMIT >> 8,
        };
        for (int k = 0; k < EACH; k++)
            data[i * EACH + k] = one[k];
        ids[i] = joints[i].id;
    }
    hal_half_write(BOARD_SERVO, out, servo_sync_write(out, ids, JOINTS, SERVO_REG_ACCELERATION, data, EACH));
    moving = true;
    due = hal_millis() + (uint32_t)(longest * 1000 / SPEED) + LATE_MS;
    hal_pin_write(BOARD_LAMP, true);
}

static void let_go(void) {
    const uint8_t off = 0;
    uint8_t out[8];
    hal_half_write(BOARD_SERVO, out, servo_write(out, SERVO_EVERYBODY, SERVO_REG_TORQUE, &off, 1));
    moving = false;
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

/* Reads one angle for each joint. What comes behind a point counts for nothing. */
static bool angles(const char *line, int32_t *to) {
    for (int i = 0; i < JOINTS; i++) {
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
    const char *rest = after("go ", line);
    int32_t to[JOINTS];
    if (after("where", line)) {
        tell("at");
    } else if (after("free", line)) {
        let_go();
    } else if (rest && angles(rest, to)) {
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
        hal_uart_puts(BOARD_PC, "error: say go 20 30 40, where or free\n");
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
    hal_uart_puts(BOARD_PC, "arm: ready\n");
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
