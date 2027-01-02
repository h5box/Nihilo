/* The program of the handle: a button, five lights, three cells, a charger, and a motor board that does what it is
 * told.
 *
 * - Off, a press: on, at the level used last. A press within 3 s of the one before: the next level. A later one: off.
 *   Held for more than 0.4 s: turbo until it is let go, then what was before.
 * - It looks at the cells every 250 ms. One of them below 3.0 V under load for a second: one level less, and the lowest
 *   light blinks. At the lowest level it stops. So the fan grows weak before it goes out, and the monitor, which would
 *   cut it off at 2.8 V, never has to.
 * - The plug ends a run, and the button does nothing while it is in. When it is pulled the fan stays off until somebody
 *   presses.
 * - It charges with what the port says that it can give, between 0 and 45 C. Too cold, too warm or something wrong: all
 *   lights blink three times, every 10 s as long as the plug is in, and between that they show how full the pack is.
 * - Off it sleeps, monitor and motor board have no supply, and the button or the plug wakes it.
 *
 * What must not wait for a program is done without one: the monitor opens the switch at too much current, in a short
 * circuit and with an empty cell, and takes the charger away from a full one.
 */
#include "board.h"
#include "button.h"
#include "hal.h"
#include "hal_sleep.h"
#include "lights.h"
#include "link.h"
#include "pack.h"

enum {
    LEVELS = 4,
    TURBO = 5,
    TURBO_RPM = 30000, /* more than the pack has volts for: as fast as it can */
    SOON_MS = 3000,
    HELD_MS = 400,
    SHOW_MS = 3000,
    COAST_MS = 1500, /* the pack stays connected while the fan runs down, and takes what a motor gives back */
    SLOW_RPM = 500,
    DEAF_MS = 500,    /* the motor board speaks every 50 ms */
    AWAKE_MS = 1000,  /* and has so long for its first word */
    STANDS_MS = 2000, /* a motor without a sensor may need several tries; then it is no longer starting */

    LOOK_MS = 235, /* the monitor is through once in 250 by its own clock: so long after a look it is asked again */
    ASK_MS = 10,
    LATE_MS = 400,    /* then it is looked at all the same: nothing may hang on its word alone */
    EMPTY_MV = 3000,  /* of a cell, under load */
    EMPTY_LOOKS = 4,  /* a second */
    WARN_MV = 3250,   /* at rest: a fifth is left */
    BEGIN_MV = 3100,  /* at rest: less is not worth beginning */
    HEAVY_MA = 13000, /* 12 A are what it bears for good; one more, so that nobody steps down at 12.0 */
    HEAVY_LOOKS = 20, /* 5 s */
    COUNTS_MA = 1000, /* the motor board counts an ampere or more */
    BLIND_MA = 500,   /* and at the shunt is less than half of one */
    BLIND_LOOKS = 4,  /* a second: a drop of solder bridges the shunt, and nobody would notice a short circuit */
    /* So much more out of the pack than the motor board says that it takes: a lower transistor of its bridge leaks, 4 A
     * or more with 1 ohm left. A sound one may say 1.6 A too little at 18 A: 5 % of its reckoning, 0.1 A that it does
     * not count, 3 % of our shunt and monitor. */
    STRAY_MA = 3000,
    /* A second. The monitor tells the mean of 250 ms that ended up to 250 ms ago, the motor board tells what is now:
     * when turbo ends a sound one is apart from the pack for two looks or three. */
    STRAY_LOOKS = 4,

    PLUG_MS = 100,       /* a plug that goes in or out scratches */
    AGAIN_MS = 10000,    /* so often it tells again why it does not charge */
    DEAD_MV = 2000,      /* a cell that was so empty is never charged again: copper may have grown through it */
    TOP_MV = 4200,       /* of the highest cell: enough, whatever the charger thinks */
    ENDS_MA = 150,       /* the charger itself ends 30 s after the current has sunk below 200 mA */
    ENDS_MV = 12350,     /* of the pack, for a small port never gives more than ENDS_MA */
    ENDS_LOOKS = 8,      /* 2 s */
    TOP_UP_MV = 4050,    /* of the lowest cell: charged again when it has sunk so far */
    BALANCE_MV = 3900,   /* below it the curve is too flat to tell who has more */
    SMALL_PORT_MA = 220, /* 5 V x 0.5 A make no more in the pack: something is broken */
    NOTHING_MA = 20,
    ODD_LOOKS = 40, /* 10 s */

    SETTLE_MS = 30,     /* so long it stays awake after something has moved at the button */
    WATCHDOG_MS = 2500, /* of its oscillator at the fastest: 2.9 s as a rule, and 3.8 s at the slowest */
    ASLEEP_MS = 6900,   /* it counts on while the chip sleeps */
    NAP_MS = 6000,
};

static const uint16_t speed[TURBO + 1] = {0, 8000, 12000, 16000, 20000, TURBO_RPM};

typedef enum { OFF, RUNS, SHOWS, CHARGES } mode;
static mode now_mode;
static uint32_t since;     /* when it began */
static uint32_t looked_at; /* at the pack */
static uint32_t asked_at;  /* whether it has new numbers */

static uint8_t level = 1; /* the one used last: the chip remembers it while it sleeps */
static uint8_t bearable;  /* the highest one that the pack still bears in this run */
static bool turbo, weak;
static bool connected;     /* the motor board has its supply */
static uint32_t turned_at; /* when the fan was last seen turning, or began to */
static uint8_t empty_looks, heavy_looks, blind_looks, stray_looks;
static bool told;   /* what is wrong, in the three seconds behind a run */
static bool wanted; /* somebody has pressed while the wires of the pack were still being tested */

static button_state key;
static bool holds;        /* a press that counts lasts */
static bool switched_on;  /* and it is the one that has switched on */
static uint32_t began_at; /* when it began */
static uint32_t press_at; /* when the last short one did */

static bool plug_was;
static uint32_t plug_since;

static bool charging, full, refused;
static uint8_t port; /* 0, 1, 2: 0.5, 1.5 and 3 A */
static uint8_t end_looks, odd_looks;
static uint32_t alarm_at;

static bool passed(uint32_t from, uint32_t ms) {
    return hal_millis() - from >= ms;
}

static void enter(mode next) {
    now_mode = next;
    since = hal_millis();
}

/* Whether the plug is in, or out, and has been for long enough. */
static bool plug_is(bool in) {
    bool now = hal_pin_read(BOARD_PLUGGED);
    if (now != plug_was) {
        plug_was = now;
        plug_since = hal_millis();
    }
    return now == in && passed(plug_since, PLUG_MS);
}

/* True once for every new set of numbers. */
static bool time_to_look(void) {
    if (!passed(looked_at, pack.known ? LOOK_MS : 0) || !passed(asked_at, ASK_MS))
        return false;
    asked_at = hal_millis();
    if (!pack_has_news() && !passed(looked_at, LATE_MS))
        return false;
    looked_at = hal_millis();
    return true;
}

/* ---- the fan */

static void disconnect(void) {
    connected = false;
    link_close();
    pack_connect(false, false);
}

/* Tells the fan to stop, and lets go of it when it stands or has had its time. */
static void run_down(void) {
    if (!connected)
        return;
    link_work(0);
    bool stands = drive.any && drive.rpm < SLOW_RPM && passed(since, 2 * DEAF_MS / 5);
    if (stands || passed(since, COAST_MS))
        disconnect();
}

/* The lights say how full the pack is, after an alarm if something is wrong. */
static void stop(bool alarm) {
    turbo = holds = wanted = false;
    told = alarm;
    if (alarm)
        lights_alarm();
    enter(SHOWS);
}

static uint8_t runs_at(void) {
    uint8_t asked = turbo ? TURBO : level;
    return asked < bearable ? asked : bearable;
}

/* Shows how full the pack is, and tests its wires meanwhile: when it has just been soldered on, and before a run if
 * they were wrong the last time. */
static void look_at_pack(void) {
    stop(pack_wake() != PACK_GOOD);
    pack_test_begin();
}

static void start(void) {
    if (!pack_is_sound()) {
        if (now_mode == OFF || told)
            look_at_pack();
        wanted = true;
        return;
    }
    if (pack.known && pack_rest() < BEGIN_MV) {
        stop(false);
        return;
    }
    holds = switched_on = true;
    began_at = hal_millis();
    turbo = weak = false;
    bearable = TURBO;
    empty_looks = heavy_looks = blind_looks = stray_looks = 0;
    lights_show(level, 0);
    lights_work();
    enter(RUNS);
    turned_at = since;
    if (connected)
        return;
    if (pack_wake() != PACK_GOOD || !pack_may_connect() || !pack_connect(true, false)) {
        stop(true);
        return;
    }
    connected = true;
    looked_at = turned_at = hal_millis();
    link_open();
}

/* A press counts when it ends: nobody knows before whether it becomes turbo. Only from off the fan starts at once. */
static void obey(void) {
    if (button_pressed(&key)) {
        holds = true;
        began_at = hal_millis();
    }
    if (!holds)
        return;
    uint32_t held = button_held(&key);
    if (held) {
        turbo = held > HELD_MS;
        return;
    }
    holds = false;
    bool was_turbo = turbo, was_off = switched_on, soon = began_at - press_at < SOON_MS;
    turbo = switched_on = false;
    if (was_turbo) {
        if (was_off)
            stop(false);
        return;
    }
    press_at = began_at;
    if (was_off)
        return;
    if (soon)
        level = level >= LEVELS || level >= bearable ? 1 : level + 1;
    else
        stop(false);
}

/* One level less than now, and stop at the lowest. */
static void slower(void) {
    uint8_t at = runs_at();
    empty_looks = heavy_looks = 0;
    if (at > 1)
        bearable = at - 1;
    else
        stop(false);
}

static void look_while_running(void) {
    pack_trouble trouble = pack_look();
    if (trouble != PACK_GOOD) {
        weak = weak || trouble == PACK_EMPTY;
        stop(trouble != PACK_EMPTY);
        disconnect();
        return;
    }
    if (!pack.known)
        return;
    if (!pack_may_run(true)) {
        stop(true);
        return;
    }
    uint16_t rest = pack_rest();
    weak = weak || rest < WARN_MV;
    if (rest < BEGIN_MV && !passed(since, 3 * LOOK_MS)) {
        stop(false);
        return;
    }
    empty_looks = pack.low < EMPTY_MV ? empty_looks + 1 : 0;
    heavy_looks = pack.gives_ma > HEAVY_MA ? heavy_looks + 1 : 0;
    blind_looks = drive.takes_ma >= COUNTS_MA && pack.gives_ma < BLIND_MA ? blind_looks + 1 : 0;
    stray_looks = drive.any && pack.gives_ma > drive.takes_ma + STRAY_MA ? stray_looks + 1 : 0;
    if (stray_looks >= STRAY_LOOKS) {
        stop(true);
        disconnect();
        return;
    }
    if (blind_looks >= BLIND_LOOKS) {
        stop(true);
        return;
    }
    if (empty_looks >= EMPTY_LOOKS || heavy_looks >= HEAVY_LOOKS)
        slower();
}

static void begin_charge(void);

static void run(void) {
    if (plug_is(true)) {
        begin_charge();
        return;
    }
    obey();
    if (now_mode == RUNS && time_to_look())
        look_while_running();
    if (now_mode != RUNS)
        return;
    uint8_t at = runs_at();
    lights_show(at, weak);
    link_work(speed[at]);
    if (drive.any && drive.rpm >= SLOW_RPM)
        turned_at = hal_millis();
    if (passed(turned_at, STANDS_MS) || (drive.any ? passed(drive.heard_at, DEAF_MS) : passed(since, AWAKE_MS)))
        stop(true);
    else if (drive.error == DRIVE_TOO_FEW_VOLTS)
        weak = true, stop(false);
    else if (drive.error)
        stop(true);
}

static void look_at_wires(void) {
    pack_trouble trouble = pack_look();
    if (trouble == PACK_OPENED)
        return; /* that has been told */
    bool measured = trouble == PACK_GOOD || trouble == PACK_EMPTY;
    if (measured && pack_test() != PACK_LOOSE)
        return;
    wanted = false;
    if (!told)
        lights_alarm();
    told = true;
}

static void show(void) {
    run_down();
    if (!connected && drive.any)
        link_listen();
    if (time_to_look())
        look_at_wires();
    weak = weak || (pack.known && pack_rest() < WARN_MV);
    lights_show(weak || !pack.known ? 0 : pack_fifths(), weak);
    if (plug_is(true))
        begin_charge();
    else if (button_pressed(&key) || (wanted && pack_is_sound()))
        start();
    else if (passed(since, SHOW_MS) && !lights_alarming()) {
        /* A motor board that still speaks has a supply: a transistor no longer opens, and empties the pack within days.
         * Nobody here can stop that, so it is said. */
        if (!told && !connected && drive.any && !passed(drive.heard_at, DEAF_MS))
            stop(true);
        else
            enter(OFF);
    }
}

/* ---- the charger */

/* The port pulls one of its two wires up: 0.41, 0.92 or 1.68 V stand at 5.1 kohm. Half of that comes here, so the
 * borders of the Type-C specification, 0.66 and 1.23 V, are 0.33 and 0.615 V of 3.3 V. */
static uint8_t port_says(void) {
    uint32_t sum = 0;
    for (int i = 0; i < 8; i++)
        sum += hal_adc_read(BOARD_OFFER);
    return sum > 8 * 12213u ? 2 : sum > 8 * 6554u ? 1 : 0;
}

/* The two pins that raise the current of the charger let go of it. While the chip sleeps their inputs have to be off:
 * the charger may hold them at any voltage. */
static void charger_rests(void) {
    hal_pin_mode(BOARD_MORE, HAL_ANALOG);
    hal_pin_mode(BOARD_MOST, HAL_ANALOG);
}

static void pull(hal_pin pin, bool down) {
    hal_pin_write(pin, !down);
    hal_pin_mode(pin, HAL_OUT_OPEN_DRAIN);
}

/* Less at once, more when it has said so twice. */
static void take_what_it_gives(void) {
    static uint8_t said;
    uint8_t now = port_says();
    if (now < port || now == said)
        port = now;
    said = now;
    pull(BOARD_MORE, port >= 1);
    pull(BOARD_MOST, port >= 2);
}

static void let_charge(bool on) {
    if (on == charging)
        return;
    end_looks = odd_looks = 0;
    charging = pack_connect(false, on) && on;
}

static void begin_charge(void) {
    turbo = holds = weak = wanted = false;
    charging = full = refused = false;
    port = 0;
    alarm_at = hal_millis() - AGAIN_MS;
    enter(CHARGES);
    if (!connected && pack_wake() != PACK_GOOD)
        refused = true;
    pack_test_begin();
    looked_at = hal_millis();
}

static void look_while_charging(void) {
    take_what_it_gives();
    pack_trouble trouble = pack_look();
    if (trouble == PACK_EMPTY)
        trouble = PACK_GOOD; /* that is what it is here for */
    if (trouble == PACK_GOOD && !pack.known)
        return;
    pack_wires wires = pack_test();
    if (trouble == PACK_GOOD && wires == PACK_TESTS)
        return;
    if (trouble != PACK_GOOD || wires == PACK_LOOSE || pack.low < DEAD_MV)
        refused = true;
    int32_t gets_ma = -pack.gives_ma;
    if (charging) {
        end_looks = gets_ma < ENDS_MA && pack.sum >= ENDS_MV ? end_looks + 1 : 0;
        full = end_looks >= ENDS_LOOKS || pack.high >= TOP_MV;
        bool odd = gets_ma < NOTHING_MA ? pack.sum < ENDS_MV : !port && gets_ma > SMALL_PORT_MA;
        odd_looks = odd ? odd_looks + 1 : 0;
        refused = refused || odd_looks >= ODD_LOOKS;
    }
    if (full && pack.low < TOP_UP_MV && pack_is_even())
        full = false;
    bool right = pack.known && pack_may_charge(charging);
    let_charge(right && !refused && !full);
    pack_balance(right && !refused && pack.low >= BALANCE_MV);
    if ((refused || !right) && passed(alarm_at, AGAIN_MS)) {
        alarm_at = hal_millis();
        lights_alarm();
    }
}

static void charge(void) {
    (void)button_pressed(&key); /* it counts for nothing here */
    if (plug_is(false)) {
        let_charge(false);
        charger_rests();
        stop(false);
        return;
    }
    run_down();
    if (!connected && time_to_look())
        look_while_charging();
    uint8_t fifths = pack.known ? pack_fifths() : 0;
    if (charging)
        lights_show(fifths - 1, fifths);
    else
        lights_show(full ? 5 : fifths, 0);
}

/* ---- off */

/* Returns when the button has been pressed or the plug is in. */
static void sleep(void) {
    if (connected)
        disconnect();
    pack_sleep();
    charger_rests();
    lights_show(0, 0);
    lights_work();
    hal_watchdog_start(ASLEEP_MS);
    uint32_t awake_since = hal_millis();
    while (now_mode == OFF) {
        hal_watchdog_feed();
        if (!passed(awake_since, SETTLE_MS) || hal_pin_read(BOARD_PLUGGED))
            hal_sleep_ms(1);
        else if (hal_sleep_deep(NAP_MS) < NAP_MS)
            awake_since = hal_millis();
        if (button_pressed(&key))
            start();
        else if (plug_is(true))
            begin_charge();
    }
    hal_watchdog_start(WATCHDOG_MS);
}

int main(void) {
    lights_init();
    link_close();
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    hal_pin_mode(BOARD_PLUGGED, HAL_IN);
    hal_pin_mode(BOARD_TRY, HAL_ANALOG);
    charger_rests();
    hal_pin_wakes(BOARD_KEY, true);
    hal_pin_wakes(BOARD_PLUGGED, true);
    hal_watchdog_start(WATCHDOG_MS);

    /* The pack has just been soldered on: whoever did it sees at once whether its wires are right. Or the watchdog has
     * ended a run: then the monitor still feeds the motor board, and waking it opens the switch. */
    look_at_pack();
    for (;;) {
        hal_watchdog_feed();
        switch (now_mode) {
        case RUNS:
            run();
            break;
        case SHOWS:
            show();
            break;
        case CHARGES:
            charge();
            break;
        case OFF:
            sleep();
            break;
        }
        lights_work();
        hal_sleep_ms(1);
    }
}
