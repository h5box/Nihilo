/* Calls when the door of a freezer stays open for more than a minute, until it is closed.
 *
 * It sleeps nearly always: with the door closed it looks for the magnet about once a second and at
 * the cells about once a minute, with the door open four times a second. */
#include "board.h"
#include "hal.h"
#include "slowclock.h"

/* The oscillator that measures it is up to 2.2 % off: at least 60.6 s. */
#define PATIENCE_US 62000000
/* After new cells the device tells every movement of the door, so that whoever mounts it hears
 * whether the magnet sits right. */
#define MOUNTING_US 300000000

/* The sounder is loudest at 4 kHz; the second tone makes the call easier to tell from machines. */
#define LOW_HZ 4000
#define HIGH_HZ 4150
/* Pulses this short leave a sixth of the sound pressure, 16 dB less: sin(0.05 pi). */
#define LOUD 500
#define SOFT 50

#define BEEPS 4
#define BEEP_MS 200
#define REST_MS 100
/* Pauses between the groups in ticks of about a second, of which the first has passed during the
 * beeps. The first 40 groups last 3 to 4 minutes. */
#define BUSY_GROUPS 40
#define BUSY_PAUSE 5
#define LONG_PAUSE 14

/* 1.2 V for each of the three cells, without load. The reference is up to 2.5 % off: 3.51 to
 * 3.69 V. HANDOVER.md says how long an alkaline cell still lasts from there. */
#define LOW_MV 3600
#define LOW_LOOKS 3
#define TICKS_BETWEEN_LOOKS 60

/* The pull-up of the sensor has its voltage from here on until doze(). */
static bool door_closed(void) {
    hal_pin_write(BOARD_ASK, true);
    hal_delay_us(5); /* 10 kohm into some 40 pF, twelve times over */
    return !hal_pin_read(BOARD_DOOR);
}

static void doze(void) {
    hal_pin_write(BOARD_ASK, false);
    slowclock_doze();
    hal_watchdog_feed();
}

/* Sleeps until the door is closed, or open, at most for so long. Returns the time that passed. */
static uint32_t doze_until(bool closed, uint32_t most_us) {
    slowclock_set(SLOWCLOCK_QUARTER);
    /* measuring has taken one of them, or almost two */
    uint32_t tick = slowclock_measure_quarter(), passed = tick;
    while (passed < most_us && door_closed() != closed) {
        doze();
        passed += tick;
    }
    return passed;
}

static void quiet(void) {
    hal_pwm_set(BOARD_TONE, 0, 0);
    hal_pin_write(BOARD_HORN_OFF, true);
}

/* True if the door was closed meanwhile; then it is quiet at once. */
static bool sound(uint32_t ms, uint32_t duty, bool heeds_door) {
    hal_pin_write(BOARD_HORN_OFF, false);
    uint32_t begin = hal_millis(), gone = 0, hertz = 0;
    bool closed = false;
    while (!closed && gone < ms) {
        uint32_t now = gone / (BEEP_MS / 2) % 2 ? HIGH_HZ : LOW_HZ;
        if (now != hertz)
            hal_pwm_set(BOARD_TONE, hertz = now, duty);
        hal_sleep_ms(10); /* the sensor itself looks only 20 times a second */
        closed = heeds_door && door_closed();
        gone = hal_millis() - begin;
    }
    quiet();
    hal_watchdog_feed();
    return closed;
}

static void ticks(int n) {
    while (n--) {
        sound(20, SOFT, false);
        hal_sleep_ms(150);
    }
}

/* One group; true if the door was closed meanwhile. */
static bool beeps(void) {
    for (int i = 0; i < BEEPS; i++) {
        if (sound(BEEP_MS, LOUD, true))
            return true;
        hal_sleep_ms(REST_MS);
        if (door_closed())
            return true;
    }
    return false;
}

/* Returns when the door is closed, and not before. */
static void call(void) {
    slowclock_set(SLOWCLOCK_SECOND);
    unsigned group = 0;
    while (!beeps()) {
        unsigned pause = LONG_PAUSE;
        if (group < BUSY_GROUPS) {
            group++;
            pause = BUSY_PAUSE;
        }
        while (pause--) {
            doze();
            if (door_closed())
                return;
        }
    }
}

/* Three looks in a row, so that no single dip starts it. */
static bool cells_low(void) {
    static uint8_t looks;
    uint32_t mv = hal_supply_mv();
    slowclock_converter_off();
    if (mv >= LOW_MV)
        looks = 0;
    else if (looks < LOW_LOOKS)
        looks++;
    return looks == LOW_LOOKS;
}

/* Returns when the door is open. */
static void rest(void) {
    static uint8_t ticks_left = TICKS_BETWEEN_LOOKS;
    slowclock_set(SLOWCLOCK_SECOND);
    while (door_closed()) {
        if (--ticks_left == 0) {
            ticks_left = TICKS_BETWEEN_LOOKS;
            if (cells_low())
                sound(30, SOFT, false);
        }
        doze();
    }
}

static void start_pins(void) {
    static const hal_pin all[] = {HAL_PA1, HAL_PA2, HAL_PC0, HAL_PC1, HAL_PC2, HAL_PC3, HAL_PC4, HAL_PC5,
                                  HAL_PC6, HAL_PC7, HAL_PD0, HAL_PD2, HAL_PD3, HAL_PD4, HAL_PD5, HAL_PD6};
    quiet();
    hal_pin_mode(BOARD_HORN_OFF, HAL_OUT);
    hal_pin_write(BOARD_ASK, false);
    hal_pin_mode(BOARD_ASK, HAL_OUT);
    hal_pin_mode(BOARD_DOOR, HAL_IN);
    /* An input that hangs in the air takes current in standby. */
    for (unsigned i = 0; i < sizeof all / sizeof all[0]; i++)
        if (all[i] != BOARD_HORN_OFF && all[i] != BOARD_ASK && all[i] != BOARD_DOOR && all[i] != BOARD_TONE.pin)
            hal_pin_mode(all[i], HAL_IN_PULLDOWN);
}

int main(void) {
    start_pins();
    hal_watchdog_start(6900);
    slowclock_start();

    /* What is left of the time for mounting. None after the watchdog has bitten in the night. */
    uint32_t mounting = hal_reset_reason() == HAL_RESET_WATCHDOG ? 0 : MOUNTING_US;
    /* While somebody still closes the case far from its magnet there is nothing to call for. */
    bool seen_closed = mounting == 0;
    if (mounting)
        sound(300, LOUD, false);

    for (;;) {
        if (mounting && door_closed()) {
            seen_closed = true;
            uint32_t passed = doze_until(false, mounting);
            mounting -= passed < mounting ? passed : mounting;
        }
        if (!mounting)
            rest();
        else if (seen_closed)
            ticks(2);

        uint32_t passed = doze_until(true, seen_closed || !mounting ? PATIENCE_US : mounting);
        mounting -= passed < mounting ? passed : mounting;
        if (!door_closed())
            call();
        else if (mounting)
            ticks(1);
        seen_closed = true;
    }
}
