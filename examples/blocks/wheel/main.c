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
#define LEAST 55
#define MOST 160
/* The bridge takes 20 to 90 % of a period. */
#define SHORTEST 200
#define LONGEST 900
/* What the motor makes itself, mV: 1.126 V s. */
#define OWN_MV(rpm) ((rpm) * 118)
/* So much more or less than that is 1.5 A in its 7.7 ohm. The input bears 1.6 A. */
#define FREE_MV 11500
/* The converter has 65535 for the 3.3 V it is fed with; 100k and 10k. */
#define SUPPLY_MV(reading) ((int)((reading) * 3300u / 65535 * 11))
/* Below it nothing here works; it also keeps a division from 0. */
#define SUPPLY_LEAST_MV 8000
/* The brake holds it below 31.5 V. Beyond this nobody burns what the motor gives back, and the converter of 5 V bears
 * 38 V. */
#define SUPPLY_MOST_MV 34000
#define STEPS 4096
/* So many readings in a row have to be missing: one alone may be a spark. */
#define MISSES 3
/* Steps in STEP_MS to turns a minute, times 16. */
#define RPM16(steps) ((steps) * 16 * 60000 / STEP_MS / STEPS)
/* The motor makes 200 turns a minute without a load at 24 V. An encoder that tells of more does not tell of this wheel.
 */
#define BELIEVED 300

enum { LET_GO = 1, SHORTED = 2, BLIND = 4, BURNS = 8, LIFTED = 16 };

typedef struct wheel {
    int asked;      /* turns a minute */
    uint32_t told;  /* when, ms */
    bool commanded; /* somebody has told it something within SILENCE_MS */
    bool stopped;   /* told to stop, or told nothing any more, since the last fault */
    uint16_t place; /* steps */
    bool seen;      /* `place` holds a reading */
    int missed;     /* readings in a row */
    int rpm16;      /* turns a minute times 16, the mean of some readings */
    int sum;        /* of the errors, turns a minute times 16 */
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
    /* Whoever begins to command anew after a silence has the wheel tried anew. */
    if (now - w->told >= SILENCE_MS) {
        w->commanded = false;
        w->stopped = true;
    }
}

static void look(wheel *w) {
    uint16_t place = w->place;
    int magnet = as5600_check(BOARD_BUS, ENCODER);
    int e = magnet < 0 ? magnet : as5600_read(BOARD_BUS, ENCODER, &place);
    if (e < 0)
        hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int steps = ((place - w->place + STEPS / 2) & (STEPS - 1)) - STEPS / 2;
    bool wild = w->seen && (RPM16(steps) > BELIEVED * 16 || RPM16(steps) < -BELIEVED * 16);
    if (e < 0 || magnet == AS5600_NO_MAGNET || wild) {
        w->missed++;
        if (w->missed >= MISSES)
            w->faults |= BLIND;
        /* What is wild may be so once: the next is measured from there. */
        w->seen = wild;
        w->place = place;
        return;
    }
    if (w->seen)
        w->rpm16 += (RPM16(steps) - w->rpm16) / 4;
    w->place = place;
    w->seen = true;
    w->missed = 0;
}

/* Thousandths of the supply, positive forward. */
static int regulate(wheel *w) {
    if (w->asked == 0) {
        w->sum = 0;
        return 0;
    }
    int supply = SUPPLY_MV(hal_adc_read(BOARD_SUPPLY));
    supply = supply < SUPPLY_LEAST_MV ? SUPPLY_LEAST_MV : supply;
    int error = w->asked * 16 - w->rpm16, own = OWN_MV(w->rpm16) / 16;
    int most = supply / 1000 * LONGEST;
    int low = own - FREE_MV, high = own + FREE_MV;
    int wants = OWN_MV(w->asked) + error * 4 + w->sum / 2;
    int gives = within(within(wants, low, high), -most, most);
    /* What cannot be given is not counted. */
    if (gives == wants)
        w->sum = within(w->sum + error, -10000, 10000);
    int duty = gives * 100 / (supply / 10);
    return duty > -SHORTEST && duty < SHORTEST ? 0 : duty;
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
        while (hal_millis() - next < STEP_MS) {
            burnt |= !hal_pin_read(BOARD_BRAKING);
            /* What the motor gives back lifts it by some volts in a millisecond. */
            if (awake && SUPPLY_MV(hal_adc_read(BOARD_SUPPLY)) > SUPPLY_MOST_MV) {
                hal_pin_write(BOARD_AWAKE, false);
                put(0);
                awake = false;
                w.faults |= LIFTED;
            }
        }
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
