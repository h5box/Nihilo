/* The belly board of the duck: it stands between the computer and fourteen servos, and nobody there may notice.
 *
 * The computer speaks to one bus. Here are three, one for each leg and one for the neck, each with a breaker of its
 * own, so that a leg whose cable is rubbed through takes nobody along. What the computer sends is shared out, what the
 * servos answer goes back to it as it comes. Only three things are kept back: goals while the duck is limp, goals while
 * it takes up its pose again, and what goes to a leg that has no supply. The word to let go never is. */
#include "board.h"
#include "hal.h"

#include "answer.h"
#include "attitude.h"
#include "buzzer.h"
#include "check.h"
#include "hal_store.h"
#include "lsm6dsv_drv.h"
#include "sts_servo.h"

#define SERVOS 14
enum { LEFT, RIGHT, NECK, LIMBS };

/* What a limb is doing. CUT: no supply. WAKING: its servos start. LOOSE: they move freely. EASING: on the way, with
 * little force, from where it is to where the computer wants it. FIRM: the computer has it. */
enum { CUT, WAKING, LOOSE, EASING, FIRM };

#define MS_DEBOUNCE 20
#define MS_HELD 3000      /* so long means: switch off */
#define MS_FAREWELL 10000 /* that the computer gets to put its files in order */
#define MS_OBEY 55        /* after that a limb that is not proved to be limp loses its supply */
#define MS_TRIPPED                                                                                                     \
    10 /* so long without volts behind its breaker, and a limb is given up: a short circuit, or blocked servos */
#define MV_DEAD 6000 /* servos work from 6 V on */
#define MS_RISES                                                                                                       \
    25 /* its breaker lifts a sound limb by 0.43 V a millisecond (4.7 nF), the slowest that is sold by 0.16: from here \
          on one that has not got 0.1 V for each is taken for shorted. The breaker turns the short circuit into heat   \
          for as long as somebody lets it try */
#define MA_ALL                                                                                                         \
    12000 /* three limbs together. With the 9 % by which their breakers may be wrong and 1.2 A for the computer        \
           * that is less than the 15 A at which the pack opens */
#define HOT                                                                                                            \
    9.0f /* A2: 3 A for good, the mean of 10 s. The transistor behind a breaker is a small one: at the 4 A that its    \
          * breaker allows it would get to 150 degrees C within a minute (AO3407A: 68 mohm warm, 125 K/W at most) */
#define EASY_DPS 45 /* the fastest on the way to a pose, degrees a second */
#define EASY_FORCE                                                                                                     \
    400 /* and the share of force for it, 0.1 %: five blocked servos then take 2.4 A, less than their breaker lets     \
           through */
#define MV_LOW 10350 /* a fifth is left */
#define MV_FINE 10700
#define MV_EMPTY 9600 /* the pack opens at some 8.3 V */
#define MV_SAGS 8800

typedef struct {
    hal_uart port;
    hal_pin on;
    hal_adc volts, amps;  /* behind its breaker; the measuring output of the breaker */
    uint8_t first, count; /* its servos, from 0 */
    uint8_t mode;
    uint8_t trips;
    bool own;         /* the answer awaited is for this program */
    bool asked_loose; /* told to be limp, for this press */
    bool proved;      /* limp, and every servo has said so */
    bool cut_by_button;
    uint8_t at, n;   /* registers that were asked for */
    uint8_t awaited; /* answers still to come */
    uint8_t poll;
    uint8_t deaf;      /* questions in a row that nobody has answered */
    uint16_t echo;     /* bytes on their way out: on one wire they come back */
    uint32_t silent;   /* us, when the last of them is out */
    uint32_t patience; /* us, after that */
    uint32_t since;    /* ms, since when it is in this mode */
    uint32_t pause;    /* ms, before a cut limb is tried again */
    uint32_t polled, bad, near;
    uint32_t mv, ma;
    float warms;     /* A2, the mean of the last 10 s: what warms its transistor */
    uint32_t easing; /* ms */
    servo_reader in;
} limb;

static limb limbs[LIMBS];
static servo_reader host;
static uint32_t host_at; /* ms, of its last packet with goals */

/* One for every servo */
static struct {
    int16_t goal, from, here;
    uint32_t seen;   /* ms, of `here`; 0: never since its supply came */
    uint16_t kept;   /* which of the next 16 the computer has written */
    uint8_t ram[16]; /* registers 40 to 55: they forget them without supply */
    uint8_t ramp;    /* and 85, their own ramp, */
    bool ramp_kept;  /* which the program of the duck switches off */
    uint8_t torque;  /* as it has said itself */
    bool told;       /* the computer has given it a goal */
} servos[SERVOS];

static bool loose; /* the button wants it so */
static bool leaving, by_battery;
static uint32_t leaving_at;
static uint32_t millivolts, quick; /* of the pack: calm, and as it is just now */
static uint32_t supply = 3300;     /* of this chip, mV */
static bool low;
static buzzer_state sounder;

/* ---------------------------------------------------------------- buses */

static bool past(uint32_t since, uint32_t ms) {
    return hal_millis() - since >= ms;
}
/* Now, but never 0, which stands for never. It must not lie ahead of now either: `past` would take that for 49 days
 * ago. */
static uint32_t stamp(void) {
    uint32_t ms = hal_millis();
    return ms ? ms : UINT32_MAX;
}

/* Returns while the last bytes still go out, 10 us for each. */
static void write_bus(limb *l, const uint8_t *packet, size_t n) {
    uint32_t now = hal_micros();
    if (!l->echo || (int32_t)(l->silent - now) < 0)
        l->silent = now;
    l->silent += 10 * n;
    l->echo = (uint16_t)(l->echo + n);
    l->in.got = 0;
    hal_uart_write(l->port, packet, n);
}

static void ask(limb *l, const uint8_t *packet, size_t length, uint8_t answers, uint8_t at, uint8_t n, bool own) {
    write_bus(l, packet, length);
    l->awaited = answers;
    l->at = at, l->n = n, l->own = own;
    /* A servo from the factory waits 0.5 ms before it answers; a byte takes 10 us. */
    l->patience = 300 + answers * (700u + 10 * (6u + n));
}

static void heard(limb *l, const uint8_t *b) {
    int s = servo_id(b) - 1;
    uint8_t n = servo_bytes(b);
    if (!l->awaited || s < l->first || s >= l->first + l->count)
        return;
    l->awaited--;
    l->deaf = 0;
    if (!l->own)
        hal_uart_write(BOARD_HOST, b, (size_t)n + 6);
    if (n && n == l->n) {
        const uint8_t *data = servo_data(b);
        if (l->at <= SERVO_REG_POSITION && l->at + n >= SERVO_REG_POSITION + 2) {
            servos[s].here = (int16_t)servo_signed(servo_word(data + SERVO_REG_POSITION - l->at));
            servos[s].seen = stamp();
        }
        if (l->at <= SERVO_REG_TORQUE && l->at + n > SERVO_REG_TORQUE)
            servos[s].torque = data[SERVO_REG_TORQUE - l->at];
    }
}

static void listen(limb *l) {
    int c;
    int32_t after = (int32_t)(hal_micros() - l->silent);
    while ((c = hal_uart_get(l->port)) >= 0)
        if (l->echo)
            l->echo--;
        else if (servo_feed(&l->in, (uint8_t)c))
            heard(l, l->in.bytes);
    if (l->echo && after > 100)
        l->echo = 0; /* a wire on ground gives nothing back */
    if (l->awaited && after > (int32_t)l->patience) {
        l->awaited = 0;
        if (l->deaf < 255)
            l->deaf++;
    }
}

/* Lets a question of this program come to its end: 0.7 ms at most. */
static void settle(limb *l) {
    while (l->awaited && l->own)
        listen(l);
}

/* The same registers of all servos of a limb; nobody answers. */
static void tell(limb *l, uint8_t at, uint8_t n, const uint8_t *data) {
    uint8_t ids[SERVOS], packet[8 + 7 * 9];
    for (int i = 0; i < l->count; i++)
        ids[i] = (uint8_t)(l->first + i + 1);
    settle(l);
    write_bus(l, packet, servo_sync_write(packet, ids, l->count, at, data, n));
}
static void tell_same(limb *l, uint8_t at, uint8_t n, uint16_t value) {
    uint8_t data[2 * SERVOS];
    for (int i = 0; i < l->count * n; i++)
        data[i] = (uint8_t)(i % n ? value >> 8 : value);
    tell(l, at, n, data);
}
static void slacken(limb *l) {
    tell_same(l, SERVO_REG_TORQUE, 1, 0);
}

/* ---------------------------------------------------------------- limbs */

static void enter(limb *l, uint8_t mode) {
    l->mode = mode;
    l->since = hal_millis();
    l->near = l->since;
}

static void cut(limb *l) {
    hal_pin_write(l->on, false);
    enter(l, CUT);
    l->awaited = 0;
    l->deaf = 0;
    l->pause = 300u << l->trips;
    if (l->trips < 4)
        l->trips++;
}

static void wake(limb *l) {
    hal_pin_write(l->on, true);
    l->bad = hal_millis();
    l->deaf = 0;
    l->cut_by_button = false;
    for (int i = 0; i < l->count; i++)
        servos[l->first + i].seen = 0;
    enter(l, WAKING);
}

/* Where the computer wants servo s, or as far on the way there as it is now */
static int16_t goal(const limb *l, int s) {
    if (l->mode != EASING)
        return servos[s].goal;
    float t = (float)(hal_millis() - l->since) / (float)l->easing;
    if (t >= 1)
        return servos[s].goal;
    float share = t * t * (3 - 2 * t);
    return (int16_t)(servos[s].from + (int)(share * (float)(servos[s].goal - servos[s].from)));
}
static uint16_t word(int16_t size) {
    return size < 0 ? (uint16_t)(0x8000 | -size) : (uint16_t)size;
}
static void send_goals(limb *l) {
    uint8_t data[2 * SERVOS];
    for (int i = 0; i < l->count; i++) {
        uint16_t w = word(goal(l, l->first + i));
        data[2 * i] = (uint8_t)w, data[2 * i + 1] = (uint8_t)(w >> 8);
    }
    tell(l, SERVO_REG_GOAL, 2, data);
}

static uint16_t force(int s) {
    return servos[s].kept >> 8 & 1 ? servo_word(servos[s].ram + 8) : 1000;
}

/* What the computer had written into servos that have been without supply. */
static void remind(limb *l) {
    for (int reg = SERVO_REG_ACCELERATION; reg < SERVO_REG_LOCK; reg++) {
        uint8_t data[SERVOS];
        bool all = true;
        if (reg >= SERVO_REG_GOAL && reg < SERVO_REG_GOAL_SPEED)
            continue;
        for (int i = 0; i < l->count; i++) {
            all &= servos[l->first + i].kept >> (reg - 40) & 1;
            data[i] = servos[l->first + i].ram[reg - 40];
        }
        if (all)
            tell(l, (uint8_t)reg, 1, data);
    }
    uint8_t ramps[SERVOS];
    for (int i = 0; i < l->count; i++) {
        if (!servos[l->first + i].ramp_kept)
            return;
        ramps[i] = servos[l->first + i].ramp;
    }
    tell(l, SERVO_REG_MOST_ACCELERATION, 1, ramps);
}

static bool knows_goals(const limb *l) {
    for (int i = 0; i < l->count; i++)
        if (!servos[l->first + i].told)
            return false;
    return true;
}
/* How many of its servos have said since `ms` ago where they are */
static int fresh(const limb *l, uint32_t ms) {
    int n = 0;
    for (int i = 0; i < l->count; i++)
        n += servos[l->first + i].seen && !past(servos[l->first + i].seen, ms);
    return n;
}

static void ease(limb *l) {
    int farthest = 0;
    for (int i = 0; i < l->count; i++) {
        int s = l->first + i;
        /* A silent servo starts at its goal: it would not listen anyway. */
        servos[s].from = servos[s].seen ? servos[s].here : servos[s].goal;
        int way = servos[s].goal - servos[s].from;
        way = way < 0 ? -way : way;
        farthest = way > farthest ? way : farthest;
    }
    /* The steepest part of the way is 1.5 times as fast as its mean; 4096 steps are 360 degrees. */
    uint32_t ms = (uint32_t)farthest * 360 * 1500 / 4096 / EASY_DPS;
    l->easing = ms > 2000 ? ms : 2000;
    tell_same(l, SERVO_REG_TORQUE_LIMIT, 2, EASY_FORCE);
    enter(l, EASING);
    send_goals(l);
    tell_same(l, SERVO_REG_TORQUE, 1, 1);
}

static void firm(limb *l) {
    uint8_t data[2 * SERVOS];
    for (int i = 0; i < l->count; i++) {
        uint16_t w = force(l->first + i);
        data[2 * i] = (uint8_t)w, data[2 * i + 1] = (uint8_t)(w >> 8);
    }
    tell(l, SERVO_REG_TORQUE_LIMIT, 2, data);
    enter(l, FIRM);
}

static bool near_goals(const limb *l) {
    for (int i = 0; i < l->count; i++) {
        int s = l->first + i, off = servos[s].goal - servos[s].here;
        if (off > 200 || off < -200) /* 17 degrees: in a fast step a servo may be 10 behind */
            return false;
    }
    return true;
}

/* A question of this program, about one servo, when nobody else has one */
static void poll(limb *l, uint8_t at, uint8_t n, uint32_t every) {
    uint8_t packet[8];
    if (l->awaited || host.got || !past(l->polled, every))
        return;
    l->polled = hal_millis();
    l->poll = (uint8_t)((l->poll + 1) % l->count);
    ask(l, packet, servo_read(packet, (uint8_t)(l->first + l->poll + 1), at, n), 1, at, n, true);
}

static void mind(limb *l) {
    listen(l);
    if (l->mode == CUT) {
        if (!leaving && !(l->cut_by_button && loose) && past(l->since, l->pause) && l->warms < HOT / 2)
            wake(l);
        return;
    }
    /* A breaker that has let go leaves its limb without volts: a short circuit, or blocked servos. What it says at its
     * pin PG is no use: it says `not good`, too, while a joint that is stopped gives current back and lifts the limb
     * above the battery, and while a short circuit in another limb pulls the battery below what is left in this one.
     * Neither is a reason to do anything. */
    uint32_t least = MV_DEAD, up = hal_millis() - l->since;
    if (l->mode == WAKING && 100 * up < least)
        least = up < MS_RISES ? 0 : 100 * up;
    if (l->mv >= least) {
        l->bad = hal_millis();
    } else if (past(l->bad, l->mode == WAKING ? 3 : MS_TRIPPED)) {
        cut(l);
        return;
    }

    /* While the computer waits for answers on this bus nothing else may be said there. That lasts 5 ms at most. */
    bool quiet = !l->awaited;
    switch (l->mode) {
    case WAKING:
        if (!quiet)
            break;
        /* Whoever has answered once is awake. A data wire on ground lets nobody be heard: then it waits here, limp. */
        if (fresh(l, 60000) == l->count || (past(l->since, 2000) && fresh(l, 60000))) {
            remind(l);
            slacken(l);
            l->asked_loose = l->proved = true;
            enter(l, LOOSE);
        } else if (past(l->since, 60))
            poll(l, SERVO_REG_POSITION, 2, past(l->since, 3000) ? 200 : 4);
        break;
    case LOOSE:
        if (loose || leaving) {
            if (!l->proved) {
                bool limp = l->asked_loose;
                for (int i = 0; i < l->count; i++)
                    limp &= servos[l->first + i].torque == 0;
                if (limp) {
                    l->proved = true;
                } else if (past(l->since, MS_OBEY)) {
                    cut(l);
                    l->cut_by_button = true;
                    l->trips = 0;
                    break;
                } else if (quiet && !l->asked_loose) {
                    slacken(l);
                    l->asked_loose = true;
                } else {
                    poll(l, SERVO_REG_TORQUE, 1, 0);
                }
            } else if (quiet && past(l->near, 500)) {
                l->near = hal_millis();
                slacken(l);
            }
        } else if (quiet && knows_goals(l)) {
            if (fresh(l, 60) == l->count || (past(l->since, 500) && fresh(l, 400)))
                ease(l);
            else
                poll(l, SERVO_REG_POSITION, 2, 1);
        }
        break;
    case EASING:
        if (quiet && past(host_at, 40) && past(l->polled, 20)) { /* the computer has stopped to speak */
            send_goals(l);
            l->polled = hal_millis();
        }
        if (!past(l->since, l->easing) || fresh(l, 200) < l->count || !near_goals(l))
            l->near = hal_millis(); /* somebody holds it: no more force than for the way */
        else if (quiet && past(l->near, 100)) {
            firm(l);
            break;
        }
        if (past(l->since, l->easing) && fresh(l, 100) < l->count)
            poll(l, SERVO_REG_POSITION, 2, 10);
        break;
    case FIRM:
        if (past(l->since, 10000))
            l->trips = 0;
        break;
    }
    /* Asked again and again, and not one servo of it answers: its data wire is gone. It would neither walk nor obey the
     * button. */
    if (l->mode >= LOOSE && l->deaf >= 20)
        cut(l);
}

static void go_loose(void) {
    loose = true;
    for (int i = 0; i < LIMBS; i++) {
        limb *l = &limbs[i];
        if (l->mode < LOOSE)
            continue;
        for (int s = l->first; s < l->first + l->count; s++)
            servos[s].torque = 1; /* until it says otherwise */
        l->asked_loose = l->proved = false;
        enter(l, LOOSE);
    }
}

/* ---------------------------------------------------------------- the computer */

static limb *limb_of(uint8_t id) {
    for (int i = 0; i < LIMBS; i++)
        if (id > limbs[i].first && id <= limbs[i].first + limbs[i].count)
            return &limbs[i];
    return NULL;
}

/* Remembers what goes into the registers that a servo forgets. True if there is a goal in it. */
static bool learn(uint8_t id, uint8_t at, const uint8_t *data, int n) {
    if (id < 1 || id > SERVOS)
        return false;
    int s = id - 1;
    for (int i = 0; i < n; i++)
        if (at + i >= 40 && at + i < 56) {
            servos[s].ram[at + i - 40] = data[i];
            servos[s].kept |= (uint16_t)(1u << (at + i - 40));
        } else if (at + i == SERVO_REG_MOST_ACCELERATION) {
            servos[s].ramp = data[i], servos[s].ramp_kept = true;
        }
    if (at > SERVO_REG_GOAL || at + n < SERVO_REG_GOAL + 2)
        return false;
    servos[s].goal = (int16_t)servo_signed(servo_word(data + SERVO_REG_GOAL - at));
    servos[s].told = true;
    host_at = hal_millis();
    return true;
}
/* Whether a write of these registers would move a servo or make it firm */
static bool moves(uint8_t at, int n) {
    return at < SERVO_REG_TORQUE_LIMIT + 2 && at + n > SERVO_REG_TORQUE;
}

/* Whether a write of these registers lets a servo go. With a goal behind it the servo would take hold again at once. */
static bool lets_go(uint8_t at, const uint8_t *data, int n) {
    return at <= SERVO_REG_TORQUE && at + n > SERVO_REG_TORQUE && !data[SERVO_REG_TORQUE - at] &&
           at + n < SERVO_REG_GOAL + 2;
}
/* The computer lets go of one servo of this limb, or of everybody. Its goal is forgotten until there is a new one, so
 * that neither the button nor a supply that comes back takes hold of it again. A limb that this program leads into its
 * pose lets go whole: it goes that way with all of its joints or not at all. */
static void let_go(limb *l, uint8_t id) {
    for (int s = l->first; s < l->first + l->count; s++)
        if (id == SERVO_EVERYBODY || id == s + 1)
            servos[s].told = false;
    if (l->mode == EASING) {
        slacken(l);
        enter(l, LOOSE);
    }
}

static void sync_write(const uint8_t *d, int length) {
    uint8_t at = d[0], n = d[1];
    uint8_t ids[LIMBS][SERVOS], data[LIMBS][SERVOS * 16], count[LIMBS] = {0};
    if (!n || n > 16)
        return;
    for (int i = 2; i + n < length; i += n + 1) {
        limb *l = limb_of(d[i]);
        learn(d[i], at, d + i + 1, n);
        if (l && lets_go(at, d + i + 1, n))
            let_go(l, d[i]);
        if (!l || count[l - limbs] == SERVOS)
            continue;
        int k = (int)(l - limbs), c = count[k]++;
        ids[k][c] = d[i];
        for (int j = 0; j < n; j++)
            data[k][c * n + j] = d[i + 1 + j];
    }
    for (int k = 0; k < LIMBS; k++) {
        limb *l = &limbs[k];
        uint8_t packet[SERVO_PACKET];
        if (!count[k] || l->mode < LOOSE)
            continue;
        if (moves(at, n) && l->mode != FIRM) {
            if (l->mode == EASING && at <= SERVO_REG_GOAL && at + n >= SERVO_REG_GOAL + 2)
                send_goals(l);
            continue;
        }
        settle(l);
        write_bus(l, packet, servo_sync_write(packet, ids[k], count[k], at, data[k], n));
    }
}

static void sync_read(const uint8_t *d, int length) {
    uint8_t at = d[0], n = d[1];
    for (int k = 0; k < LIMBS; k++) {
        limb *l = &limbs[k];
        uint8_t ids[SERVOS], packet[8 + SERVOS], count = 0;
        for (int i = 2; i < length; i++)
            if (limb_of(d[i]) == l && count < SERVOS)
                ids[count++] = d[i];
        if (!count || l->mode == CUT)
            continue;
        settle(l);
        ask(l, packet, servo_sync_read(packet, ids, count, at, n), count, at, n, false);
    }
}

static void from_host(const uint8_t *b) {
    uint8_t id = servo_id(b), code = servo_code(b), n = servo_bytes(b);
    const uint8_t *d = servo_data(b);
    size_t length = (size_t)b[3] + 4;
    if (code == SERVO_SYNC_WRITE && n > 2) {
        sync_write(d, n);
    } else if (code == SERVO_SYNC_READ && n > 2) {
        sync_read(d, n);
    } else {
        for (int k = 0; k < LIMBS; k++) {
            limb *l = &limbs[k];
            bool all = !limb_of(id); /* everybody, or a number that no servo here has yet */
            if (!all && limb_of(id) != l)
                continue;
            bool writes = (code == SERVO_WRITE || code == SERVO_WRITE_LATER) && n > 1;
            if (writes)
                learn(id, d[0], d + 1, n - 1);
            if (writes && (!all || id == SERVO_EVERYBODY) && lets_go(d[0], d + 1, n - 1))
                let_go(l, id);
            if (l->mode == CUT)
                continue;
            if (writes && moves(d[0], n - 1) && l->mode != FIRM) {
                if (!all) {
                    uint8_t yes[6];
                    hal_uart_write(BOARD_HOST, yes, servo_packet(yes, id, 0, NULL, 0));
                }
                continue;
            }
            settle(l);
            uint8_t answers = id != SERVO_EVERYBODY ? 1 : code == SERVO_PING ? l->count : 0;
            if (answers)
                ask(l, b, length, answers, code == SERVO_READ ? d[0] : 0, code == SERVO_READ && n > 1 ? d[1] : 0,
                    false);
            else
                write_bus(l, b, length);
        }
    }
}

/* ---------------------------------------------------------------- the rest */

static void say(const buzzer_note *tune, int notes) {
    buzzer_play(&sounder, tune, (size_t)notes);
}

static void leave(bool battery) {
    static const buzzer_note tune[] = {{2700, 300}, {0, 80}, {2200, 300}, {0, 80}, {1800, 600}};
    if (leaving)
        return;
    leaving = true;
    by_battery = battery;
    leaving_at = hal_millis();
    hal_pin_write(BOARD_GOING_OFF, false);
    say(tune, 5);
}

/* A short press lets go at once, not when it ends: whoever has fingers in there does not wait. The next one takes
 * hold again. */
static void look_at_button(void) {
    static bool was, down, stale = true, let_go;
    static uint32_t changed, began;
    bool now = hal_pin_read(BOARD_PRESSED_DOWN);
    if (now != was)
        was = now, changed = hal_millis();
    if (past(changed, MS_DEBOUNCE) && now != down) {
        down = now;
        if (down && !stale) {
            began = hal_millis();
            let_go = !loose;
            if (let_go && !leaving)
                go_loose();
        } else if (!down) {
            if (!stale && !let_go && !leaving && !past(began, MS_HELD))
                loose = false;
            stale = false; /* the press that switched it on is over */
        }
    }
    if (stale && !now && past(changed, MS_DEBOUNCE))
        stale = false;
    if (down && !stale && past(began, MS_HELD))
        leave(false);
}

/* Millivolts at a pin */
static uint32_t volts_at(hal_adc pin) {
    return hal_adc_read(pin) * supply / 65535;
}

/* What each limb has and takes. Half of the servos may be blocked at once, and for some 40 ms their breakers let twice
 * as much through as for good, because a fast step needs that. If all of it together comes near to what opens the pack,
 * the leg that takes more has to go: the computer hangs on the pack, too. */
static void look_at_limbs(void) {
    static const uint32_t ohms[LIMBS] = {BOARD_RLEFTILM_OHMS, BOARD_RRIGHTILM_OHMS, BOARD_RNECKILM_OHMS};
    uint32_t all = 0;
    for (int k = 0; k < LIMBS; k++) {
        limb *l = &limbs[k];
        l->mv = volts_at(l->volts) * ((BOARD_RLEFTA_OHMS + BOARD_RLEFTB_OHMS) / 1000) / (BOARD_RLEFTB_OHMS / 1000);
        /* 182 uA for an ampere. While a breaker brings its limb up slowly it says nothing of use there. */
        bool up = l->mode > WAKING || (l->mode == WAKING && past(l->since, 80));
        l->ma = up ? volts_at(l->amps) * 1000 / (182 * ohms[k] / 1000) : 0;
        all += l->ma;
        float amps = (float)l->ma * 0.001f;
        l->warms += (amps * amps - l->warms) * 0.0001f;
    }
    if (all > MA_ALL)
        cut(&limbs[limbs[LEFT].ma > limbs[RIGHT].ma ? LEFT : RIGHT]);
    for (int k = 0; k < LIMBS;
         k++) { /* a short circuit, of which the transistor behind the breaker leaves 2 to 4 V; the breaker would */
        limb *l = &limbs[k]; /* go on trying until it is too hot */
        if (l->mv < 4500 && l->ma > 1000)
            cut(l);
        else if (l->warms > HOT && l->mode != CUT) /* it is stuck and pushes: it lets go, cools for seven seconds, and
                                                      comes back with less force */
            cut(l);
    }
}

static void look_at_battery(void) {
    static const buzzer_note warning[] = {{2700, 120}, {0, 100}, {2700, 120}};
    static uint32_t supply_at, warned, sag;
    static float calm;
    if (past(supply_at, 1000) || !supply_at) {
        supply_at = stamp();
        uint32_t mv = hal_supply_mv();
        supply = mv ? mv : supply;
    }
    static const uint32_t below = (BOARD_RV2_OHMS + BOARD_RV3_OHMS) / 1000;
    quick = volts_at(BOARD_BATTERY) * (BOARD_RV1_OHMS / 1000 + below) / below;
    if (calm == 0)
        calm = (float)quick;
    calm += ((float)quick - calm) * 0.0005f; /* 2 s, for one look each millisecond */
    millivolts = (uint32_t)calm;
    if (millivolts < MV_LOW)
        low = true;
    else if (millivolts > MV_FINE)
        low = false;
    hal_pin_write(BOARD_LOW, !low);
    if (low && !leaving && (!warned || past(warned, 10000))) {
        warned = stamp();
        say(warning, 3);
    }
    if (millivolts < MV_EMPTY && past(0, 1000))
        leave(true);
    /* Blocked legs on an empty pack: before it opens and everything is dark, the legs let go. */
    if (quick > MV_SAGS)
        sag = hal_millis();
    else if (past(sag, 5)) {
        sag = hal_millis();
        for (int k = LEFT; k <= RIGHT; k++)
            if (limbs[k].mode != CUT)
                cut(&limbs[k]);
    }
}

/* Half a second after the start it says how full the pack is, for no light on the board can: four beeps from nine
 * tenths on, three from two thirds, two from two fifths, and one: it wants its charger. Volts of common cells while
 * nothing but the computer draws. */
static void say_hello(void) {
    static const buzzer_note beeps[] = {{2700, 60}, {0, 140}, {2700, 60}, {0, 140}, {2700, 60}, {0, 140}, {2700, 60}};
    static bool said;
    if (said || !past(0, 500))
        return;
    said = true;
    say(beeps, 1 + 2 * ((millivolts > 10900) + (millivolts > 11500) + (millivolts > 12200)));
}

static struct {
    uint32_t magic;
    float up0[3];  /* three zeros: nobody has ever told it what is level */
    float bias[3]; /* three zeros: nobody has measured it */
} settings;
#define MAGIC 0x6475636du
static bool motion, bad; /* the sensor answers; it was found to be wrong by more than this program can put right */

static const buzzer_note broken[] = {{2000, 500}, {0, 150}, {2000, 500}, {0, 150}, {2000, 500}},
                         again[] = {{2200, 120}, {0, 80}, {2200, 120}};

static bool keep(void) {
    settings.magic = MAGIC;
    return hal_store_write(&settings, sizeof settings) == 0;
}
static bool nobody_told(const float v[3]) {
    return v[0] == 0 && v[1] == 0 && v[2] == 0;
}

static uint16_t crc(const uint8_t *b, int n) { /* CRC-16/XMODEM */
    uint16_t c = 0;
    while (n--) {
        c = (uint16_t)(c ^ *b++ << 8);
        for (int i = 0; i < 8; i++)
            c = (uint16_t)(c & 0x8000 ? c << 1 ^ 0x1021 : c << 1);
    }
    return c;
}
static void put(uint8_t *b, float x) {
    int v = (int)(x < 0 ? x - 0.5f : x + 0.5f);
    v = v > 32767 ? 32767 : v < -32767 ? -32767 : v;
    b[0] = (uint8_t)v, b[1] = (uint8_t)(v >> 8);
}
static void tell_attitude(void) {
    static uint8_t count;
    const attitude *a = attitude_now();
    uint8_t f[ANSWER_BYTES] = {0xd5, 0x0c};
    for (int i = 0; i < 3; i++) {
        put(f + 2 + 2 * i, a->up[i] * 16384);
        put(f + 8 + 2 * i, a->turning[i] * 10);
    }
    put(f + 14, a->roll * 100);
    put(f + 16, a->pitch * 100);
    f[18] = (uint8_t)(millivolts < 5000 ? 0 : (millivolts - 5000) / 40);
    f[19] = (uint8_t)(loose << 2 | low << 3 | leaving << 4 | (limbs[LEFT].mode < LOOSE) << 5 |
                      (limbs[RIGHT].mode < LOOSE) << 6 | (limbs[NECK].mode < LOOSE) << 7);
    f[20] = count++;
    float bias[3]; /* what is to be known about the sensor before the duck walks: not measured yet; found to be bad;
                      never told what is level */
    f[21] = (uint8_t)(!attitude_bias(bias) | (bad || !motion) << 1 | nobody_told(settings.up0) << 2);
    uint16_t c = crc(f, ANSWER_BYTES - 2);
    f[22] = (uint8_t)c, f[23] = (uint8_t)(c >> 8);
    answer_give(f);
}

/* LEVEL: the small button on the board. It says two things: hold still, I find out what the sensor is wrong by; and, if
 * the board stands as it does in the duck, this is level. On a table the board lies: there it asks for three quarter
 * turns by hand after that. */
static void look_at_level(check_event found) {
    static const buzzer_note click[] = {{2700, 40}}, rested[] = {{2700, 400}}, turned[] = {{2700, 80}},
                             done[] = {{2700, 80}, {0, 60}, {3200, 160}};
    static bool was = true;
    static uint32_t changed;
    bool now = hal_pin_read(BOARD_SET_LEVEL); /* low when pressed */
    if (now != was && past(changed, MS_DEBOUNCE)) {
        was = now, changed = hal_millis();
        if (!now && motion) {
            check_rest();
            say(click, 1);
        } else if (!now) {
            say(broken, 5); /* it does not even answer */
        }
    }
    float up[3], length;
    switch (found) {
    case CHECK_NOTHING:
        break;
    case CHECK_MOVED:
        say(again, 3);
        break;
    case CHECK_BAD:
        bad = true;
        say(broken, 5);
        break;
    case CHECK_RESTED:
        bad = false;
        attitude_axes(check_force(), up);
        length = root(up[0] * up[0] + up[1] * up[1] + up[2] * up[2]);
        for (int i = 0; i < 3; i++)
            up[i] /= length;
        bool stands = up[2] > 0.9f; /* 25 degrees */
        float wrong[3];
        attitude_axes(check_rate(), wrong);
        for (int i = 0; i < 3; i++) {
            settings.bias[i] = wrong[i] * 0.017453293f;
            settings.up0[i] = stands ? up[i] : settings.up0[i];
        }
        if (!keep()) {
            say(again, 3);
            break;
        }
        attitude_start(settings.up0, settings.bias);
        if (stands) {
            say(done, 3);
        } else {
            say(rested, 1);
            check_turns();
        }
        break;
    case CHECK_TURNED:
        say(turned, 1);
        break;
    case CHECK_ALL_TURNED:
        say(done, 3);
        break;
    }
}

/* What the gyroscope is wrong by differs from board to board. A duck in which nobody has pressed LEVEL finds it out by
 * itself as soon as it has not moved for three seconds, most often while the computer starts. Until then it asks for
 * that, and the computer is told. */
static void look_whether_known(void) {
    static const buzzer_note ready[] = {{3200, 60}}, put_me_down[] = {{2200, 150}, {0, 60}, {1800, 300}};
    static bool ever, was;
    static uint32_t asked;
    float bias[3];
    bool known = attitude_bias(bias);
    if (!ever) {
        ever = true, was = known, asked = hal_millis();
    } else if (known && !was) {
        was = true;
        say(ready, 1);
    }
    if (!known && !leaving && past(asked, 10000)) {
        asked = hal_millis();
        say(put_me_down, 3);
    }
}

static void look_at_motion(void) {
    static uint32_t at, tried;
    static bool complained;
    imu_sample s;
    if (!motion) { /* it does not even answer: whoever listens or reads has to know, for the last thing that it has said
                      is old */
        if (!tried || past(tried, 1000)) {
            tried = stamp();
            hal_i2c_init(BOARD_MOTION, BOARD_MOTION_HERTZ);
            motion = lsm6dsv_start(BOARD_MOTION, BOARD_IMU_ADDRESS) == 0;
            at = hal_micros();
        }
        if (!motion && past(0, 1500)) {
            if (!complained)
                say(broken, 5);
            complained = true;
            tell_attitude();
            look_at_level(CHECK_NOTHING);
        }
        return;
    }
    if (lsm6dsv_read(BOARD_MOTION, BOARD_IMU_ADDRESS, &s)) {
        motion = false;
        return;
    }
    uint32_t us = hal_micros();
    float g[3], w[3], seconds = (float)(us - at) * 1e-6f;
    for (int i = 0; i < 3; i++) {
        g[i] = (float)s.milli_g[i] * 0.001f;
        w[i] = (float)s.milli_dps[i] * 0.001f;
    }
    at = us;
    attitude_step(g, w, seconds);
    tell_attitude();
    look_at_level(check_step(g, w, seconds));
    look_whether_known();
}

static void look_after_leaving(void) {
    if (!leaving)
        return;
    uint32_t gone = hal_millis() - leaving_at;
    if (by_battery && gone >= MS_FAREWELL - 2000 && gone < MS_FAREWELL) {
        /* It stands: let it sink, not fall. */
        static uint8_t step;
        bool quiet = !limbs[LEFT].awaited && !limbs[RIGHT].awaited && !limbs[NECK].awaited;
        if (quiet && gone >= MS_FAREWELL - 2000 + step * 200u && step < 10) {
            for (int k = 0; k < LIMBS; k++)
                if (limbs[k].mode >= EASING)
                    tell_same(&limbs[k], SERVO_REG_TORQUE_LIMIT, 2, (uint16_t)(300 - 28 * step));
            step++;
        }
    }
    if (gone < MS_FAREWELL + 100)
        return;
    static bool gone_off;
    for (int k = 0; k < LIMBS; k++)
        if (limbs[k].mode != CUT)
            cut(&limbs[k]);
    if (!gone_off) {
        /* What the gyroscope was wrong by it will be wrong by tomorrow, nearly. Writing takes 25 ms in which nothing
         * else is done; now nobody waits for anything any more. */
        float bias[3];
        gone_off = true;
        if (attitude_bias(bias)) {
            for (int i = 0; i < 3; i++)
                settings.bias[i] = bias[i];
            keep();
        }
    }
    hal_pin_write(BOARD_HOLD, false); /* 5 V last another tenth of a second, or as long as the button is held */
}

static void output(hal_pin pin, bool high) {
    hal_pin_write(pin, high);
    hal_pin_mode(pin, HAL_OUT);
}

int main(void) {
    static const hal_pin on[LIMBS] = {BOARD_ON_LEFT, BOARD_ON_RIGHT, BOARD_ON_NECK};
    static const hal_adc volts[LIMBS] = {BOARD_VOLTS_LEFT, BOARD_VOLTS_RIGHT, BOARD_VOLTS_NECK};
    static const hal_adc amps[LIMBS] = {BOARD_AMPS_LEFT, BOARD_AMPS_RIGHT, BOARD_AMPS_NECK};
    static const hal_uart port[LIMBS] = {BOARD_LEFT, BOARD_RIGHT, BOARD_NECK};
    static const uint8_t count[LIMBS] = {5, 5, 4};
    output(BOARD_HOLD, true);
    output(BOARD_GOING_OFF, true);
    output(BOARD_LOW, true);
    output(BOARD_LAMP, true);
    hal_watchdog_start(500);
    hal_pin_mode(BOARD_PRESSED_DOWN, HAL_IN);
    hal_pin_mode(BOARD_SET_LEVEL, HAL_IN_PULLUP);
    buzzer_init(&sounder, BOARD_TONE);
    hal_uart_init(BOARD_HOST, 1000000);
    for (int k = 0, first = 0; k < LIMBS; k++) {
        limb *l = &limbs[k];
        l->on = on[k], l->volts = volts[k], l->amps = amps[k], l->port = port[k];
        l->first = (uint8_t)first, l->count = count[k];
        first += count[k];
        output(l->on, false);
        hal_uart_init(l->port, 1000000);
        l->mode = CUT;
        l->pause = 20 + 40 * (uint32_t)k; /* one after the other: their capacitors are empty */
        l->since = hal_millis();
    }
    if (hal_store_read(&settings, sizeof settings) != 0 || settings.magic != MAGIC)
        for (int i = 0; i < 3; i++)
            settings.up0[i] = settings.bias[i] = 0;
    attitude_start(settings.up0, settings.bias);
    answer_start();

    uint32_t last = hal_millis(), sampled = last;
    for (;;) {
        int c;
        while ((c = hal_uart_get(BOARD_HOST)) >= 0)
            if (servo_feed(&host, (uint8_t)c)) {
                from_host(host.bytes);
                host.got = 0;
            }
        for (int k = 0; k < LIMBS; k++)
            listen(&limbs[k]);
        if (hal_millis() != last) {
            last = hal_millis();
            hal_watchdog_feed();
            look_at_button();
            look_at_limbs();
            for (int k = 0; k < LIMBS; k++)
                mind(&limbs[k]);
            look_at_battery();
            say_hello();
            look_after_leaving();
            buzzer_update(&sounder);
            hal_pin_write(BOARD_LAMP, last % 1000 < (leaving ? 500u : loose ? 250u : 900u));
            if (last - sampled >= 4) {
                sampled = last;
                look_at_motion();
            }
        }
        hal_idle();
    }
}
