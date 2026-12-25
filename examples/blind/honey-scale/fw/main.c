/* A scale for filling honey into jars.
 *
 * It shows whole grams of what has come into the jar since the button was pressed, or says in words
 * why there is no number. It never shows a number that it does not believe: not before the button
 * was pressed, not without a calibration, not with a wire off, not with a hand on the plate if it can
 * tell that from a weight. */
#include "board.h"
#include "button.h"
#include "hal.h"
#include "scale.h"
#include "screen.h"
#include "store.h"

#define FULL_G 500 /* green from here on */
#define OVER_G 505 /* red above */

/* 1 mV/V at 3 kg and a gain of 128 make 716 counts of a gram, 15 % more or less from bar to bar.
 * What only asks whether something is steady needs it no better than that. */
#define GRAM 716
#define STEADY_ROUGH GRAM       /* for the zero and for calibrating: 1 g */
#define STEADY_SLOPE (2 * GRAM) /* a second */

/* Honey runs, a hand trembles or pushes. Honey that starts or stops with 100 g/s leaves the line
 * by 5 g at most while the line leans by 50 g/s; so far it may. */
#define ROUGH (3 * GRAM)
#define ROUGH_PER_SLOPE 16   /* and 1/16 s of the slope */
#define FASTEST (400 * GRAM) /* a second: no tap for honey does that */
/* This far off the line it was a push, 25 g and more at once, and no honey. */
#define PUSH (12 * GRAM)
#define FOREIGN_MG 20000 /* less than this may have been honey */
#define NOTHING_MG 8000  /* and this much may be left when the push is over */
#define SETTLE_MS 450    /* the push is out of the line then */
#define STEP_MS 1000     /* every step is out of the line by then */
#define FALLING_MG 2000  /* a second: the hand is still on its way */
/* A jar that is set on comes as fast as a hand, but then it lies still. At rest the results keep within
 * 0.2 g of their line, with three times the noise of the data sheet within 0.6 g. A hand varies by 5 %
 * of what it presses with (an estimate; fingers that press lightly were found to vary by 4 to 7 %): in
 * ten minutes of such pressing, computed, 100 g of it were never still for so long, 50 g now and then.
 * It may rise meanwhile, for the honey may run already: 50 g a second, and that uneven by 20 %. */
#define STILL_ROUGH GRAM
#define STILL_PER_SLOPE 64 /* and 1/64 s of the slope */
#define STILL_MS 1500

#define LIMIT_MG 3000000 /* what the bar is made for */
#define GONE_MG (-20000)
#define BACK_LESS_MG 100000 /* the same jar again, after somebody took honey out */

#define HYSTERESIS_MG 600 /* a number between two grams does not flicker */
#define PICTURE_MS 100
#define HOLD_MS 3000
#define PATIENCE_MS 3000
#define LEAVE_MS 120000 /* of a calibration nobody goes on with */
#define NOTE_MS 2500
#define HELLO_MS 600
#define WATCHDOG_MS 1000

typedef enum { UNCALIBRATED, READY, WEIGHING, CAL_EMPTY, CAL_LOAD } mode;

static const char HELLO[] = "\1HONEY\nSCALE\nV " BOARD_VERSION "\n";
static const char HOW_CALIBRATE[] = "CALIBRATE:\nHOLD THE\nBUTTON\n3 SECONDS\n";
static const char HOW_WEIGH[] = "JAR ON THE\nPLATE,\nTHEN PRESS\nBUTTON\n";
static const char HOW_EMPTY[] = "CALIBRATE:\nCLEAR THE\nPLATE,\nTHEN PRESS\n";
static const char HOW_LOAD[] = "PUT 500 g,\n1 OR 2 kg\nON IT,\nTHEN PRESS\n";
static const char SAVED_500[] = "\1"
                                "500 g\nIS SAVED\n";
static const char SAVED_1000[] = "\1"
                                 "1 kg\nIS SAVED\n";
static const char SAVED_2000[] = "\1"
                                 "2 kg\nIS SAVED\n";
static const char WRONG[] = "WRONG\nWEIGHT:\nUSE 500 g,\n1 OR 2 kg\n";
static const char HANDS[] = "\1HANDS\n\1 OFF!\n";
static const char HEAVY[] = "\1 TOO\n\1HEAVY\n";
static const char WIRE_SUPPLY[] = "\1WIRE\nBROKEN:\nRED, BLACK\n";
static const char WIRE_GREEN[] = "\1WIRE\nBROKEN:\nGREEN\n";
static const char WIRE_WHITE[] = "\1WIRE\nBROKEN:\nWHITE\n";
static const char NO_CONVERTER[] = "\1"
                                   "FAULT\nCONVERTER\nCHIP\n";
static const char NO_MEMORY[] = "\1"
                                "FAULT\nMEMORY\nCHIP\n";

static mode state;
static calibration cal;
static int32_t cal_zero;
static uint32_t cal_since;

static const char *note; /* shown until note_end, whatever else there is to say */
static uint32_t note_end;
static const char *fault; /* of wire or chip */

static bool measuring; /* the button was pressed: the next steady moment counts */
static uint32_t patience;

static int32_t tare;
static int32_t gross;      /* mg above the empty plate, of the last line */
static int32_t base, flow; /* mg and mg/s, of the last line that was straight and believed */
static uint32_t base_at;
static bool shaken, pushed;
static uint32_t shaken_at;
static bool foreign;         /* something came at once: a hand, or a weight that is set on */
static uint32_t restless_at; /* the last line that did not lie still */
static bool gone;            /* the jar was taken off */
static int32_t grams;        /* the number on the display */

static int32_t magnitude(int32_t v) {
    return v < 0 ? -v : v;
}

static int32_t milligrams(int32_t counts) {
    return (int32_t)((int64_t)counts * (cal.grams * 1000) / cal.span);
}

static bool due(uint32_t now, uint32_t when) {
    return (int32_t)(now - when) >= 0;
}

static void say(const char *word) {
    static const char *last;
    if (word == last)
        return;
    last = word;
    for (; *word; word++)
        if (*word != '\1')
            hal_uart_write(BOARD_SERIAL, *word == '\n' ? " " : word, 1);
    hal_uart_puts(BOARD_SERIAL, "\n");
}

static void tell(const char *text, uint32_t ms) {
    note = text;
    note_end = hal_millis() + ms;
}

static void forget_jar(void) {
    shaken = pushed = gone = foreign = false;
    if (state == WEIGHING)
        state = READY;
}

static void steady_moment(const scale_line *l) {
    static const struct {
        int16_t grams;
        const char *text;
    } weights[] = {{500, SAVED_500}, {1000, SAVED_1000}, {2000, SAVED_2000}};

    measuring = false;
    if (state == READY || state == WEIGHING) {
        tare = l->mean;
        base = flow = grams = 0;
        base_at = hal_millis();
        state = WEIGHING;
        shaken = pushed = gone = foreign = false;
        return;
    }
    if (state == CAL_EMPTY) {
        cal_zero = l->mean;
        state = CAL_LOAD;
        return;
    }
    calibration c = {.zero = cal_zero, .span = l->mean - cal_zero};
    const char *text = WRONG;
    for (unsigned i = 0; i < sizeof weights / sizeof *weights; i++) {
        int32_t nominal = weights[i].grams * GRAM;
        if (magnitude(magnitude(c.span) - nominal) < nominal / 5) {
            c.grams = weights[i].grams;
            text = weights[i].text;
        }
    }
    if (c.grams) {
        if (store_save(&c)) {
            cal = c;
            state = READY;
        } else {
            text = NO_MEMORY;
        }
    }
    tell(text, NOTE_MS);
}

/* One new line while a jar is being filled. */
static void weigh(const scale_line *l, uint32_t now) {
    int32_t value = milligrams(l->value - tare), slope = milligrams(l->slope);
    int32_t steep = magnitude(l->slope);
    bool calm = steep <= FASTEST && l->rough <= ROUGH + steep / ROUGH_PER_SLOPE;
    bool straight = calm && l->rough <= STILL_ROUGH + steep / STILL_PER_SLOPE;
    bool falling = slope <= -FALLING_MG;
    bool still = straight && !falling;
    if (!still)
        restless_at = now;
    if (!calm) {
        if (!shaken)
            shaken_at = now;
        shaken = true;
        pushed = pushed || l->rough > PUSH;
        return;
    }
    if (gone) {
        /* Another jar needs the button; the same one is known by its weight. */
        shaken = pushed = false;
        if (value > base - BACK_LESS_MG && value < base + FOREIGN_MG && value > GONE_MG && l->rough < STEADY_ROUGH)
            gone = false;
        else
            return;
    }
    if (value < GONE_MG) {
        gone = true;
        shaken = pushed = foreign = false;
        return;
    }
    uint32_t age = now - base_at;
    int32_t honey = age < 10 * STEP_MS ? flow / 1000 * (int32_t)age : 0; /* may have run in since */
    /* Honey does not run back: what is less than it was somebody holds up, or took off. */
    bool less = value < base - FOREIGN_MG && value > NOTHING_MG;
    if (less || (pushed && value - base - honey > FOREIGN_MG))
        foreign = true;
    shaken = pushed = false;
    if (foreign) {
        /* A hand is off again when the old number is back, or the one that the honey has made of it
         * if it still runs as before. What stays, and stays still, was set on, or taken off. */
        bool runs = magnitude(slope - flow) <= flow / 8;
        bool back = still && !less && (value - base < NOTHING_MG || (runs && value - base - honey < NOTHING_MG));
        foreign = !back && now - restless_at < STILL_MS;
    }
    if (foreign)
        return;
    /* On the way up a step no line is straight. On a table that shakes none may be, however long. While a
     * jar is being lifted, `base` stays what was in it: it may come back. */
    if (!falling && (straight || age > STEP_MS)) {
        base = value;
        flow = straight ? slope : 0;
        base_at = now;
    }
    if (magnitude(value - grams * 1000) > HYSTERESIS_MG)
        grams = (value + (value < 0 ? -500 : 500)) / 1000;
}

static void lamps(bool green, bool red) {
    hal_pin_write(BOARD_GREEN, green);
    hal_pin_write(BOARD_RED, red);
}

/* What there is to say, the most urgent first; NULL if it is a number. */
static const char *words(uint32_t now) {
    if (fault)
        return fault;
    if (note && !due(now, note_end))
        return note;
    note = NULL;
    switch (state) {
    case UNCALIBRATED:
        return HOW_CALIBRATE;
    case CAL_EMPTY:
        return HOW_EMPTY;
    case CAL_LOAD:
        return HOW_LOAD;
    default:
        break;
    }
    if (gross > LIMIT_MG)
        return HEAVY;
    if (state == READY)
        return HOW_WEIGH;
    if (foreign || (shaken && now - shaken_at > SETTLE_MS))
        return HANDS;
    return gone ? HOW_WEIGH : NULL;
}

int main(void) {
    static button_state key;
    hal_pin_mode(BOARD_GREEN, HAL_OUT);
    hal_pin_mode(BOARD_RED, HAL_OUT);
    lamps(true, true); /* so that whoever plugs it in sees both */
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
    hal_watchdog_start(WATCHDOG_MS);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    scale_start();

    store_result memory = store_load(&cal);
    state = memory == STORE_FOUND ? READY : UNCALIBRATED;
    if (memory == STORE_DEAD)
        fault = NO_MEMORY;
    tell(HELLO, HELLO_MS);

    uint32_t picture = 0;
    bool held = false;
    for (;;) {
        hal_watchdog_feed();
        uint32_t now = hal_millis();

        scale_line line;
        scale_event event = scale_poll(&line);
        if (event >= SCALE_WIRE_SUPPLY) {
            fault = event == SCALE_WIRE_SUPPLY  ? WIRE_SUPPLY
                    : event == SCALE_WIRE_GREEN ? WIRE_GREEN
                    : event == SCALE_WIRE_WHITE ? WIRE_WHITE
                                                : NO_CONVERTER;
            forget_jar();
            measuring = false;
            if (state == CAL_LOAD)
                state = CAL_EMPTY;
        }
        if (event == SCALE_LINE) {
            if (memory != STORE_DEAD)
                fault = NULL;
            gross = cal.span ? milligrams(line.value - cal.zero) : 0;
            if (measuring && line.rough < STEADY_ROUGH && magnitude(line.slope) < STEADY_SLOPE)
                steady_moment(&line);
            else if (state == WEIGHING)
                weigh(&line, now);
        }

        if (button_pressed(&key) && !fault && state != UNCALIBRATED) {
            measuring = true;
            patience = now + PATIENCE_MS;
            cal_since = now;
            note = NULL;
        }
        if (measuring && due(now, patience)) {
            measuring = false;
            tell(HANDS, NOTE_MS);
        }
        if (button_held(&key) < HOLD_MS) {
            held = false;
        } else if (!held && !fault) {
            held = true;
            measuring = false;
            state = CAL_EMPTY;
            cal_since = now;
            note = NULL;
        }
        if ((state == CAL_EMPTY || state == CAL_LOAD) && now - cal_since > LEAVE_MS)
            state = cal.span ? READY : UNCALIBRATED;

        const char *text = words(now);
        if (text) {
            screen_text(text);
            if (text != HELLO)
                lamps(false, false);
            say(text);
            picture = now; /* else it lies in the future again after 25 days of words */
        } else if (due(now, picture)) {
            picture = now + PICTURE_MS;
            screen_number(grams);
            lamps(grams >= FULL_G && grams <= OVER_G, grams > OVER_G);
        }
        screen_step();
        hal_idle();
    }
}
