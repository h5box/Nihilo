/* guard.c - see guard.h */
#include "guard.h"

/* `now`, but never 0, which means that there is no such time. */
static uint32_t stamp(uint32_t now) {
    return now ? now : 1;
}

static bool past(uint32_t since, uint32_t ms, uint32_t now) {
    return since && now - since >= ms * 1000u;
}

/* Remembers since when `holds` is so. */
static void since(uint32_t *time, bool holds, uint32_t now) {
    if (!holds)
        *time = 0;
    else if (!*time)
        *time = stamp(now);
}

static guard_servo *find(guard *g, uint8_t id) {
    for (uint8_t i = 0; i < g->known; i++)
        if (g->servos[i].id == id)
            return &g->servos[i];
    return NULL;
}

static void forget(guard *g, uint8_t id) {
    guard_servo *s = find(g, id);
    if (s)
        *s = g->servos[--g->known];
}

static guard_servo *meet(guard *g, uint8_t id) {
    guard_servo *s = find(g, id);
    if (s || id >= SERVO_EVERYBODY || id == GUARD_ID || g->known >= GUARD_SERVOS)
        return s;
    s = &g->servos[g->known++];
    *s = (guard_servo){.id = id, .behind = g->stopped};
    return s;
}

/* It has answered somebody. */
static void see(guard *g, uint8_t id) {
    guard_servo *s = meet(g, id);
    if (s && !s->seen) {
        s->seen = true;
        s->missed = s->damaged = 0;
    }
}

static bool silent(const guard_servo *s) {
    return s->missed + s->damaged >= BROKEN;
}

/* An answer that is not the one to the question on the bus. */
static void unasked(guard *g, uint8_t id, uint32_t now) {
    guard_servo *s = find(g, id);
    if (!s)
        return;
    if (now - s->unasked_at > UNASKED_MS * 1000u)
        s->unasked = 0;
    s->unasked_at = now;
    if (s->unasked < BROKEN)
        s->unasked++;
}

static uint16_t as_word(int32_t steps) {
    return (uint16_t)(steps < 0 ? 0x8000 | -steps : steps);
}

/* ---------------------------------------------------------------- the bus */

static void ask(guard *g, const uint8_t *packet, size_t n, int who, uint8_t answers, uint32_t now) {
    board_to_bus(packet, n);
    g->asked = who;
    g->asked_id = packet[2];
    g->answers = answers;
    g->asked_at = now + (uint32_t)n * 10; /* 1 Mbit/s */
    g->heard = false;
    g->patience = ANSWER_US;
    g->reader = (servo_reader){0};
}

/* ----------------------------------------------------------- the states */

static void enter(guard *g, guard_state state, uint32_t now) {
    if (g->state != GUARD_OFF && state != GUARD_RUN)
        g->stopped = true;
    g->state = state;
    g->entered = g->stepped = now;
    if (state == GUARD_SINK)
        for (uint8_t i = 0; i < g->known; i++)
            g->servos[i].strength = g->servos[i].limit;
    if (state == GUARD_OFF) {
        board_servo_supply(false);
        g->known = g->find = 0;
        g->good_since = g->leaks_since = 0;
        g->lost = g->regrips = false;
    }
}

static void blame(guard *g, guard_why why, uint8_t who) {
    g->why = why;
    g->who = who;
    /* A missing supply is no event: that is how the board starts, and how it ends. */
    if (why != WHY_NOTHING && (g->state != GUARD_OFF || (why != WHY_LOW && why != WHY_WEAK))) {
        g->last_why = why;
        g->last_who = who;
    }
}

/* The same packet as for many, for nobody answers to that. */
static void tell(uint8_t id, uint8_t at, uint16_t word) {
    uint8_t packet[SERVO_PACKET], data[2] = {(uint8_t)word, (uint8_t)(word >> 8)};
    board_to_bus(packet, servo_sync_write(packet, &id, 1, at, data, 2));
}

static void loosen(uint8_t id) {
    static const uint8_t OFF = 0;
    uint8_t packet[SERVO_PACKET];
    board_to_bus(packet, servo_sync_write(packet, &id, 1, SERVO_REG_TORQUE, &OFF, 1));
}

/* A program may have made it weaker than it could be, so that a gripper crushes nothing. */
static void weaken(guard *g, uint32_t now) {
    uint32_t gone = (now - g->entered) / 1000;
    uint32_t left = gone >= SINK_MS ? 0 : SINK_MS - gone;
    for (uint8_t i = 0; i < g->known; i++)
        if (g->servos[i].torque)
            tell(g->servos[i].id, SERVO_REG_TORQUE_LIMIT, (uint16_t)(g->servos[i].strength * left / SINK_MS));
}

/* Where a servo is it has to be asked first, for the last answer is up to a round of questions old,
 * and an arm that jumps back by that is not at rest. poll() and learn() do it, one after the other. */
static void hold(guard *g, guard_why why, uint8_t who, uint32_t now) {
    blame(g, why, who);
    if (g->state != GUARD_RUN)
        return;
    enter(g, GUARD_HOLD, now);
    for (uint8_t i = 0; i < g->known; i++)
        g->servos[i].to_hold = true, g->servos[i].runs = 0, g->servos[i].let_go = false;
}

static void cut(guard *g, guard_why why, uint8_t who, uint32_t now) {
    blame(g, why, who);
    enter(g, GUARD_OFF, now);
}

/* The plug is out. What holds now holds again when it is back; what sinks does not. */
static void supply_gone(guard *g, uint32_t now) {
    const bool comes_back = g->state != GUARD_SINK;
    for (size_t i = 0; i < sizeof g->held && !g->regrips; i++)
        g->held[i] = 0;
    for (uint8_t i = 0; i < g->known; i++)
        if (g->servos[i].torque)
            g->held[g->servos[i].id / 8] |= (uint8_t)(1u << g->servos[i].id % 8);
    if (g->why == WHY_NOTHING)
        blame(g, WHY_LOW, 0);
    enter(g, GUARD_OFF, now);
    g->lost = comes_back;
}

/* Servos that have just got their supply have no torque and need a moment until they listen. */
static void regrip(guard *g) {
    g->regrips = false;
    for (uint16_t id = 0; id < SERVO_EVERYBODY; id++) {
        guard_servo *s = g->held[id / 8] >> id % 8 & 1 ? meet(g, (uint8_t)id) : NULL;
        if (s)
            s->grips = s->to_hold = true;
    }
}

/* --------------------------------------------------------- what is wrong */

/* A way to stop the arm that has failed: neither the button nor a program gets over it. */
static bool unsafe(const guard *g) {
    return g->why == WHY_STUCK || g->why == WHY_SECOND;
}

/* Each switch is opened alone at times, by its own contact or before the start, and looked at: with the other one in
 * front of it nobody would notice that it has died. */
static void about_second(guard *g, uint32_t now) {
    const bool lasts = past(g->chain_since, SECOND_MS, now), good = past(g->good_since, SETTLE_MS, now);
    const bool through = past(g->through_since, SECOND_MS, now), parted = past(g->parted_since, PARTED_MS, now);
    if (!g->two || g->why == WHY_STUCK)
        return;
    if (!g->trusted && good && parted) {
        g->trusted = true;
        g->parted_since = 0; /* it closes only now */
        board_second_switch(true);
        return;
    }
    if (g->trusted && g->stop_ok && good && parted && g->state != GUARD_OFF)
        cut(g, WHY_STOP, 0, now); /* its contact opened first */
    if (g->why == WHY_SECOND && !g->stop_ok && g->trusted && good && parted)
        g->why = WHY_STOP;
    if (g->why == WHY_SECOND)
        return;
    const bool never_open = through && (!g->trusted || (!g->stop_ok && lasts));
    const bool never_closed = g->trusted && g->stop_ok && lasts && good && past(g->parted_since, SECOND_MS, now);
    if (never_open || never_closed)
        cut(g, WHY_SECOND, 0, now);
}

/* A supply that is too small for a short circuit or for six blocked servos goes down with them, and
 * comes back as if it had been unplugged. */
static bool broke_down(const guard *g, uint32_t now) {
    return past(g->gone_since, BREAKS_DOWN_MS, now) &&
           ((g->drew_at && g->gone_since - g->drew_at < SUPPLY_LOW_MS * 1000u) ||
            g->gone_since - g->supplied_at < CLOSED_MS * 1000u);
}

static void about_supply(guard *g, bool on, uint32_t now) {
    if (on && g->ma >= RAIL_SHORT_MA) {
        cut(g, WHY_SHORT, 0, now); /* had the monitor been awake it would be open already */
    } else if (on && broke_down(g, now)) {
        cut(g, WHY_GAVE_UP, 0, now);
    } else if (on && past(g->gone_since, SUPPLY_LOW_MS, now)) {
        supply_gone(g, now);
    } else if (past(g->high_since, SUPPLY_HIGH_MS, now) &&
               (on || g->lost || g->why == WHY_NOTHING || g->why == WHY_WEAK)) {
        cut(g, WHY_HIGH, 0, now);
    } else if (g->state == GUARD_RUN && past(g->strong_since, RAIL_MS, now)) {
        hold(g, WHY_CURRENT, 0, now);
    } else if (g->state == GUARD_RUN && past(g->low_since, SUPPLY_LOW_MS, now)) {
        hold(g, WHY_LOW, 0, now);
    } else if (g->state == GUARD_RUN && g->square > (int64_t)CONTACT_MA * CONTACT_MA * g->sockets * g->sockets) {
        hold(g, WHY_CONTACT, 0, now);
    } else if (!on && g->why != WHY_STUCK && past(g->leaks_since, LEAK_MS, now)) {
        blame(g, WHY_STUCK, 0);
        board_second_switch(false);
        g->lost = false;
    } else if (!on && g->why == WHY_NOTHING && past(g->weak_since, CLOSED_MS, now)) {
        blame(g, WHY_WEAK, 0);
    } else if (!on && g->why == WHY_WEAK && !g->weak_since) {
        g->why = WHY_NOTHING;
    }
}

static void about_servo(guard *g, const guard_servo *s, uint32_t now) {
    /* Without a good supply they say all sorts of things: that is judged by itself. */
    if (g->state == GUARD_OFF || !s->seen || g->low_since || g->high_since)
        return;
    if ((s->faults & SERVO_FAULT_VOLTS) && past(g->good_since, SETTLE_MS, now))
        cut(g, WHY_RATING, s->id, now);
    else if (g->state != GUARD_RUN)
        return;
    else if (silent(s))
        hold(g, s->damaged > s->missed ? WHY_GARBLED : WHY_LOST, s->id, now);
    else if (s->unasked >= BROKEN)
        hold(g, WHY_GARBLED, s->id, now);
    else if (s->temperature >= SERVO_HOT)
        hold(g, WHY_HOT, s->id, now);
    else if (s->id != g->gripper && past(s->strong_since, SERVO_MS, now))
        hold(g, WHY_BLOCKED, s->id, now);
    else if (s->faults & ~(s->id == g->gripper ? SERVO_FAULT_OVERLOAD : 0))
        hold(g, WHY_FAULT, s->id, now);
}

/* Lets the gripper press less, and as before once it has got where it should. Its own protection from
 * overload does the same. */
static void ease(const guard *g, guard_servo *s, uint32_t now) {
    if (s->id != g->gripper || g->state != GUARD_RUN)
        return;
    const int32_t way = servo_signed(s->goal) - servo_signed(s->position);
    const bool there = way <= GRIP_NEAR && way >= -GRIP_NEAR;
    if (there && s->before) {
        tell(s->id, SERVO_REG_TORQUE_LIMIT, s->before);
        s->before = 0;
        return;
    }
    const uint16_t most = there                                 ? UINT16_MAX
                          : s->temperature >= GRIP_WARM         ? GRIP_WARM_LIMIT
                          : past(s->strong_since, GRIP_MS, now) ? GRIP_LIMIT
                                                                : UINT16_MAX;
    if (s->limit <= most)
        return;
    if (!s->before)
        s->before = s->limit;
    tell(s->id, SERVO_REG_TORQUE_LIMIT, most);
}

/* Rest alone does not help: whoever goes on in GUARD_HOLD gets warmer or takes the supply down. */
static bool gets_worse(const guard *g) {
    for (uint8_t i = 0; i < g->known; i++)
        if (!silent(&g->servos[i]) && (g->servos[i].temperature >= SERVO_HOT || g->servos[i].strong_since))
            return true;
    return g->strong_since || g->low_since || g->ma > CONTACT_MA * g->sockets;
}

static void clear(guard *g, uint32_t now) {
    if (g->state == GUARD_SINK || g->state == GUARD_RUN || unsafe(g))
        return; /* first it comes to rest */
    if (g->lost && !g->good_since)
        return; /* or it would start by itself after all */
    g->lost = g->regrips = false;
    if (g->state == GUARD_HOLD)
        enter(g, GUARD_RUN, now);
    g->why = WHY_NOTHING;
    g->who = 0;
    for (uint8_t i = g->known; i--;) {
        guard_servo *s = &g->servos[i];
        /* If it is there after all, it is met again when the computer talks to it. */
        if (silent(s)) {
            forget(g, s->id);
            continue;
        }
        s->missed = s->damaged = s->unasked = 0;
        s->temperature = s->faults = 0;
        s->strong_since = 0;
        s->to_hold = s->wanted = false;
        s->behind = true;
    }
}

/* ------------------------------------------------- the board as a servo */

static void obey(guard *g, uint8_t command, uint32_t now) {
    if (command == COMMAND_CLEAR)
        clear(g, now);
    else if (command == COMMAND_STOP && g->state == GUARD_RUN)
        hold(g, WHY_ASKED, 0, now);
    else if (command == COMMAND_SINK && (g->state == GUARD_RUN || g->state == GUARD_HOLD)) {
        blame(g, WHY_ASKED, 0);
        enter(g, GUARD_SINK, now);
    }
}

static void answer(guard *g, const uint8_t *packet, uint32_t now) {
    const uint8_t *data = servo_data(packet);
    uint8_t out[SERVO_PACKET], reg[GUARD_REGISTERS] = {0}, n = 0, at = 0, bytes = servo_bytes(packet);
    uint8_t code = servo_code(packet);
    if (code == SERVO_WRITE && bytes == 2 && data[0] == GUARD_REG_COMMAND)
        obey(g, data[1], now);
    else if (code == SERVO_WRITE && bytes == 2 && data[0] == GUARD_REG_SOCKETS && data[1] >= 1 && data[1] <= 8)
        g->sockets = data[1];
    else if (code == SERVO_WRITE && bytes == 2 && data[0] == GUARD_REG_GRIPPER)
        g->gripper = data[1];
    else if (code == SERVO_READ && bytes == 2)
        at = data[0], n = data[1];
    else if (code != SERVO_PING)
        return; /* as a servo does with what it does not know */
    if (at + n > GUARD_REGISTERS)
        return;
    reg[GUARD_REG_MODEL] = GUARD_MODEL & 0xff;
    reg[GUARD_REG_MODEL + 1] = GUARD_MODEL >> 8;
    reg[GUARD_REG_NUMBER] = GUARD_ID;
    reg[GUARD_REG_STATE] = g->state;
    reg[GUARD_REG_WHY] = g->why;
    reg[GUARD_REG_SERVO] = g->who;
    reg[GUARD_REG_LAST_WHY] = g->last_why;
    reg[GUARD_REG_LAST_SERVO] = g->last_who;
    for (uint8_t i = 0; i < g->known; i++) {
        reg[GUARD_REG_SERVOS] = (uint8_t)(reg[GUARD_REG_SERVOS] + g->servos[i].seen);
        reg[GUARD_REG_BEHIND] = (uint8_t)(reg[GUARD_REG_BEHIND] + (g->servos[i].behind && g->servos[i].wanted));
    }
    reg[GUARD_REG_SOCKETS] = g->sockets;
    reg[GUARD_REG_GRIPPER] = g->gripper;
    reg[GUARD_REG_MILLIVOLTS] = (uint8_t)g->mv;
    reg[GUARD_REG_MILLIVOLTS + 1] = (uint8_t)(g->mv >> 8);
    uint16_t amps = g->ma > 0 ? (uint16_t)(g->ma / 10) : 0;
    reg[GUARD_REG_CURRENT] = (uint8_t)amps;
    reg[GUARD_REG_CURRENT + 1] = (uint8_t)(amps >> 8);
    board_to_computer(out, servo_packet(out, GUARD_ID, 0, reg + at, n));
}

/* ------------------------------------------------- from the computer on */

static void take(guard *g, size_t n) {
    g->queued = (uint16_t)(g->queued - n);
    for (size_t i = 0; i < g->queued; i++)
        g->queue[i] = g->queue[i + n];
}

/* How many bytes at the head of the queue belong together, 0 if more has to come. */
static size_t packet_at_head(const guard *g, uint32_t now) {
    const uint8_t *q = g->queue;
    bool late = now - g->queued_at > 2000;
    if (q[0] != 0xff || (g->queued > 1 && q[1] != 0xff)) {
        /* No packet: passed on as it is, up to where one may begin. */
        size_t n = 1;
        while (n < g->queued && q[n] != 0xff)
            n++;
        return n;
    }
    if (g->queued > 2 && q[2] == 0xff)
        return 1; /* one too many before the head */
    if (g->queued >= 4 && g->queued >= q[3] + 4u)
        return q[3] + 4u;
    return late ? g->queued : 0;
}

/* Part of a packet that writes: `data` goes into the registers of `id` from `at` on. */
typedef struct {
    uint8_t id, at, bytes;
    uint8_t *data;
} written;

/* Those of the packet `q`, one after the other; `next` is 0 at the beginning. */
static bool writes(uint8_t *q, size_t n, size_t *next, written *w) {
    if ((q[4] == SERVO_WRITE || q[4] == SERVO_WRITE_LATER) && n > 7 && !*next) {
        *w = (written){q[2], q[5], (uint8_t)(n - 7), q + 6};
        *next = n;
        return true;
    }
    if (!*next)
        *next = 7;
    if (q[4] != SERVO_SYNC_WRITE || n < 9 || !q[6] || *next + 1 + q[6] > n - 1)
        return false;
    *w = (written){q[*next], q[5], q[6], q + *next + 1};
    *next += 1u + q[6];
    return true;
}

static bool covers(const written *w, uint8_t reg, uint8_t bytes) {
    return w->at <= reg && w->at + w->bytes >= reg + bytes;
}

static uint8_t sum_of(const uint8_t *q, size_t n) {
    uint8_t sum = 0;
    for (size_t i = 2; i < n - 1; i++)
        sum = (uint8_t)(sum + q[i]);
    return (uint8_t)~sum;
}

/* A goal in the same packet would switch it on again. */
static bool lets_go(const written *w) {
    return covers(w, SERVO_REG_TORQUE, 1) && w->data[SERVO_REG_TORQUE - w->at] != 1 && !covers(w, SERVO_REG_GOAL, 2);
}

/* A program takes its leave while the arm is held. It cannot know COMMAND_SINK: LeRobot tells one servo after the other
 * to let go. None of them hears it, but once all that hold have been named the arm sinks. */
static void takes_leave(guard *g, uint8_t *q, size_t n, uint32_t now) {
    if (q[4] == SERVO_WRITE_LATER || q[n - 1] != sum_of(q, n))
        return;
    written w;
    for (size_t next = 0; writes(q, n, &next, &w);)
        for (uint8_t i = 0; i < g->known; i++) {
            guard_servo *s = &g->servos[i];
            if (w.id != s->id && w.id != SERVO_EVERYBODY)
                continue;
            if (lets_go(&w))
                s->let_go = true;
            else if (covers(&w, SERVO_REG_TORQUE, 1) || covers(&w, SERVO_REG_GOAL, 2))
                s->let_go = false;
        }
    bool some = false;
    for (uint8_t i = 0; i < g->known; i++) {
        if (g->servos[i].torque && !g->servos[i].let_go)
            return;
        some |= g->servos[i].torque;
    }
    if (some)
        obey(g, COMMAND_SINK, now);
}

/* Puts the place that a servo may go to by now over the one that the program wants. False: not
 * known yet where it is, and the packet has to wait for the next one. */
static bool catches_up(guard *g, const written *w) {
    guard_servo *s = find(g, w->id);
    const bool loose = lets_go(w);
    if (w->id == SERVO_EVERYBODY) {
        bool behind = false;
        for (uint8_t i = 0; i < g->known; i++) {
            behind |= g->servos[i].behind;
            if (loose)
                g->servos[i].wanted = false;
        }
        return loose || !behind;
    }
    if (s && covers(w, SERVO_REG_TORQUE_LIMIT, 2))
        s->before = 0; /* the program has decided */
    if (!s || !s->behind)
        return true;
    if (covers(w, SERVO_REG_TORQUE, 1) && w->data[SERVO_REG_TORQUE - w->at] != 1)
        s->wanted = false; /* a goal would switch it on again */
    if (!covers(w, SERVO_REG_GOAL, 2))
        return true;
    if (!s->polled)
        return false;
    uint8_t *goal = w->data + SERVO_REG_GOAL - w->at;
    s->target = servo_signed(servo_word(goal));
    const int32_t way = s->target - s->sent;
    if (s->mode != SERVO_MODE_POSITION || (way <= WALK_NEAR && way >= -WALK_NEAR)) {
        s->behind = s->wanted = false;
        return true;
    }
    s->wanted = true;
    goal[0] = (uint8_t)as_word(s->sent);
    goal[1] = (uint8_t)(as_word(s->sent) >> 8);
    return true;
}

/* False: it must not reach the servos. */
static bool may_pass(guard *g, uint8_t *q, size_t n) {
    written w;
    if (q[n - 1] != sum_of(q, n))
        return true; /* no servo listens to it */
    for (size_t next = 0; writes(q, n, &next, &w);)
        if (covers(&w, SERVO_REG_BAUD, 1) && w.data[SERVO_REG_BAUD - w.at] != 0)
            return false; /* the board would never hear it again */
    bool may = true;
    for (size_t next = 0; writes(q, n, &next, &w);) {
        if (!covers(&w, SERVO_REG_ID, 1))
            meet(g, w.id); /* also of a program that only writes the servos are watched */
        may = catches_up(g, &w) && may;
    }
    q[n - 1] = sum_of(q, n);
    return may;
}

/* Those that are behind go on also if the program says nothing more. */
static void walk(guard *g, uint32_t now) {
    if (g->state != GUARD_RUN || g->asked != NOBODY || now - g->walked < WALK_MS * 1000u)
        return;
    g->walked = now;
    for (uint8_t i = 0; i < g->known; i++) {
        guard_servo *s = &g->servos[i];
        if (!s->behind || !s->wanted)
            continue;
        const int32_t way = s->target - s->sent;
        s->sent += way > WALK_STEPS ? WALK_STEPS : way < -WALK_STEPS ? -WALK_STEPS : way;
        s->behind = s->wanted = s->sent != s->target;
        tell(s->id, SERVO_REG_GOAL, as_word(s->sent));
    }
}

static bool moves_something(uint8_t code) {
    return code != SERVO_PING && code != SERVO_READ && code != SERVO_SYNC_READ;
}

static void forward(guard *g, uint32_t now) {
    if (!g->queued || g->asked != NOBODY)
        return;
    size_t n = packet_at_head(g, now);
    if (!n)
        return;
    uint8_t *q = g->queue;
    bool packet = n >= 6 && q[0] == 0xff && q[1] == 0xff && n == q[3] + 4u;
    uint8_t id = q[2], code = q[4], answers = 0;
    if (packet && id == GUARD_ID) {
        uint8_t copy[SERVO_PACKET];
        servo_reader r = {0};
        for (size_t i = 0; i < n; i++)
            if (servo_feed(&r, copy[i] = q[i]))
                answer(g, copy, now);
        take(g, n);
        return;
    }
    if (g->state != GUARD_RUN && (!packet || moves_something(code) || g->state == GUARD_OFF)) {
        if (packet && g->state == GUARD_HOLD)
            takes_leave(g, q, n, now);
        take(g, n);
        return;
    }
    if (packet && !may_pass(g, q, n)) {
        take(g, n);
        return;
    }
    if (packet && id == SERVO_EVERYBODY)
        answers = code == SERVO_PING ? 255 : code == SERVO_SYNC_READ && n > 8 ? (uint8_t)(n - 8) : 0;
    else if (packet)
        answers = 1;
    ask(g, q, n, answers ? COMPUTER : NOBODY, answers, now);
    /* They answer in turn, and the time of one that is not there passes in silence. */
    if (packet && id == SERVO_EVERYBODY)
        g->patience += code == SERVO_PING ? 254 * 570u : answers * (510u + (q[6] + 6u) * 10u);
    /* Whoever gets another number is no servo that was lost. It still answers with the old one. */
    g->renames = packet && code == SERVO_WRITE && q[5] <= SERVO_REG_ID && q[5] + n - 7u > SERVO_REG_ID;
    if (g->renames)
        forget(g, id);
    take(g, n);
}

/* ------------------------------------------------- questions of our own */

enum { POLL_AT = SERVO_REG_MODE, POLL_BYTES = SERVO_REG_CURRENT + 2 - SERVO_REG_MODE };

/* One that never answered is not asked for ever. */
static bool worth_asking(const guard_servo *s) {
    return s->seen || !silent(s);
}

static void poll(guard *g, uint32_t now) {
    if (g->asked != NOBODY || g->state == GUARD_OFF)
        return;
    uint8_t packet[8];
    for (uint8_t i = 0; i < g->known; i++)
        if (g->servos[i].to_hold) {
            ask(g, packet, servo_read(packet, g->servos[i].id, POLL_AT, POLL_BYTES), OURSELVES, 1, now);
            return;
        }
    for (uint8_t i = 1; i <= g->known && g->state == GUARD_HOLD; i++) {
        const uint8_t turn = (uint8_t)((g->next + i) % g->known);
        if (g->servos[turn].runs && !silent(&g->servos[turn])) {
            g->next = turn;
            ask(g, packet, servo_read(packet, g->servos[turn].id, POLL_AT, POLL_BYTES), OURSELVES, 1, now);
            return;
        }
    }
    if (now - g->polled < POLL_MS * 1000u)
        return;
    /* Who is there, also before a program asks, and whether it bears this supply. */
    if (g->find && now - g->supplied_at >= FIND_MS * 1000u) {
        g->polled = now;
        ask(g, packet, servo_read(packet, g->find, SERVO_REG_MOST_VOLTS, 1), OURSELVES, 1, now);
        g->find = g->find < FIND_LAST ? g->find + 1 : 0;
        return;
    }
    if (!g->known)
        return;
    /* One that did not answer is asked again at once. */
    guard_servo *s = &g->servos[g->next < g->known ? g->next : 0];
    if (g->next >= g->known || !(s->missed + s->damaged) || silent(s)) {
        for (uint8_t i = 0; i < g->known; i++) {
            g->next = (uint8_t)(g->next + 1 < g->known ? g->next + 1 : 0);
            if (worth_asking(&g->servos[g->next]))
                break;
        }
        s = &g->servos[g->next];
    }
    if (!worth_asking(s))
        return;
    g->polled = now;
    if (s->polled && !s->rated)
        ask(g, packet, servo_read(packet, s->id, SERVO_REG_MOST_VOLTS, 1), OURSELVES, 1, now);
    else
        ask(g, packet, servo_read(packet, s->id, POLL_AT, POLL_BYTES), OURSELVES, 1, now);
}

/* It holds what it held, or stops turning. In the other modes a goal is a distance or a voltage. */
static void rest(const guard_servo *s, int32_t place) {
    if (s->mode == SERVO_MODE_POSITION)
        tell(s->id, SERVO_REG_GOAL, as_word(place));
    else if (s->mode == SERVO_MODE_SPEED)
        tell(s->id, SERVO_REG_GOAL_SPEED, 0);
    else
        loosen(s->id);
}

/* One that is told to stay where it is seen runs on, for its electronics lead it by a ramp of their own, and is thrown
 * back. So the place goes with it as long as it goes the way it went, or the way it was about to go. */
static void settle(const guard *g, guard_servo *s, int32_t speed, uint32_t now) {
    const uint32_t gone = now - g->entered;
    const int32_t at = servo_signed(s->position), ahead = servo_signed(s->goal) - at;
    const int8_t way = speed > SETTLED ? 1 : speed < -SETTLED ? -1 : 0;
    if (s->to_hold) {
        s->runs = way ? way : ahead > 0 ? 1 : -1;
        rest(s, s->place = at);
        return;
    }
    if ((at - s->place) * s->runs > 0)
        rest(s, s->place = at);
    if (gone > RUNS_MOST_MS * 1000u || (way != s->runs && gone > RUNS_LEAST_MS * 1000u))
        s->runs = 0;
}

static void learn(guard *g, const uint8_t *packet, uint32_t now) {
    see(g, g->asked_id);
    guard_servo *s = find(g, g->asked_id);
    if (!s)
        return;
    if (servo_bytes(packet) == 1) {
        s->rated = true;
        s->missed = s->damaged = 0;
        if (servo_data(packet)[0] * 100 < g->mv && !g->high_since)
            cut(g, WHY_RATING, s->id, now);
        return;
    }
    if (servo_bytes(packet) != POLL_BYTES)
        return;
    const uint8_t *reg = servo_data(packet) - POLL_AT;
    int32_t amps = servo_signed(servo_word(reg + SERVO_REG_CURRENT));
    s->polled = true;
    s->mode = reg[SERVO_REG_MODE];
    s->torque = reg[SERVO_REG_TORQUE] == 1;
    s->limit = servo_word(reg + SERVO_REG_TORQUE_LIMIT);
    s->position = servo_word(reg + SERVO_REG_POSITION);
    s->goal = servo_word(reg + SERVO_REG_GOAL);
    if (!s->wanted)
        s->sent = servo_signed(s->position);
    s->temperature = reg[SERVO_REG_TEMPERATURE];
    s->faults = servo_code(packet);
    s->moving = reg[SERVO_REG_MOVING];
    s->ma = (uint16_t)((amps < 0 ? -amps : amps) * 13 / 2);
    s->missed = s->damaged = 0;
    if (g->state == GUARD_HOLD && (s->to_hold ? s->torque || s->grips : s->runs))
        settle(g, s, servo_signed(servo_word(reg + SERVO_REG_SPEED)), now);
    s->to_hold = s->grips = false;
    since(&s->strong_since, s->ma > (s->id == g->gripper ? GRIP_MA : SERVO_MA), now);
    ease(g, s, now);
    about_servo(g, s, now);
}

static void give_up(guard *g, uint32_t now) {
    guard_servo *s = g->asked == OURSELVES ? find(g, g->asked_id) : NULL;
    g->asked = NOBODY;
    if (!s)
        return;
    /* What arrives when only one talks is an answer that somebody else has talked into. */
    uint8_t *count = g->heard ? &s->damaged : &s->missed;
    if (*count < BROKEN)
        ++*count;
    if (s->missed + s->damaged >= BROKEN)
        s->to_hold = false; /* it hears nothing either */
    about_servo(g, s, now);
}

/* --------------------------------------------------------- what is called */

void guard_start(guard *g, bool again, uint32_t now) {
    *g = (guard){.polled = now, .walked = now, .sockets = 1, .gripper = GRIPPER, .stopped = again};
    enter(g, GUARD_OFF, now);
    board_second_switch(false);
    if (again)
        blame(g, WHY_RESTART, 0);
}

bool guard_has_room(const guard *g) {
    return g->queued < GUARD_QUEUE;
}

void guard_from_computer(guard *g, uint8_t byte, uint32_t now) {
    if (!guard_has_room(g))
        return;
    g->queue[g->queued++] = byte;
    g->queued_at = now;
}

void guard_from_bus(guard *g, uint8_t byte, uint32_t now) {
    if (g->asked != OURSELVES)
        board_to_computer(&byte, 1);
    if (g->asked == NOBODY) {
        if (servo_feed(&g->reader, byte))
            unasked(g, servo_id(g->reader.bytes), now);
        return;
    }
    g->asked_at = now;
    g->heard = true;
    if (!servo_feed(&g->reader, byte))
        return;
    if (g->asked == OURSELVES && servo_id(g->reader.bytes) != g->asked_id) {
        unasked(g, servo_id(g->reader.bytes), now); /* and the right one may still come */
        return;
    }
    if (g->asked == OURSELVES)
        learn(g, g->reader.bytes, now);
    else if (!g->renames)
        see(g, servo_id(g->reader.bytes));
    if (g->answers != 255 && --g->answers == 0)
        g->asked = NOBODY;
}

void guard_supply(guard *g, uint32_t mv, int32_t ma, uint32_t now) {
    static const int64_t WINDOW_US = CONTACT_MS * 1000;
    const uint32_t gap = now - g->measured_at;
    if (g->measured && gap < 100000)
        g->square += ((int64_t)ma * ma - g->square) * gap / WINDOW_US;
    g->measured_at = now;
    g->measured = true;
    g->mv = (uint16_t)(mv < 65535 ? mv : 65535);
    g->ma = ma;
    since(&g->low_since, mv < SUPPLY_LOW_MV, now);
    since(&g->high_since, mv > SUPPLY_HIGH_MV, now);
    since(&g->strong_since, ma > RAIL_MA, now);
    since(&g->good_since, mv >= SUPPLY_BACK_MV && mv <= SUPPLY_HIGH_MV, now);
    since(&g->gone_since, mv < SUPPLY_GONE_MV, now);
    since(&g->weak_since, mv >= SUPPLY_GONE_MV && mv < SUPPLY_BACK_MV, now);
    since(&g->leaks_since, g->state == GUARD_OFF && ma > LEAK_MA && past(stamp(g->entered), LEAK_MS / 2, now), now);
    if (ma > BREAKS_DOWN_MA)
        g->drew_at = stamp(now);
    else if (past(g->drew_at, 1000, now))
        g->drew_at = 0;
    about_supply(g, g->state != GUARD_OFF, now);
}

void guard_supply_unknown(guard *g, uint32_t now) {
    g->measured = false;
    g->good_since = 0;
    if (g->state == GUARD_RUN)
        hold(g, WHY_BUS, 0, now);
    else if (g->state == GUARD_OFF && g->why == WHY_NOTHING)
        blame(g, WHY_BUS, 0);
}

void guard_short(guard *g, uint32_t now) {
    if (g->state != GUARD_OFF)
        cut(g, WHY_SHORT, 0, now);
}

void guard_button(guard *g, uint32_t now) {
    if (g->state == GUARD_RUN)
        hold(g, WHY_ASKED, 0, now);
    else
        clear(g, now);
}

void guard_second(guard *g, bool through, uint32_t now) {
    g->two = true;
    since(&g->through_since, through, now);
    since(&g->parted_since, !through, now);
}

void guard_step(guard *g, bool stop_ok, bool computer, uint32_t now) {
    if (stop_ok != g->stop_ok || !g->chain_since)
        g->chain_since = stamp(now);
    g->stop_ok = stop_ok;
    about_second(g, now);
    /* The hardware has taken the supply away already. */
    if (!stop_ok && (g->state != GUARD_OFF || (g->why != WHY_STOP && !unsafe(g))))
        cut(g, WHY_STOP, 0, now);

    if (g->computer && !computer && g->state == GUARD_RUN)
        for (uint8_t i = 0; i < g->known; i++)
            if (g->servos[i].moving && g->state == GUARD_RUN)
                hold(g, WHY_COMPUTER, 0, now);
    g->computer = computer;

    const bool closed = stop_ok && (!g->two || (g->trusted && g->through_since));
    if (g->state == GUARD_OFF && g->why == WHY_NOTHING && closed && !g->leaks_since &&
        past(g->good_since, SETTLE_MS, now)) {
        enter(g, GUARD_RUN, now);
        board_servo_supply(true);
        g->supplied_at = now;
        g->find = 1;
    }
    /* The supply is back. */
    if (g->state == GUARD_OFF && g->lost && closed && !g->leaks_since && past(g->good_since, SETTLE_MS, now)) {
        enter(g, GUARD_HOLD, now);
        board_servo_supply(true);
        g->supplied_at = now;
        g->find = 1;
        g->lost = false;
        g->regrips = true;
    }
    if (g->state == GUARD_HOLD && g->regrips && now - g->supplied_at >= FIND_MS * 1000u)
        regrip(g);
    if (g->state == GUARD_HOLD &&
        ((past(stamp(g->entered), HOLD_MS, now) && gets_worse(g)) || past(stamp(g->entered), HOLD_MOST_MS, now)))
        enter(g, GUARD_SINK, now);
    if (g->state == GUARD_SINK && g->asked == NOBODY && now - g->stepped >= 50000) {
        g->stepped = now;
        weaken(g, now);
        if (now - g->entered >= SINK_MS * 1000u)
            enter(g, GUARD_OFF, now);
    }

    /* A program that asks again has given up waiting. */
    uint32_t patience = g->queued ? ANSWER_US : g->patience;
    if (g->asked != NOBODY && (int32_t)(now - g->asked_at - patience) > 0)
        give_up(g, now);
    walk(g, now);
    forward(g, now);
    poll(g, now);
}
