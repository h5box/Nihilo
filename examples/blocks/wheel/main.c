/* Turns the wheel as fast as the bus says: a sum of what this speed takes, of the error and of its past. */
#include "as5600_drv.h"
#include "board.h"
#include "hal.h"
#include "hal_can.h"

#define ENCODER 0x36
#define TOLD 0x101
#define TELLS 0x102
#define STEP_MS 10
#define SILENCE_MS 100
#define TELL_MS 20
#define HERTZ 20000
/* Turns a minute. Below LEAST the pulses would be too short for the bridge. */
#define LEAST 45
#define MOST 160
/* The bridge takes 20 to 90 % of a period. */
#define SHORTEST 200
#define LONGEST 900
/* Thousandths of 24 V for a turn a minute: 1.126 V s in the motor. */
#define VOLTS_FOR(rpm) ((rpm) * 491 / 100)
/* So much more or less than what the motor makes itself is 1.2 A in its 7.7 ohm, which the input bears. */
#define FREE 400
#define STEPS 4096
/* Steps in STEP_MS to turns a minute, times 16. */
#define RPM16(steps) ((steps) * 16 * 60000 / STEP_MS / STEPS)

enum { LET_GO = 1, SHORTED = 2, BLIND = 4, BURNS = 8 };

typedef struct wheel {
    int asked;      /* turns a minute */
    uint32_t told;  /* when, ms */
    bool commanded; /* somebody has told it something within SILENCE_MS */
    bool stopped;   /* told to stop since the last fault */
    uint16_t place; /* steps */
    bool seen;      /* `place` holds a reading */
    int rpm16;      /* turns a minute times 16, the mean of some readings */
    int sum;        /* of the errors, thousandths times 64 */
    uint8_t faults;
} wheel;

static int within(int x, int low, int high) {
    return x < low ? low : x > high ? high : x;
}

static void put(int duty) {
    hal_pwm_set(BOARD_FORWARD, HERTZ, duty > 0 ? (uint32_t)duty : 0);
    hal_pwm_set(BOARD_BACKWARD, HERTZ, duty < 0 ? (uint32_t)-duty : 0);
}

static void listen(wheel *w, uint32_t now) {
    hal_can_frame f;
    while (hal_can_get(BOARD_NET, &f)) {
        if (f.length < 2)
            continue;
        int asked = (int16_t)(f.data[0] | f.data[1] << 8), size = asked < 0 ? -asked : asked;
        size = size == 0 ? 0 : within(size, LEAST, MOST);
        w->asked = asked < 0 ? -size : size;
        w->told = now;
        w->commanded = true;
        if (asked == 0)
            w->stopped = true;
    }
    if (now - w->told >= SILENCE_MS)
        w->commanded = false;
}

static void look(wheel *w) {
    uint16_t place = w->place;
    int magnet = as5600_check(BOARD_BUS, ENCODER);
    int e = magnet < 0 ? magnet : as5600_read(BOARD_BUS, ENCODER, &place);
    if (e < 0)
        hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    if (e < 0 || magnet == AS5600_NO_MAGNET) {
        w->faults |= BLIND;
        w->seen = false;
        return;
    }
    if (w->seen) {
        int steps = (place - w->place + STEPS / 2) & (STEPS - 1);
        w->rpm16 += (RPM16(steps - STEPS / 2) - w->rpm16) / 4;
    }
    w->place = place;
    w->seen = true;
}

/* Thousandths of the supply, positive forward. */
static int regulate(wheel *w) {
    if (w->asked == 0) {
        w->sum = 0;
        return 0;
    }
    int error = w->asked * 16 - w->rpm16, own = VOLTS_FOR(w->rpm16) / 16;
    int low = own - FREE, high = own + FREE;
    int wants = VOLTS_FOR(w->asked) + error / 8 + w->sum / 64, gives = within(wants, low, high);
    /* What cannot be given is not counted. */
    if (gives == wants)
        w->sum = within(w->sum + error, -64 * 200, 64 * 200);
    if (gives > -SHORTEST && gives < SHORTEST)
        return 0;
    return within(gives, -LONGEST, LONGEST);
}

static void tell(const wheel *w, bool awake, bool burns) {
    int rpm = w->rpm16 / 16;
    uint8_t bits = (uint8_t)(w->faults | (awake ? 0 : LET_GO) | (burns ? BURNS : 0));
    hal_can_frame f = {.id = TELLS, .fd = true, .fast = true, .length = 5};
    f.data[0] = bits;
    f.data[1] = (uint8_t)rpm;
    f.data[2] = (uint8_t)((unsigned)rpm >> 8);
    f.data[3] = (uint8_t)w->place;
    f.data[4] = (uint8_t)(w->place >> 8);
    /* Without room this one is lost: the next is newer. */
    (void)hal_can_send(BOARD_NET, &f);
}

int main(void) {
    wheel w = {0};
    bool awake = false;
    hal_init();
    hal_pin_mode(BOARD_AWAKE, HAL_OUT);
    hal_pin_mode(BOARD_READY, HAL_IN);
    hal_pin_mode(BOARD_BRAKING, HAL_IN);
    put(0);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(AS5600_START_MS + 5);
    while (hal_can_init(BOARD_NET, 1000000, 5000000) < 0)
        hal_sleep_ms(1);
    hal_can_accept(BOARD_NET, TOLD, 0x7FF, false);
    hal_watchdog_start(100);
    uint32_t next = hal_millis(), said = next;
    bool burnt = false;
    for (;;) {
        /* The brake burns for 80 us at a time: who only looks now and then does not see it. */
        while (hal_millis() - next < STEP_MS)
            burnt |= !hal_pin_read(BOARD_BRAKING);
        next += STEP_MS;
        hal_watchdog_feed();
        uint32_t now = hal_millis();
        listen(&w, now);
        look(&w);
        /* A whole step after it was woken up the bridge says whether it works. */
        if (awake && !hal_pin_read(BOARD_READY))
            w.faults |= SHORTED;
        if (w.faults && w.stopped && w.seen)
            w.faults = 0;
        if (w.faults)
            w.stopped = false;
        awake = w.commanded && !w.faults;
        if (!awake)
            w.sum = 0;
        put(awake ? regulate(&w) : 0);
        hal_pin_write(BOARD_AWAKE, awake);
        if (now - said >= TELL_MS) {
            said = now;
            tell(&w, awake, burnt);
            burnt = false;
        }
    }
}
