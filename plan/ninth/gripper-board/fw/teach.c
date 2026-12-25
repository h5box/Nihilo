/* What the board has to know of the gripper it hangs on: where the fingers are open, where they touch, where the middle
 * of the wrist is. The fingers are moved by hand for it, with the servos free. It also gives a servo its number: every
 * new one has the number 1, and two with the same number talk at once. */
#include "gripper.h"
#include "hal.h"
#include "hal_store.h"
#include "sts_servo.h"

#define MAGIC 0x32505247u /* "GRP2" */
#define DEGREES(x) ((int32_t)((x) * 4096 / 360))

enum { LOOK_MS = 50, LOST_MS = 400, SETTLE_MS = 900 };

settings set;

static struct {
    uint32_t since, looked;
    uint32_t seen[SERVOS]; /* when it answered last */
    bool found[SERVOS];
    int32_t before[SERVOS]; /* position at the last look */
    int32_t turned[SERVOS]; /* sum of all movements: this one goes on where the servo jumps from 4095 to 0 */
    int32_t turned_at[2];   /* `turned` of the finger when open and closed were stored */
    uint8_t told;           /* what was said last about who is there; 0xff: nothing yet */
    uint8_t here;           /* open and closed stored in this session, bits as in settings.taught */
} teach;

static uint32_t sum_of(const settings *s) {
    const uint8_t *at = (const uint8_t *)s;
    uint32_t sum = 2166136261u; /* FNV-1a */
    for (size_t i = 0; i < offsetof(settings, sum); i++)
        sum = (sum ^ at[i]) * 16777619u;
    return sum;
}

void settings_load(void) {
    settings stored;
    if (hal_store_read(&stored, sizeof stored) == HAL_OK && stored.magic == MAGIC && stored.sum == sum_of(&stored))
        set = stored;
    else
        set = (settings){.magic = MAGIC, .middle = 2048, .length_mm = 60, .soft = 10, .hard = 14};
}

bool settings_ready(void) {
    return set.taught == 3;
}

bool settings_save(void) {
    set.sum = sum_of(&set);
    if (hal_store_write(&set, sizeof set) == HAL_OK)
        return true;
    say("error: the memory for settings does not take them\n");
    return false;
}

void teach_begin(void) {
    teach.since = teach.looked = hal_millis();
    for (int i = 0; i < SERVOS; i++) {
        teach.found[i] = false;
        teach.turned[i] = 0;
    }
    teach.told = 0xff;
    teach.here = 0;
}

bool teach_alone(void) {
    return teach.found[FINGER] && !teach.found[WRIST];
}

static void tell(void) {
    uint8_t who = (uint8_t)(teach.found[FINGER] | teach.found[WRIST] << 1);
    if (who == teach.told)
        return;
    teach.told = who;
    switch (who) {
    case 0:
        say("teach: no servo answers. Plug in one alone; two with the same number talk at once\n");
        break;
    case 1:
        say("teach: only number 1 answers. If this is the wrist servo, press LEFT or RIGHT, or type: number 2\n");
        break;
    case 2:
        say("teach: the wrist servo is there. Now plug in the finger servo as well\n");
        break;
    default:
        say("teach: both servos are there and free. Open the fingers by hand, press OPEN or type: teach open\n");
        say("teach: close them until they touch, press SOFT or type: teach closed\n");
        say("teach: put the wrist in its middle, press LEFT or type: teach middle\n");
    }
}

void teach_step(void) {
    uint32_t t = hal_millis();
    if (t - teach.looked < LOOK_MS)
        return;
    teach.looked = t;
    for (int i = 0; i < SERVOS; i++) {
        if (bus_ask(i, &servos[i])) {
            if (!teach.found[i]) {
                bus_limp(i);
                teach.before[i] = servos[i].position;
            }
            teach.found[i] = true;
            teach.seen[i] = t;
            int32_t step = servos[i].position - teach.before[i];
            teach.before[i] = servos[i].position;
            teach.turned[i] += step > 2048 ? step - 4096 : step < -2048 ? step + 4096 : step;
        } else if (t - teach.seen[i] > LOST_MS) {
            teach.found[i] = false;
        }
    }
    if (t - teach.since >= SETTLE_MS)
        tell();
}

static int32_t size_of(int32_t value) {
    return value < 0 ? -value : value;
}

/* Not within 6 degrees of the servo's zero: it cannot hold there, and the hard grip aims 4 degrees further than
 * `closed`. */
bool teach_can_hold(int32_t position) {
    return position >= DEGREES(6) && position <= 4095 - DEGREES(6);
}

void teach_store(teach_what what) {
    int which = what == TEACH_MIDDLE ? WRIST : FINGER;
    if (!teach.found[which]) {
        say(which == WRIST ? "error: the wrist servo does not answer\n" : "error: the finger servo does not answer\n");
        return;
    }
    int16_t position = (int16_t)servos[which].position;
    if (!teach_can_hold(position)) {
        say("error: here the servo has its zero, where it cannot hold; mount its horn half a turn further\n");
        return;
    }
    if (what == TEACH_MIDDLE) {
        set.middle = position;
        if (settings_save())
            say("ok: middle of the wrist stored\n");
        return;
    }
    uint8_t bit = what == TEACH_OPEN ? 1 : 2;
    if (what == TEACH_OPEN)
        set.open = position;
    else
        set.closed = position;
    set.taught |= bit;
    teach.here |= bit;
    teach.turned_at[what] = teach.turned[FINGER];
    if (set.taught == 3) {
        int32_t apart = set.open - set.closed;
        int32_t turned = teach.turned_at[TEACH_OPEN] - teach.turned_at[TEACH_CLOSED];
        bool across = teach.here == 3 && size_of(apart - turned) > 2048;
        if (across || size_of(apart) > 2048 || size_of(apart) < DEGREES(10)) {
            set.taught = teach.here = bit;
            say(size_of(apart) < DEGREES(10)
                    ? "error: open and closed are less than 10 degrees apart; teach both again\n"
                    : "error: the zero of the servo lies between open and closed; mount its horn half a turn "
                      "further\n");
            settings_save();
            return;
        }
    }
    if (settings_save()) {
        say(what == TEACH_OPEN ? "ok: open stored" : "ok: closed stored");
        say(set.taught == 3 ? "; the gripper is ready, finish with LEFT and RIGHT for 3 s or: teach end\n"
                            : "; the other one is still missing\n");
    }
}

void teach_number(uint8_t number) {
    int found = -1, count = 0;
    for (uint8_t i = 0; i <= 20; i++) {
        watchdog_kick();
        if (bus_ping(i)) {
            found = i;
            count++;
        }
    }
    if (count != 1) {
        say(count ? "error: more than one servo is plugged in\n"
                  : "error: no servo answers; two with the same number talk at once, plug in only one\n");
        return;
    }
    if (found != number) {
        const uint8_t open = 0, shut = 1;
        bus_tell((uint8_t)found, SERVO_REG_LOCK, &open, 1);
        bus_tell((uint8_t)found, SERVO_REG_ID, &number, 1); /* answers with the old number or the new one */
        bus_tell(number, SERVO_REG_LOCK, &shut, 1);
    }
    if (!bus_ping(number)) {
        say("error: the servo did not take its number\n");
        return;
    }
    say(number == SERVO_NUMBER(WRIST) ? "ok: this is the wrist servo now, number 2\n"
                                      : "ok: this is the finger servo now, number 1\n");
    teach.found[FINGER] = number == SERVO_NUMBER(FINGER);
    teach.found[WRIST] = number == SERVO_NUMBER(WRIST);
    teach.seen[FINGER] = teach.seen[WRIST] = hal_millis();
}
