/* Who may move when. The servos have no supply until somebody presses a button or sends a command, and lose it again
 * whenever something is wrong. The emergency stop does not depend on this file: its contact lies in the supply. */
#include "board.h"
#include "gripper.h"
#include "hal.h"
#include "sts_servo.h"

enum {
    WATCHDOG_MS = 250, /* storing the settings takes up to 55 ms */
    LOOK_MS = 10,      /* buttons and voltages */
    PRESS_LOOKS = 2,   /* a contact that says the same for 20 ms does not bounce */
    LOST_MS = 250,     /* so long without an answer: its cable is off */
    ANSWER_MS = 900,   /* for the servos to start after they got their supply */
    RAMP_MS = 60,      /* for the supply to rise, 0.9 V per ms */
    TEACH_HOLD_MS = 3000,
    INPUT_LOW_MV = 10500,
    INPUT_HIGH_MV = 13500, /* a servo of the 12 V kind bears 14 V */
    STOP_MV = 9000,        /* less behind the emergency stop: it is open */
    SERVO_LOW_MV = 8000,
    SHORT_MS =
        15, /* by then the servos have 9 V or more, or a wire touches another: the switch must not heat itself up */
    SHORT_MV = 5000,
    DIODE_MV = 350, /* lost in resistor and diode before the divider of the input */
    WARM_C = 60,
};

typedef enum { KEY_OPEN, KEY_SOFT, KEY_HARD, KEY_LEFT, KEY_RIGHT, KEYS } key;

supply_state supply;
int32_t input_mv, stop_mv, servo_mv;

static struct {
    uint8_t looks[KEYS]; /* how often in a row the contact said something else than `down` */
    bool down[KEYS];
    bool trusted[KEYS];  /* it has been seen up: one that is held or jammed from the start says nothing */
    uint32_t both_since; /* LEFT and RIGHT together */
    bool both, both_done;
} keys;

static uint32_t supply_since;
static uint32_t answered[SERVOS];
static bool heard[SERVOS], lost[SERVOS], faulty[SERVOS];
static bool needs_button; /* after an emergency stop: a person at the board, no program, starts again */
static bool stopped, good_input;
static uint8_t stop_looks, input_looks, low_looks;
static struct {
    action what;
    int32_t value;
} wanted[SERVOS]; /* what to do as soon as the servos are awake */
static uint32_t round_at;
static uint32_t
    untaught_at; /* the servos' lamps answer whoever wants something of a board that is not taught yet. Whatever
                    else is in the way is told by STOPPED: on for the stop, blinking without 12 V */
static bool untaught;
static bool broken_down; /* the servos' supply was gone at the last look; what took it is seen at this one */
static bool cut;         /* .. and at the last look there was none in front of the switch either */

void watchdog_kick(void) {
    hal_watchdog_feed();
}
bool stop_is_down(void) {
    return stopped;
}
bool input_is_good(void) {
    return good_input;
}
bool wants_button(void) {
    return needs_button;
}
bool is_lost(int which) {
    return lost[which];
}

void all_off(void) {
    hal_pin_write(BOARD_SERVO_ON, false);
    supply = SUPPLY_OFF;
    wanted[FINGER].what = wanted[WRIST].what = DO_NOTHING;
    grip_forget();
}

static void all_on(supply_state next) {
    grip_forget();
    for (int i = 0; i < SERVOS; i++)
        heard[i] = lost[i] = faulty[i] = false;
    low_looks = 0;
    broken_down = false;
    supply = next;
    supply_since = round_at = hal_millis();
    hal_pin_write(BOARD_SERVO_ON, true);
}

static void say_input(void) {
    if (input_mv > INPUT_HIGH_MV)
        say("error: the supply has more than 13.5 V; use an adapter of 12 V\n");
    else
        say("error: no 12 V supply; only the USB cable feeds the board\n");
}

bool ask_for(action what, int32_t value, bool from_button) {
    if (!good_input) {
        say_input();
        return false;
    }
    if (stopped) {
        say("error: the emergency stop is pressed or not connected\n");
        return false;
    }
    if (needs_button && !from_button) {
        say("error: after an emergency stop a button on the board must be pressed first\n");
        return false;
    }
    if (supply == SUPPLY_TEACHING) {
        say("error: first finish with: teach end\n");
        return false;
    }
    if (what != DO_TEACH && what != DO_NOTHING && !settings_ready()) {
        untaught = true;
        untaught_at = hal_millis();
        say("error: not taught yet; hold LEFT and RIGHT for 3 s or type: teach\n");
        return false;
    }
    untaught = false;
    needs_button = false;
    if (what == DO_TEACH) {
        all_off();
        all_on(SUPPLY_TEACHING);
        teach_begin();
    } else if (supply == SUPPLY_ON) {
        grip_do(what, value);
    } else {
        int which = what == DO_WRIST || what == DO_LEFT || what == DO_RIGHT ? WRIST : FINGER;
        wanted[which].what = what;
        wanted[which].value = value;
        if (supply == SUPPLY_OFF)
            all_on(SUPPLY_STARTING);
    }
    return true;
}

static void pressed(key which) {
    static const action what[KEYS] = {DO_OPEN, DO_SOFT, DO_HARD, DO_LEFT, DO_RIGHT};
    static const teach_what place[KEYS] = {TEACH_OPEN, TEACH_CLOSED, TEACH_CLOSED, TEACH_MIDDLE, TEACH_MIDDLE};
    if (supply != SUPPLY_TEACHING)
        ask_for(what[which], 0, true);
    else if (place[which] != TEACH_MIDDLE)
        teach_store(place[which]);
}

/* Ends every turn of the wrist, also one that waits for the servos to wake up: nothing moves after somebody has let go.
 */
static void stop_wrist(void) {
    wanted[WRIST].what = DO_NOTHING;
    if (supply == SUPPLY_ON)
        grip_stop_wrist();
}

static void released(key which) {
    if (which != KEY_LEFT && which != KEY_RIGHT)
        return;
    if (supply == SUPPLY_TEACHING) {
        if (keys.both_done || keys.both)
            return;
        if (teach_alone())
            teach_number(SERVO_NUMBER(WRIST));
        else
            teach_store(TEACH_MIDDLE);
    } else {
        stop_wrist();
    }
}

static void look_at_keys(void) {
    const hal_pin pins[KEYS] = {BOARD_KEY_OPEN, BOARD_KEY_SOFT, BOARD_KEY_HARD, BOARD_KEY_LEFT, BOARD_KEY_RIGHT};
    for (int i = 0; i < KEYS; i++) {
        bool now = !hal_pin_read(pins[i]);
        if (now == keys.down[i] && keys.trusted[i]) {
            keys.looks[i] = 0;
            continue;
        }
        if (!keys.trusted[i]) {
            keys.looks[i] = now ? 0 : keys.looks[i] + 1;
            keys.trusted[i] = keys.looks[i] >= PRESS_LOOKS;
            continue;
        }
        if (++keys.looks[i] < PRESS_LOOKS)
            continue;
        keys.looks[i] = 0;
        keys.down[i] = now;
        if (now)
            pressed((key)i);
        else
            released((key)i);
    }
    bool both = keys.down[KEY_LEFT] && keys.down[KEY_RIGHT];
    if (both && !keys.both) {
        keys.both_since = hal_millis();
        stop_wrist(); /* it is to be taught, not turned */
    }
    if (both && !keys.both_done && hal_millis() - keys.both_since >= TEACH_HOLD_MS) {
        keys.both_done = true;
        if (supply == SUPPLY_TEACHING) {
            all_off();
            say("teach: end\n");
        } else {
            ask_for(DO_TEACH, 0, true);
        }
    }
    keys.both = both;
    if (!keys.down[KEY_LEFT] && !keys.down[KEY_RIGHT])
        keys.both_done = false;
}

/* Three voltages through dividers; the converter gives 65535 for its supply. */
static void look_at_supplies(void) {
    static int32_t full;
    static uint8_t turns;
    if (turns++ % 100 == 0)
        full = (int32_t)hal_supply_mv(); /* once a second is enough: a regulator holds it */
    input_mv = (int32_t)hal_adc_read(BOARD_INPUT_VOLTS) * full / 65535 * 11 + DIODE_MV; /* 100k and 10k */
    stop_mv = (int32_t)hal_adc_read(BOARD_STOP_VOLTS) * full / 65535 * 1094 / 94;       /* 1M and 2 x 47k */
    servo_mv = (int32_t)hal_adc_read(BOARD_SERVO_VOLTS) * full / 65535 * 57 / 10;

    bool good = input_mv >= INPUT_LOW_MV && input_mv <= INPUT_HIGH_MV;
    input_looks = good == good_input ? 0 : input_looks + 1;
    if (input_looks >= 2) {
        good_input = good;
        input_looks = 0;
        if (good) {
            say("note: 12 V supply is there\n");
        } else {
            all_off();
            say_input();
        }
    }
    bool open = good_input && stop_mv < STOP_MV;
    stop_looks = open == stopped ? 0 : stop_looks + 1;
    if (good_input && stop_looks >= 2) {
        stopped = open;
        stop_looks = 0;
        needs_button = true;
        all_off();
        say(open ? "note: EMERGENCY STOP, servos have no supply\n"
                 : "note: emergency stop released; nothing moves until a button is pressed\n");
    }

    /* The servos' supply breaks down when they take too much, and just the same when the stop or the adapter takes it
     * away. The switch goes off at once, the reason is told one look later: the voltage in front of the switch is
     * measured through a filter of 1 ms and may still seem to be there. */
    if (broken_down) {
        broken_down = false;
        if (good && !open) {
            faulty[FINGER] = faulty[WRIST] = !cut;
            say(cut ? "error: the 12 V were gone for a moment; servos are off, look at the plug and the wires of the "
                      "stop\n"
                    : "error: too much current; servos are off, look for a short or a blocked servo\n");
        }
    }
    uint32_t with_supply = hal_millis() - supply_since;
    if (supply != SUPPLY_OFF && with_supply >= SHORT_MS) {
        low_looks = with_supply >= RAMP_MS && servo_mv < SERVO_LOW_MV ? low_looks + 1 : 0;
        if (low_looks >= 3 || servo_mv < SHORT_MV) {
            all_off();
            broken_down = true;
            cut = !good || open;
        }
    }
}

static void tell_lost(void) {
    all_off();
    if (lost[FINGER] && lost[WRIST])
        say("error: FINGER and WRIST servo do not answer: cable between board and first servo; servos are off\n");
    else if (lost[FINGER])
        say("error: FINGER servo does not answer: look at its cable; servos are off\n");
    else
        say("error: WRIST servo does not answer: look at its cable; servos are off\n");
}

static void tell_heat(int which) {
    static bool told[SERVOS];
    if (servos[which].celsius >= WARM_C && !told[which]) {
        told[which] = true;
        say(which == FINGER ? "note: FINGER servo is at " : "note: WRIST servo is at ");
        say_number(servos[which].celsius);
        say(" C; it goes off by itself at 70 C, put the thing down\n");
    } else if (servos[which].celsius < WARM_C - 5) {
        told[which] = false;
    }
}

static void tell_fault(int which) {
    uint8_t faults = servos[which].faults;
    all_off();
    faulty[which] = true;
    say(which == FINGER ? "error: FINGER servo reports" : "error: WRIST servo reports");
    say(faults & SERVO_FAULT_HOT ? " heat" : "");
    say(faults & SERVO_FAULT_OVERLOAD ? " overload" : "");
    say(faults & SERVO_FAULT_CURRENT ? " current" : "");
    say(faults & SERVO_FAULT_VOLTS ? " voltage" : "");
    say(faults & SERVO_FAULT_SENSOR ? " its sensor" : "");
    say("; servos are off\n");
}

static bool at_zero(bool held) {
    for (int i = 0; i < SERVOS; i++) {
        if (!grip_at_zero(i, held))
            continue;
        all_off();
        faulty[i] = true;
        say(i == FINGER ? "error: FINGER" : "error: WRIST");
        say(" servo stands at its zero, where it cannot hold; servos are off, turn it away from there by hand\n");
        return true;
    }
    return false;
}

static void ask_servos(void) {
    static uint8_t fault_rounds[SERVOS];
    uint32_t t = hal_millis();
    for (int i = 0; i < SERVOS; i++) {
        if (bus_ask(i, &servos[i])) {
            heard[i] = true;
            answered[i] = t;
            fault_rounds[i] = servos[i].faults ? fault_rounds[i] + 1 : 0;
        }
    }
    if (supply == SUPPLY_STARTING) {
        if (heard[FINGER] && heard[WRIST]) {
            if (at_zero(false))
                return;
            supply = SUPPLY_ON;
            grip_begin();
            for (int i = 0; i < SERVOS; i++)
                grip_do(wanted[i].what, wanted[i].value);
        } else if (t - supply_since >= ANSWER_MS) {
            lost[FINGER] = !heard[FINGER];
            lost[WRIST] = !heard[WRIST];
            tell_lost();
        }
        return;
    }
    if (t - answered[FINGER] >= LOST_MS || t - answered[WRIST] >= LOST_MS) {
        /* Both cables end at the same moment when the first one is pulled. */
        lost[FINGER] = t - answered[FINGER] >= LOST_MS - 100;
        lost[WRIST] = t - answered[WRIST] >= LOST_MS - 100;
        tell_lost();
        return;
    }
    for (int i = 0; i < SERVOS; i++) {
        tell_heat(i);
        if (fault_rounds[i] >= 3) {
            fault_rounds[i] = 0;
            tell_fault(i);
            return;
        }
    }
    if (!at_zero(true))
        grip_step();
}

static void lamps(void) {
    uint32_t t = hal_millis();
    bool fast = t / 100 & 1, slow = t / 500 & 1;
    if (untaught && t - untaught_at > 1500)
        untaught = false;
    bool teaching = supply == SUPPLY_TEACHING;
    hal_pin_write(BOARD_LAMP_ON, teaching ? fast : supply != SUPPLY_OFF || (good_input && !stopped && slow));
    hal_pin_write(BOARD_LAMP_STOP, stopped || (!good_input && slow));
    hal_pin_write(BOARD_LAMP_FINGER, lost[FINGER] || ((faulty[FINGER] || untaught || teaching) && fast));
    hal_pin_write(BOARD_LAMP_WRIST,
                  lost[WRIST] || ((faulty[WRIST] || untaught || (teaching && teach_alone())) && fast));
}

/* What happened before a computer could hear it. */
static void greet(bool hung) {
    static bool connected;
    bool now = text_connected();
    if (now && !connected) {
        say("gripper: nothing moves until a button is pressed or a command comes; type: help\n");
        if (hung)
            say("error: the program hung and was started again; servos are off\n");
        if (!good_input)
            say_input();
        else if (stopped)
            say("error: the emergency stop is pressed or not connected\n");
        else if (!settings_ready())
            say("note: not taught yet; hold LEFT and RIGHT for 3 s or type: teach\n");
    }
    connected = now;
}

int main(void) {
    hal_pin_write(BOARD_SERVO_ON, false);
    hal_pin_mode(BOARD_SERVO_ON, HAL_OUT);
    hal_watchdog_start(WATCHDOG_MS);
    const hal_pin buttons[KEYS] = {BOARD_KEY_OPEN, BOARD_KEY_SOFT, BOARD_KEY_HARD, BOARD_KEY_LEFT, BOARD_KEY_RIGHT};
    for (int i = 0; i < KEYS; i++)
        hal_pin_mode(buttons[i], HAL_IN_PULLUP);
    const hal_pin lights[4] = {BOARD_LAMP_ON, BOARD_LAMP_STOP, BOARD_LAMP_FINGER, BOARD_LAMP_WRIST};
    for (int i = 0; i < 4; i++)
        hal_pin_mode(lights[i], HAL_OUT);
    bus_init();
    text_init();
    settings_load();
    grip_forget();
    bool hung = hal_reset_reason() == HAL_RESET_WATCHDOG;
    uint32_t looked = hal_millis();
    for (;;) {
        hal_watchdog_feed();
        text_step();
        uint32_t t = hal_millis();
        if (t - looked >= LOOK_MS) {
            looked = t;
            look_at_supplies();
            look_at_keys();
            greet(hung);
            lamps();
        }
        if (supply == SUPPLY_TEACHING) {
            teach_step();
        } else if (supply != SUPPLY_OFF && t - supply_since >= RAMP_MS && t - round_at >= grip_round()) {
            round_at = t;
            ask_servos();
        }
        hal_idle();
    }
}
