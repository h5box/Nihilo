/* The box on the wall by the door.
 *
 * Ten times a second it asks the box at the window, which moves only on such an order and answers with its angle.
 * No good answer for half a second is an alarm; from then on it orders nothing but to stand, and a moment later the
 * window's supply goes off as well.
 *
 * NO_WATCH takes the alarm out; it exists to see the scenarios fail. */
#include "board.h"
#include "button.h"
#include "hal.h"
#include "link.h"
#include "oled.h"

#define DISPLAY 0x3c

enum {
    OPEN_ABOVE = 260, /* tenths of a degree C */
    CLOSE_BELOW = 220,

    ROUND_MS = 100,
    SILENT_MS = 500,      /* after so long without an answer it is an alarm */
    CUT_MS = 700,         /* and after so long the window gets no more supply */
    RETRY_MS = 4000,      /* then it gets a chance again, for CUT_MS: whoever puts a wire right need not wait */
    BY_HAND_MS = 7200000, /* two hours */
    BOTH_MS = 2000,
    AGAIN_MS = 15000, /* after a hand was in the way */
    TRIES = 3,
};

/* 10 kohm at 25 C, B 3435 K, and 2 kohm in its wire, against 10 kohm to the supply: share of the supply at the
 * converter, 65535 for all of it, from -10 C in steps of 5. */
static const uint16_t curve[] = {54292, 51964, 49435, 46755, 43985, 41187, 38422, 35746, 33203,
                                 30825, 28632, 26635, 24833, 23221, 21789, 20523, 19407};

static button_state up, down;
static int16_t warmth; /* tenths of a degree C */
static bool warmth_good;

static uint8_t answer[LINK_ANSWER_BYTES];
static uint32_t answered_at;
static bool answered; /* the link is sound */

static bool feeding;
static uint32_t fed_at;

static uint8_t want = LINK_STOP; /* what the temperature asks for */
static uint8_t by_hand;          /* an order from the buttons, or 0 */
static uint32_t by_hand_at;
static uint32_t both_at;
static bool both, both_done;
static bool setting_up;
static uint32_t setup_at;
static uint8_t tries;
static bool blocked;
static uint32_t blocked_at;
static uint8_t blocked_by; /* what the window said then; an order to stop makes it forget */

static uint32_t beeps_at;
static bool alarmed;

static int16_t window_angle(void) {
    return (int16_t)(answer[3] | answer[4] << 8);
}

static void take_warmth(void) {
    enum { FAR = 24000 }; /* 3 degrees */
    static uint32_t smooth;
    static bool far;
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += hal_adc_read(BOARD_PROBE);
    /* Once 3 degrees away from what it was a tenth of a second ago is a spark, twice is a probe that was put right. */
    bool near = sum < smooth + FAR && smooth < sum + FAR;
    if (!smooth || (far && !near))
        smooth = sum;
    else if (near)
        smooth = smooth - smooth / 4 + sum / 4;
    far = !far && !near;
    /* The converter cuts off what is below its step of 64: on average half of it is missing. */
    uint32_t v = smooth / 16 + 32;
    /* Beyond the curve the wire is torn, or shorted, which leaves the 2 kohm: 10922. */
    warmth_good = v < 60000 && v > 15500;
    enum { LAST = sizeof curve / sizeof *curve - 1 };
    int i = 0;
    while (i < LAST - 1 && v < curve[i + 1])
        i++;
    int32_t step = curve[i] - curve[i + 1];
    warmth = (int16_t)(-100 + 50 * i + ((int32_t)curve[i] - (int32_t)v) * 50 / step);
}

static void feed(bool on, uint32_t now) {
    if (on && !feeding)
        fed_at = now;
    feeding = on;
    hal_pin_write(BOARD_FEED, on);
}

static uint8_t order_now(uint32_t now) {
    /* It may hear and not be heard. Nobody would see then what it does, so it shall stand. */
    if (!answered)
        return LINK_STOP;
    if (setting_up)
        return LINK_SETUP;
    if (by_hand && now - by_hand_at > BY_HAND_MS)
        by_hand = 0;
    uint8_t o = by_hand ? by_hand : want;
    if (answered && answer[2] >= LINK_HAND && answer[2] <= LINK_SAME) {
        /* It stands. An order to stop clears it; then it is tried again, three times. */
        blocked_by = answer[2];
        if (!blocked) {
            blocked = true;
            blocked_at = now;
            tries++;
        }
    }
    if (blocked) {
        if (tries > TRIES || now - blocked_at < AGAIN_MS)
            return now - blocked_at < 1000 ? o : LINK_STOP;
        blocked = false;
    }
    return o;
}

/* Asks and waits for the answer, 12 ms at most. */
static void ask(uint32_t now) {
    static link_reader reader;
    uint8_t m[LINK_ASK_BYTES] = {LINK_ASK, order_now(now)};
    while (hal_uart_get(BOARD_LINE) >= 0) {
    }
    reader.have = 0;
    link_send(BOARD_LINE, BOARD_TALK, m, sizeof m);
    uint32_t began = hal_millis();
    while (hal_millis() - began < 12) {
        int byte = hal_uart_get(BOARD_LINE);
        if (byte < 0) {
            hal_idle();
            continue;
        }
        if (link_take(&reader, (uint8_t)byte, LINK_ANSWER, LINK_ANSWER_BYTES)) {
            for (int i = 0; i < LINK_ANSWER_BYTES; i++)
                answer[i] = reader.bytes[i];
            answered_at = now;
            answered = true;
            return;
        }
    }
}

static void decide(uint32_t now) {
    if (warmth_good) {
        if (warmth > OPEN_ABOVE && want != LINK_OPEN) {
            want = LINK_OPEN;
            tries = 0;
        } else if (warmth < CLOSE_BELOW && want != LINK_CLOSE) {
            want = LINK_CLOSE;
            tries = 0;
        }
    } else {
        want = LINK_STOP;
    }
    /* It is over when the window has stood still for five answers: after a loose plug it begins again by itself. */
    static uint8_t still;
    still = answered && answer[1] != LINK_SETTING_UP ? (uint8_t)(still < 5 ? still + 1 : 5) : 0;
    if (setting_up && now - setup_at > 1000 && (still == 5 || now - setup_at > 20000)) {
        setting_up = false;
        by_hand = 0;
    }

#ifndef NO_WATCH
    if (answered && now - answered_at >= SILENT_MS)
        answered = false;
#endif
    if (feeding && !answered && now - fed_at >= CUT_MS && now - answered_at >= CUT_MS)
        feed(false, now);
    if (!feeding && now - fed_at >= RETRY_MS)
        feed(true, now);
}

static void press(uint8_t wish, uint32_t now) {
    bool moves = answered && (answer[1] == LINK_OPENING || answer[1] == LINK_CLOSING);
    by_hand = moves ? LINK_STOP : wish;
    by_hand_at = now;
    tries = 0;
    blocked = false;
    if (!feeding)
        feed(true, now);
}

static void look_at_buttons(uint32_t now) {
    bool u = button_pressed(&up), d = button_pressed(&down);
    bool uh = button_held(&up) > 0, dh = button_held(&down) > 0;
    if (uh && dh) {
        if (!both) {
            both = true;
            both_done = false;
            both_at = now;
            by_hand = LINK_STOP;
            by_hand_at = now;
        } else if (!both_done && now - both_at >= BOTH_MS) {
            both_done = true;
            setting_up = true;
            setup_at = now;
            blocked = false;
            tries = 0;
        }
        return;
    }
    if (both) {
        /* Both for a moment: back to the thermostat. */
        if (!uh && !dh) {
            if (!both_done)
                by_hand = 0;
            both = false;
        }
        return;
    }
    if (u)
        press(LINK_OPEN, now);
    if (d)
        press(LINK_CLOSE, now);
}

static char *number(char *to, int value) {
    if (value < 0) {
        *to++ = '-';
        value = -value;
    }
    if (value >= 100)
        *to++ = (char)('0' + value / 100 % 10);
    if (value >= 10)
        *to++ = (char)('0' + value / 10 % 10);
    *to++ = (char)('0' + value % 10);
    return to;
}

static char *word(char *to, const char *text) {
    while (*text)
        *to++ = *text++;
    return to;
}

static char stands[3][9]; /* on the display */
static bool lit;          /* it answers */
static uint32_t lit_at;   /* the last time that it was started */

static void light(void) {
    for (int i = 0; i < 3; i++)
        for (int k = 0; k < 9; k++)
            stands[i][k] = 0;
    lit = oled_init(BOARD_BUS, DISPLAY) == 0;
    lit_at = hal_millis();
}

/* A line of eight large letters, written only if it differs from what stands there. */
static void line(int which, const char *text) {
    static const uint8_t page[3] = {0, 3, 6};
    char now[9];
    bool same = true;
    int i = 0;
    for (; i < 8 && text[i]; i++)
        now[i] = text[i];
    for (; i < 8; i++)
        now[i] = ' ';
    now[8] = 0;
    for (i = 0; i < 9; i++)
        same = same && now[i] == stands[which][i];
    if (same || !lit)
        return;
    lit = oled_text(BOARD_BUS, DISPLAY, 0, page[which], 2, now) == 0;
    if (lit)
        for (i = 0; i < 9; i++)
            stands[which][i] = now[i];
}

static const char *trouble(void) {
    /* Torn or shorted cable, or a dead box at the window. The fault output of the electronic fuse would not tell which:
     * it also reports a load that has gone away at once. */
    if (!answered)
        return "NO LINK";
    if (setting_up)
        return 0;
    switch (blocked ? blocked_by : answer[2]) {
    case LINK_HAND:
        return "BLOCKED";
    case LINK_STUCK:
        return "STUCK";
    case LINK_BLIND:
        return "NO ANGLE";
    case LINK_MAGNET:
        return "MAGNET";
    case LINK_SAME:
        /* The box cannot tell which of the two it is. */
        return hal_millis() / 2000 % 2 ? "MAGNET?" : "BLOCKED";
    case LINK_UNSET:
        return "SET UP";
    case LINK_WEAK:
        return "LOW VOLT";
    default:
        break;
    }
    if (!warmth_good)
        return "NO TEMP";
    return 0;
}

static void show(void) {
    char text[12], *t = text;
    /* A display that has gone comes back by itself; the window is served meanwhile. */
    if (!lit && hal_millis() - lit_at >= 1000)
        light();
    if (warmth_good) {
        int tenths = warmth < 0 ? -warmth : warmth;
        if (warmth < 0)
            *t++ = '-';
        t = number(t, tenths / 10);
        *t++ = '.';
        *t++ = (char)('0' + tenths % 10);
        t = word(t, OLED_DEGREE "C");
    } else {
        t = word(t, "--.-");
    }
    *t = 0;
    line(0, text);

    t = text;
    int degrees = (window_angle() + 5) / 10;
    if (!answered || setting_up || answer[2] == LINK_BLIND || answer[2] == LINK_MAGNET || answer[2] == LINK_UNSET) {
        t = word(t, "OPEN ?");
    } else if (answer[1] == LINK_SHUT) {
        t = word(t, "CLOSED");
    } else {
        /* What is not shut is open, be it by 3 mm. */
        if (degrees < 1)
            degrees = 1;
        t = word(t, "OPEN ");
        t = number(t, degrees);
        t = word(t, OLED_DEGREE);
    }
    *t = 0;
    line(1, text);

    const char *wrong = trouble();
    line(2, wrong ? wrong : setting_up ? "SETTING" : by_hand ? "BY HAND" : "AUTO");

    /* Three beeps when it begins and every 20 s as long as it lasts. The lines above took up to 50 ms. */
    uint32_t written = hal_millis();
    if (wrong && (!alarmed || written - beeps_at >= 20000))
        beeps_at = written;
    alarmed = wrong != 0;
}

static void beep(uint32_t now) {
    static bool sounds;
    uint32_t t = now - beeps_at;
    bool on = alarmed && t < 900 && t % 300 < 100;
    if (on != sounds) {
        sounds = on;
        /* A quarter of the period is 3 dB less than half of it and takes half the current. */
        hal_pwm_set(BOARD_TONE, 2700, on ? 250 : 0);
    }
}

int main(void) {
    hal_pin_write(BOARD_FEED, false);
    hal_pin_mode(BOARD_FEED, HAL_OUT);
    hal_pin_write(BOARD_TALK, false);
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_pwm_set(BOARD_TONE, 2700, 0);
    button_init(&up, BOARD_UP, HAL_IN_PULLUP);
    button_init(&down, BOARD_DOWN, HAL_IN_PULLUP);
    hal_uart_init(BOARD_LINE, LINK_BAUD);
    hal_i2c_init(BOARD_BUS, 400000);
    hal_watchdog_start(800);
    feed(true, hal_millis());
    light();

    uint32_t round = hal_millis();
    answered_at = round;
    for (;;) {
        uint32_t now = hal_millis();
        look_at_buttons(now);
        beep(now);
        if (now - round >= ROUND_MS) {
            round = now;
            take_warmth();
            ask(now);
            decide(now);
            if (answered || now - fed_at >= SILENT_MS || !feeding)
                show();
        }
        hal_watchdog_feed();
        while (hal_millis() - now < 5)
            hal_idle();
    }
}
