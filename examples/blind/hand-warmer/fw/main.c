/* The program of the hand warmer.
 *
 * One loop, once per millisecond. The heater is switched slowly, in frames of 100 ms, so that no coil and no
 * fast edge is needed. In every frame there are some milliseconds without heating: then the rest of the
 * measuring is done.
 *
 *  - Power: the voltage under load tells what the heater gets while it is on; the share of the frame is chosen
 *    so that it gets 5 W on average, with a full cell as with an empty one.
 *  - Warmth: between 41 and 43 C the power falls to nothing. The warmer of the two thermistors counts. They sit
 *    beside the heating resistors, on the side of the parts: while it heats they are some degrees warmer than the
 *    smooth side that lies on the hand, so the error is on the safe side.
 *    A comparator and a transistor of its own open the heater's circuit at 45 C whatever this program does.
 *  - The button counts when it is let go after 1 to 3 s, which the light shows. So nothing that lies on it for
 *    longer, in a bag or on a handlebar, can switch the heater on.
 *  - The cell: below 3.15 V under load the device switches itself off, and then takes nothing any more.
 */
#include "board.h"
#include "button.h"
#include "hal.h"

enum {
    FRAME_MS = 100,
    LONGEST_MS = 94, /* the pause that is left for measuring */
    TARGET_MW = 5000,
    HEATER_MOHM = 1964,  /* 112 resistors of 220 ohm side by side */
    SWITCHES_MOHM = 50,  /* transistors and copper, all of it on the board and so of use, too */
    REFERENCE_MV = 3000, /* REF3030 */
    WARM_FROM = 410,     /* 0.1 C: from here on less power .. */
    WARM_TO = 430,       /* .. and none from here on */
    LEAST = -350,
    MOST = 750,         /* 0.1 C: what a sound thermistor may say */
    APART = 100,        /* 0.1 C between the two for 5 s: one of them lies */
    EMPTY_MV = 3150,    /* under load; the maker of the cell warns of less than 3.0 V */
    START_MV = 3300,    /* without load; less is not worth beginning */
    HOLD_MS = 1000,     /* the button switches on and off when it is let go after so long .. */
    SQUEEZED_MS = 3000, /* .. but not after so long: then the glove was squeezed, on a handlebar */
};

typedef enum { ASKED, SHOWING, HEATING, CHARGING, EMPTY, BROKEN, LEAVING } mode;

static button_state key;
static mode now_mode;
static uint32_t since; /* when this mode began */
static uint8_t on_ms;  /* how long the heater is on in this frame */
static uint16_t loaded_mv, rest_mv;
static int16_t plate, guard; /* 0.1 C */
static uint16_t power_mw;    /* what the heater gets on average */
static uint8_t level;        /* 1 .. 4 quarters */
static uint8_t low_frames, apart_frames, wrong_frames;
static bool testing; /* the thermostat of the hardware, on the bench */
static uint32_t test_since;
static const char *trouble = "";
static bool ripe; /* the button has been held long enough: let go now */

/* ---- telling what goes on, one character per millisecond so that nothing waits for it */
static char line[72];
static uint8_t line_at, line_end;

static void say(const char *text) {
    while (*text && line_end < sizeof line)
        line[line_end++] = *text++;
}

static void say_number(int32_t value, int decimals) {
    char digits[10];
    int n = 0;
    if (value < 0) {
        say("-");
        value = -value;
    }
    do {
        digits[n++] = (char)('0' + value % 10);
        value /= 10;
        if (n == decimals)
            digits[n++] = '.';
    } while (value || (decimals && n < decimals + 2));
    while (n && line_end < sizeof line)
        line[line_end++] = digits[--n];
}

static void speak(void) {
    if (line_at < line_end)
        hal_uart_write(BOARD_SERIAL, &line[line_at++], 1);
    if (line_at == line_end)
        line_at = line_end = 0;
}

/* ---- measuring */

/* What the converter says from -40 C on, every 5 K, for a thermistor of 10 kohm, B 3380 K, above 5.1 kohm:
 * 65535 * 5100 / (5100 + R(T)). Between two points a straight line is at most 0.16 K off. */
static const uint16_t curve[] = {1387,  1867,  2475,  3236,  4172,  5303,  6649,  8222,  10030,
                                 12068, 14325, 16778, 19394, 22134, 24952, 27802, 30635, 33411,
                                 36093, 38651, 41064, 43317, 45404, 47321, 49073, 50664, 52105};
#define POINTS ((int)(sizeof curve / sizeof curve[0]))

static int16_t celsius(hal_adc in) {
    uint32_t sum = 0;
    for (int i = 0; i < 4; i++)
        sum += hal_adc_read(in);
    int32_t a = (int32_t)(sum / 4);
    if (a < curve[0])
        return -400;
    for (int i = 1; i < POINTS; i++)
        if (a < curve[i])
            return (int16_t)(-400 + 50 * (i - 1) + 50 * (a - curve[i - 1]) / (curve[i] - curve[i - 1]));
    return 900;
}

/* The supply, reckoned back from the reference of 0.2 %; the one inside of the chip is only good to 2.5 %. */
static uint16_t supply_mv(void) {
    uint32_t sum = 0;
    for (int i = 0; i < 4; i++)
        sum += hal_adc_read(BOARD_REFERENCE);
    return sum ? (uint16_t)((uint32_t)REFERENCE_MV * 4 * 4096 / (sum / 16)) : 0;
}

/* How full the cell is, from the voltage without load. Under a load that has lasted the cell stays some
 * 40 mV lower for a while. */
static void judge_level(void) {
    uint16_t mv = (uint16_t)(rest_mv + 40 * power_mw / TARGET_MW);
    uint8_t now = mv >= 3985 ? 4 : mv >= 3835 ? 3 : mv >= 3750 ? 2 : 1;
    /* It never goes up while the cell is used. */
    if (level == 0 || now < level)
        level = now;
}

/* ---- modes */
static void heater(bool on) {
    hal_pin_write(BOARD_HEAT, on);
}

static void enter(mode m) {
    heater(false);
    now_mode = m;
    since = hal_millis();
    power_mw = 0;
    on_ms = 0;
    low_frames = apart_frames = wrong_frames = 0;
    static const char *const names[] = {"asked\r\n", "show\r\n", "heat\r\n", "charge\r\n",
                                        "empty\r\n", "broken ",  "off\r\n"};
    line_at = line_end = 0;
    say(names[m]);
    if (m == BROKEN) {
        say(trouble);
        say("\r\n");
    }
}

static void broken(const char *why) {
    trouble = why;
    enter(BROKEN);
}

/* Once per frame, while the heater is off. */
static void measure(void) {
    rest_mv = supply_mv();
    plate = celsius(BOARD_PLATE);
    guard = celsius(BOARD_GUARD);
}

static void decide(void) {
    int16_t warmest = plate > guard ? plate : guard;
    int16_t coolest = plate > guard ? guard : plate;
    if (coolest < LEAST || warmest > MOST) {
        broken("sensor");
        return;
    }
    apart_frames = (uint8_t)(warmest - coolest > APART ? apart_frames + 1 : 0);
    if (apart_frames > 50) {
        broken("sensors differ");
        return;
    }
    /* With the heater off its cold end has the voltage of the cell, unless the thermostat has opened. */
    wrong_frames = (uint8_t)(!hal_pin_read(BOARD_SENSE) && warmest < 400 ? wrong_frames + 1 : 0);
    if (wrong_frames > 5) {
        broken("switch");
        return;
    }
    low_frames = (uint8_t)(loaded_mv && loaded_mv < EMPTY_MV ? low_frames + 1 : 0);
    if (low_frames > 10 || rest_mv < EMPTY_MV + 100) {
        enter(EMPTY);
        return;
    }
    uint32_t want = TARGET_MW;
    if (warmest > WARM_FROM)
        want = warmest >= WARM_TO ? 0 : want * (uint32_t)(WARM_TO - warmest) / (WARM_TO - WARM_FROM);
    /* Before the first measurement under load: what the cell and its wires will take. */
    uint32_t mv = loaded_mv ? loaded_mv : rest_mv * 9u / 10;
    uint32_t heater_mv = mv * HEATER_MOHM / (HEATER_MOHM + SWITCHES_MOHM);
    uint32_t full_mw = heater_mv * heater_mv / HEATER_MOHM;
    uint32_t ms = (want * FRAME_MS + full_mw / 2) / full_mw;
    if (ms > LONGEST_MS || testing)
        ms = LONGEST_MS;
    power_mw = (uint16_t)(full_mw * ms / FRAME_MS);
    on_ms = (uint8_t)ms;
    if (!on_ms)
        loaded_mv = 0;
    judge_level();
}

static void report(void) {
    static const char *const names[] = {"asked", "show", "heat", "charge", "empty", "broken", "off"};
    say(names[now_mode]);
    say(" P=");
    say_number(power_mw / 10, 2);
    say("W T=");
    say_number(plate, 1);
    say("C G=");
    say_number(guard, 1);
    say("C U=");
    say_number(rest_mv, 3);
    say("V L=");
    say_number(level, 0);
    say(testing ? " TEST\r\n" : "\r\n");
}

/* Each millisecond of a frame. */
static void heat(uint32_t ms) {
    if (ms == 0 && on_ms)
        heater(true);
    if (on_ms && ms == on_ms) {
        /* still on: the voltage under load, and whether the transistor conducts */
        loaded_mv = supply_mv();
        bool open = hal_pin_read(BOARD_SENSE);
        heater(false);
        if (open) {
            broken("heater");
            return;
        }
    }
    if (ms == FRAME_MS - 3)
        measure();
    if (ms == FRAME_MS - 2)
        decide();
}

/* ---- the light: quarters as blinks, the last one red */
static void light(bool red, bool green) {
    hal_pin_write(BOARD_RED, red);
    hal_pin_write(BOARD_GREEN, green);
}

static bool blinks(uint32_t ms, uint8_t count) {
    return ms < 400u * count && ms % 400 < 150;
}

static void show_light(uint32_t age) {
    bool blink;
    switch (now_mode) {
    case ASKED: /* green: let go, and it heats */
        light(false, ripe);
        break;
    case SHOWING:
    case HEATING:
        /* After the long green light a pause, or nobody could tell it from the first blink. */
        blink = blinks((now_mode == HEATING ? age + 4200 : age) % 5000, level);
        if (ripe) /* red: let go, and it is off */
            light(true, false);
        else
            light(blink && level == 1, blink && level > 1);
        break;
    case CHARGING:
        if (!hal_pin_read(BOARD_FULL))
            light(false, true);
        else if (!hal_pin_read(BOARD_CHARGING))
            light(false, age % 2000 < 1000);
        else
            light(age % 2000 < 100, false); /* too cold or too warm to charge */
        break;
    case EMPTY:
        light(age % 200 < 100, false);
        break;
    case BROKEN:
        light(age % 400 < 200, age % 400 >= 200);
        break;
    default:
        light(false, false);
    }
}

/* ---- the bench: typed on the two pads inside of the case, this heats without the thermostat of the
 * program, so that the one of the hardware can be tried. It ends after ten minutes or with the button. */
static void listen(void) {
    static const char word[] = "THERMOSTAT";
    static uint8_t at;
    int c = hal_uart_get(BOARD_SERIAL);
    if (c < 0)
        return;
    at = (uint8_t)(c == word[at] ? at + 1 : c == word[0]);
    if (!word[at]) {
        at = 0;
        if (now_mode == HEATING) {
            testing = true;
            test_since = hal_millis();
        }
    }
}

int main(void) {
    hal_pin_write(BOARD_HEAT, false);
    hal_pin_mode(BOARD_HEAT, HAL_OUT);
    hal_pin_write(BOARD_HOLD, true);
    hal_pin_mode(BOARD_HOLD, HAL_OUT);
    hal_pin_mode(BOARD_RED, HAL_OUT);
    hal_pin_mode(BOARD_GREEN, HAL_OUT);
    hal_pin_mode(BOARD_PLUGGED, HAL_IN);
    hal_pin_mode(BOARD_SENSE, HAL_IN);
    hal_pin_mode(BOARD_CHARGING, HAL_IN_PULLUP);
    hal_pin_mode(BOARD_FULL, HAL_IN_PULLUP);
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    /* The device sleeps without a supply: the press that brings it there is the first one. */
    button_counts_start(&key);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_watchdog_start(500);
    hal_sleep_ms(2);
    enter(ASKED);

    uint32_t last = hal_millis();
    uint32_t held = 0;
    for (;;) {
        while (hal_millis() == last)
            hal_idle();
        last++;
        hal_watchdog_feed();
        uint32_t age = last - since;
        uint32_t before = held;
        held = button_held(&key);
        /* Let go in time: this was meant. */
        bool meant = !held && before >= HOLD_MS && before < SQUEEZED_MS;
        ripe = held >= HOLD_MS && held < SQUEEZED_MS;
        bool plugged = hal_pin_read(BOARD_PLUGGED);

        if (plugged && now_mode != CHARGING)
            enter(CHARGING);
        switch (now_mode) {
        case ASKED:
            /* Somebody pressed, or nobody did and this is the end of a disturbance. */
            if (meant) {
                measure();
                level = 0;
                loaded_mv = 0;
                judge_level();
                testing = false;
                enter(rest_mv < START_MV ? EMPTY : HEATING);
            } else if (held >= SQUEEZED_MS) {
                enter(LEAVING);
            } else if (!held && age > 30) {
                measure();
                level = 0;
                judge_level();
                enter(age > 60 ? SHOWING : LEAVING);
            }
            break;
        case SHOWING:
            if (held)
                enter(ASKED);
            else if (age > 2000)
                enter(LEAVING);
            break;
        case HEATING:
            heat(age % FRAME_MS);
            if (now_mode == HEATING && (meant || (testing && last - test_since > 600000)))
                enter(LEAVING);
            break;
        case CHARGING:
            if (!plugged)
                enter(LEAVING);
            break;
        case EMPTY:
        case BROKEN:
            if (age > 3000)
                enter(LEAVING);
            break;
        case LEAVING:
            /* Said what there was to say; the supply goes now, or as soon as the button is up. */
            if (age > 10)
                hal_pin_write(BOARD_HOLD, false);
            break;
        }
        if (now_mode != LEAVING && age % 500 == FRAME_MS - 1) {
            if (now_mode != HEATING)
                measure();
            report();
        }
        show_light(last - since);
        listen();
        speak();
    }
}
