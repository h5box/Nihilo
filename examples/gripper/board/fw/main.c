/* The gripper: one servo, a button that grips and lets go, and the same by the words of a computer.
 *
 *     grip        close until something is held, and go on pressing
 *     go 40       open by 40 degrees
 *     where       the angle
 *
 * After power on nothing moves until somebody asks for it. */
#include "board.h"
#include "button.h"
#include "hal.h"
#include "hal_half.h"
#include "sts_servo.h"

enum {
    GRIP_LIMIT = 200,  /* how hard it grips, in 0.1 % of the 2.94 Nm that the servo gives at most: 11 N at 52 mm */
    MOVE_LIMIT = 500,  /* the same while it opens */
    OPEN_DEGREES = 60, /* where the button opens it to */
    MOST_DEGREES = 80,
};

#define STEPS(degrees) ((degrees) * 4096 / 360)

enum {
    SERVO = 1,              /* its number on the bus, as it comes from the factory */
    CLOSED = 2048,          /* what its encoder says when the finger is closed */
    OPEN_SPEED = STEPS(60), /* a second */
    GRIP_SPEED = STEPS(20), /* faster, the swing of the motor presses harder than the limit, and the gears keep that */
    ACCELERATION = 20,      /* 100 steps/s2 each */
    PRESS = STEPS(10),      /* so far beyond closed lies the goal of a grip */
    NEAR = STEPS(1),        /* as good as there */
    EMPTY = STEPS(2),       /* closed further than this: there is nothing between the fingers */
    STILL_MS = 200,         /* what has not moved for so long stands */
    BLOCKED_MS = 1000,      /* the same while it opens: the servo first takes back how far it wanted to press */
    ANSWER_US = 3000,       /* a servo answers within 1 ms */
    ROUND_MS = 20,
};

static servo_reader reader;

static bool ask(const uint8_t *packet, size_t n) {
    while (hal_half_get(BOARD_SERVO) >= 0) {
    }
    reader.got = 0;
    hal_half_write(BOARD_SERVO, packet, n);
    for (uint32_t since = hal_micros(); hal_micros() - since < ANSWER_US;) {
        int byte = hal_half_get(BOARD_SERVO);
        if (byte >= 0 && servo_feed(&reader, (uint8_t)byte) && servo_id(reader.bytes) == SERVO)
            return true;
    }
    return false;
}

/* Steps from closed; false if the servo does not answer. */
static bool where(int32_t *steps) {
    uint8_t out[8];
    if (!ask(out, servo_read(out, SERVO, SERVO_REG_POSITION, 2)))
        return false;
    *steps = servo_signed(servo_word(servo_data(reader.bytes))) - CLOSED;
    return true;
}

/* Goal, speed and limit go in one packet: the servo never moves with an old limit. */
static void move(int32_t steps, uint16_t speed, uint16_t limit) {
    uint16_t goal = (uint16_t)(CLOSED + steps);
    const uint8_t data[9] = {
        ACCELERATION,          (uint8_t)goal,  (uint8_t)(goal >> 8),  0, 0, (uint8_t)speed,
        (uint8_t)(speed >> 8), (uint8_t)limit, (uint8_t)(limit >> 8),
    };
    uint8_t out[24];
    ask(out, servo_write(out, SERVO, SERVO_REG_ACCELERATION, data, sizeof data));
}

static void say(const char *before, int32_t number) {
    char text[12];
    int at = sizeof text;
    uint32_t left = (uint32_t)(number < 0 ? -number : number);
    text[--at] = 0;
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (number < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_PC, before);
    hal_uart_puts(BOARD_PC, text + at);
    hal_uart_puts(BOARD_PC, "\n");
}

static int32_t degrees(int32_t steps) {
    return (steps * 360 + (steps < 0 ? -2048 : 2048)) / 4096;
}

static enum { RESTS, OPENS, GRIPS, HOLDS } doing;
static int32_t goal, seen;
static uint32_t still_since;

static void begin(int what, int32_t steps, uint16_t speed, uint16_t limit) {
    doing = what;
    goal = steps;
    still_since = hal_millis();
    hal_pin_write(BOARD_LAMP, false);
    move(steps, speed, limit);
}

static void grip(void) {
    begin(GRIPS, -PRESS, GRIP_SPEED, GRIP_LIMIT);
}

static void open(int32_t to) {
    /* Until the servo has taken that back it goes on pressing what it holds, and no harder than before. */
    begin(OPENS, STEPS(to), OPEN_SPEED, doing == HOLDS ? GRIP_LIMIT : MOVE_LIMIT);
}

/* The rest of `line` if it begins with `word`, else none. */
static const char *after(const char *word, const char *line) {
    while (*word)
        if (*word++ != *line++)
            return 0;
    return line;
}

/* What a line of the computer asks for. */
static void obey(const char *line, int32_t at) {
    const char *angle = after("go ", line);
    int32_t to = 0;
    if (after("grip", line)) {
        grip();
    } else if (after("where", line)) {
        say("at ", degrees(at));
    } else if (angle && *angle >= '0' && *angle <= '9') {
        for (; *angle >= '0' && *angle <= '9' && to <= MOST_DEGREES; angle++)
            to = to * 10 + *angle - '0';
        if (to > MOST_DEGREES)
            say("error: it opens no further than ", MOST_DEGREES);
        else
            open(to);
    } else {
        hal_uart_puts(BOARD_PC, "error: say grip, go 40 or where\n");
    }
}

/* What has become of the last order. */
static void watch(int32_t at) {
    if (at - seen > 2 || seen - at > 2) {
        seen = at;
        still_since = hal_millis();
    }
    if (doing == HOLDS && at < EMPTY) {
        doing = RESTS;
        hal_pin_write(BOARD_LAMP, false);
        hal_uart_puts(BOARD_PC, "error: lost what it held\n");
    }
    bool arrived = at - goal < NEAR && goal - at < NEAR;
    if (hal_millis() - still_since < (doing == OPENS && !arrived ? BLOCKED_MS : STILL_MS))
        return;
    if (doing == GRIPS) {
        doing = at < EMPTY ? RESTS : HOLDS;
        hal_pin_write(BOARD_LAMP, doing == HOLDS);
        say(doing == HOLDS ? "holds at " : "holds nothing at ", degrees(at));
    } else if (doing == OPENS) {
        doing = RESTS;
        say(arrived ? "at " : "error: something is in the way at ", degrees(at));
    }
}

/* The switch of the servo's supply stays open after a short, until it is told to close once more. */
static void switch_again(void) {
    static uint32_t since;
    uint32_t gone = hal_millis() - since;
    if (gone > 500)
        since = hal_millis();
    hal_pin_write(BOARD_OFF, gone <= 50 || gone > 500);
}

int main(void) {
    static button_state key;
    char line[16];
    size_t n = 0;
    bool there = true;
    hal_init();
    hal_uart_init(BOARD_PC, 115200);
    hal_half_init(BOARD_SERVO, 1000000, HAL_NO_PIN);
    hal_watchdog_start(200);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_mode(BOARD_OFF, HAL_OUT);
    hal_sleep_ms(50); /* the servo wakes up */
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_puts(BOARD_PC, "gripper: ready\n");
    for (uint32_t round = hal_millis();;) {
        if (hal_millis() - round < ROUND_MS) {
            hal_idle();
            continue;
        }
        round += ROUND_MS;
        hal_watchdog_feed();
        int32_t at = 0;
        bool answers = where(&at);
        if (answers != there)
            hal_uart_puts(BOARD_PC, answers ? "the servo answers again\n" : "error: no answer from the servo\n");
        there = answers;
        if (!answers) {
            doing = RESTS;
            switch_again();
        } else {
            hal_pin_write(BOARD_OFF, false);
        }
        if (button_pressed(&key) && answers) {
            if (doing == GRIPS || doing == HOLDS || at < EMPTY)
                open(OPEN_DEGREES);
            else
                grip();
        }
        for (int byte; (byte = hal_uart_get(BOARD_PC)) >= 0;) {
            if (byte != '\n' && byte != '\r') {
                if (n < sizeof line - 1)
                    line[n++] = (char)byte;
            } else if (n) {
                line[n] = 0;
                n = 0;
                if (answers)
                    obey(line, at);
                else
                    hal_uart_puts(BOARD_PC, "error: no answer from the servo\n");
            }
        }
        if (answers)
            watch(at);
    }
}
