/* Commands and answers over USB: one line each, words and numbers, for a person at a terminal and for a program.
 * Answers begin with `ok`, `error:`, `note:` or `teach:`; a note may come at any time. */
#include "board.h"
#include "gripper.h"
#include "hal.h"
#include "hal_usb.h"

enum { LINE = 140, WORDS = 24 }; /* what `settings` answers can be sent back as it is */
enum { ALONE_MS = 4000 };        /* a computer needs a second or two to make friends with a new device */

static char line[LINE + 1];
static int length;
static bool too_long;

void text_init(void) {
    hal_usb_init(BOARD_HOST);
}

bool text_connected(void) {
    return hal_usb_connected(BOARD_HOST);
}

void say(const char *text) {
    hal_usb_puts(BOARD_HOST, text);
}
void say_number(int32_t value) {
    char text[12];
    int at = 11;
    uint32_t n = value < 0 ? 0u - (uint32_t)value : (uint32_t)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + n % 10);
        n /= 10;
    } while (n);
    if (value < 0)
        text[--at] = '-';
    say(text + at);
}
void say_tenths(float value) {
    int32_t n = (int32_t)(value * 10.0f + (value < 0 ? -0.5f : 0.5f));
    if (n < 0) {
        say("-");
        n = -n;
    }
    say_number(n / 10);
    const char rest[3] = {'.', (char)('0' + n % 10), 0};
    say(rest);
}

static float to_degrees(int32_t position) {
    return (float)(position - 2048) * 360.0f / 4096.0f;
}

void say_status(void) {
    bool on = supply == SUPPLY_ON || supply == SUPPLY_TEACHING;
    bool taught = settings_ready();
    say("finger=");
    if (on && taught)
        say_tenths(finger_degrees());
    else
        say("?");
    say(" wrist=");
    if (on)
        say_tenths(wrist_degrees());
    else
        say("?");
    say(" grip=");
    say_tenths(on ? grip_newton() : 0.0f);
    say(" state=");
    say(on ? grip_word() : "off");
    say(" temp=");
    if (on) {
        say_number(servos[FINGER].celsius);
        say(",");
        say_number(servos[WRIST].celsius);
    } else {
        say("?,?");
    }
    say(" supply=");
    say_tenths((float)input_mv / 1000.0f);
    say(" stop=");
    say(!input_is_good() ? "?" : stop_is_down() ? "pressed" : wants_button() ? "released" : "clear");
    say(" lost=");
    say(is_lost(FINGER) ? is_lost(WRIST) ? "finger,wrist" : "finger" : is_lost(WRIST) ? "wrist" : "none");
    say("\n");
}

static void say_settings(void) {
    if (set.taught & 1) {
        say("set open ");
        say_tenths(to_degrees(set.open));
        say(" ");
    }
    if (set.taught & 2) {
        say("set closed ");
        say_tenths(to_degrees(set.closed));
        say(" ");
    }
    say("set middle ");
    say_tenths(to_degrees(set.middle));
    say(" set length ");
    say_number(set.length_mm);
    say(" set swap ");
    say_number(set.swapped);
    say(" set soft ");
    say_tenths((float)set.soft / 10.0f);
    say(" set hard ");
    say_number(set.hard);
    say(settings_ready() ? "\n" : " (not taught yet)\n");
}

static void say_help(void) {
    say("open | soft | hard | left [degrees] | right [degrees] | wrist <degrees>\n");
    say("on: servos hold where they are | stop: servos off | status | settings\n");
    say("teach | teach open | teach closed | teach middle | teach end | number 1 | number 2\n");
    say("set open|closed|middle <degrees of the servo> | set length <mm> | set swap 0|1\n");
    say("set soft <N> | set hard <N>: how strong the two grips are\n");
    say("hang: stops the program, to try the emergency stop and the watchdog\n");
}

static bool same(const char *a, const char *b) {
    while (*a && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

/* "12", "-3.5": in tenths. */
static bool number(const char *text, int32_t *tenths) {
    bool minus = *text == '-';
    if (minus)
        text++;
    if (*text < '0' || *text > '9')
        return false;
    int32_t value = 0;
    while (*text >= '0' && *text <= '9' && value < 100000)
        value = value * 10 + *text++ - '0';
    value *= 10;
    if (*text == '.') {
        text++;
        if (*text >= '0' && *text <= '9')
            value += *text++ - '0';
        while (*text >= '0' && *text <= '9')
            text++;
    }
    *tenths = minus ? -value : value;
    return *text == 0;
}
static int32_t steps(int32_t tenths) {
    return tenths * 4096 / 3600;
}

static void set_one(const char *what, int32_t tenths) {
    int32_t position = 2048 + steps(tenths);
    bool place = position >= 0 && position <= 4095;
    if (same(what, "open") && place) {
        set.open = (int16_t)position;
        set.taught |= 1;
    } else if (same(what, "closed") && place) {
        set.closed = (int16_t)position;
        set.taught |= 2;
    } else if (same(what, "middle") && place) {
        set.middle = (int16_t)position;
    } else if (same(what, "length") && tenths >= 200 && tenths <= 3000) {
        set.length_mm = (int16_t)(tenths / 10);
    } else if (same(what, "swap") && (tenths == 0 || tenths == 10)) {
        set.swapped = tenths == 10;
    } else if (same(what, "soft") && tenths >= 5 && tenths <= 30) {
        set.soft = (uint8_t)tenths;
    } else if (same(what, "hard") && tenths >= 50 && tenths <= 250) {
        set.hard = (uint8_t)(tenths / 10);
    } else {
        say("error: set takes open, closed, middle (-180 to 179.9 degrees), length (20 to 300 mm), swap (0, 1),"
            " soft (0.5 to 3 N) or hard (5 to 25 N)\n");
        return;
    }
    if (set.taught == 3) {
        int32_t apart = set.open > set.closed ? set.open - set.closed : set.closed - set.open;
        if (apart < 4096 * 10 / 360 || apart > 2048) {
            set.taught = same(what, "open") ? 1 : 2;
            say("error: open and closed must be 10 to 180 degrees apart; give the other one again\n");
        }
    }
}

typedef struct {
    const char *word, *also; /* the same in Chinese, UTF-8 */
    action what;
} command;
static const command commands[] = {
    {"open", "张开", DO_OPEN},   {"soft", "轻抓", DO_SOFT},   {"hard", "用力抓", DO_HARD}, {"left", "左转", DO_LEFT},
    {"right", "右转", DO_RIGHT}, {"wrist", "手腕", DO_WRIST}, {"on", "上电", DO_NOTHING},
};

static void obey(char *word[], int n) {
    int32_t tenths = 0;
    bool has_number = n > 1 && number(word[1], &tenths);
    for (size_t i = 0; i < sizeof commands / sizeof commands[0]; i++) {
        action what = commands[i].what;
        if (!same(word[0], commands[i].word) && !same(word[0], commands[i].also))
            continue;
        if ((what == DO_WRIST && !has_number) || (n > 1 && !has_number) ||
            ((what == DO_LEFT || what == DO_RIGHT) && has_number && tenths <= 0)) {
            say("error: this needs a number of degrees\n");
            return;
        }
        int32_t value = steps(tenths);
        if ((what == DO_LEFT || what == DO_RIGHT) && !has_number)
            value = steps(150);
        if (ask_for(what, value, false))
            say("ok\n");
        return;
    }
    if (same(word[0], "stop") || same(word[0], "停止")) {
        all_off();
        say("ok: servos are off\n");
    } else if (same(word[0], "status") || same(word[0], "状态")) {
        say_status();
    } else if (same(word[0], "settings")) {
        say_settings();
    } else if (same(word[0], "help") || same(word[0], "帮助") || same(word[0], "?")) {
        say_help();
    } else if (same(word[0], "hang")) {
        say("ok: the program stands still now\n");
        for (;;) {
        }
    } else if (same(word[0], "set")) {
        if (supply != SUPPLY_OFF) {
            say("error: switch the servos off first: stop\n");
            return;
        }
        bool good = n > 2;
        for (int i = 0; i < n && good; i += 3) {
            good = i + 2 < n && same(word[i], "set") && number(word[i + 2], &tenths);
            if (good)
                set_one(word[i + 1], tenths);
        }
        if (good && settings_save())
            say_settings();
        if (!good)
            say("error: for example: set open 75\n");
    } else if (same(word[0], "teach") && n == 1) {
        if (ask_for(DO_TEACH, 0, false))
            say("ok\n");
    } else if (same(word[0], "teach") || same(word[0], "number")) {
        if (supply != SUPPLY_TEACHING)
            say("error: type `teach` first\n");
        else if (same(word[0], "number") && has_number && (tenths == 10 || tenths == 20))
            teach_number((uint8_t)(tenths / 10));
        else if (same(word[1], "open"))
            teach_store(TEACH_OPEN);
        else if (same(word[1], "closed"))
            teach_store(TEACH_CLOSED);
        else if (same(word[1], "middle"))
            teach_store(TEACH_MIDDLE);
        else if (same(word[1], "end")) {
            all_off();
            say("ok: servos are off\n");
        } else
            say("error: teach open, closed, middle or end; number 1 or 2\n");
    } else {
        say("error: unknown word; type: help\n");
    }
}

static void end_of_line(void) {
    char *word[WORDS + 1];
    int n = 0;
    line[length] = 0;
    for (char *at = line; *at && n < WORDS + 1;) {
        while (*at == ' ' || *at == '\t')
            *at++ = 0;
        if (*at)
            word[n++] = at;
        while (*at && *at != ' ' && *at != '\t')
            at++;
    }
    if (too_long || n > WORDS)
        say("error: line too long\n");
    else if (n)
        obey(word, n);
    length = 0;
    too_long = false;
}

/* A computer that got no answer a few times, because a wire was loose or touched another, leaves the board alone until
 * the plug is pulled. So the board pulls it itself while nobody is there; without a computer that disturbs nobody. */
static void look_for_computer(void) {
    static uint32_t alone_since;
    if (text_connected()) {
        alone_since = hal_millis();
    } else if (hal_millis() - alone_since >= ALONE_MS) {
        hal_usb_replug(BOARD_HOST);
        alone_since = hal_millis();
    }
}

void text_step(void) {
    int byte;
    look_for_computer();
    while ((byte = hal_usb_get(BOARD_HOST)) >= 0) {
        if (byte == '\n' || byte == '\r') {
            end_of_line();
        } else if (length < LINE) {
            line[length++] = byte >= 'A' && byte <= 'Z' ? (char)(byte - 'A' + 'a') : (char)byte;
        } else {
            too_long = true;
        }
    }
}
