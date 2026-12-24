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

static void meet(guard *g, uint8_t id) {
    if (id < SERVO_EVERYBODY && id != GUARD_ID && !find(g, id) && g->known < GUARD_SERVOS)
        g->servos[g->known++] = (guard_servo){.id = id};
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
    g->state = state;
    g->entered = g->stepped = now;
    if (state == GUARD_OFF) {
        board_servo_supply(false);
        g->known = 0;
        g->good_since = 0;
    }
}

static void blame(guard *g, guard_why why, uint8_t who) {
    g->why = why;
    g->who = who;
    /* A missing supply is no event: that is how the board starts, and how it ends. */
    if (why != WHY_NOTHING && (g->state != GUARD_OFF || why != WHY_LOW)) {
        g->last_why = why;
        g->last_who = who;
        g->to_remember = true;
    }
}

/* The same packet as for many, for nobody answers to that. */
static void tell(uint8_t id, uint8_t at, uint16_t word) {
    uint8_t packet[SERVO_PACKET], data[2] = {(uint8_t)word, (uint8_t)(word >> 8)};
    board_to_bus(packet, servo_sync_write(packet, &id, 1, at, data, 2));
}

static void weaken(guard *g, uint32_t now) {
    uint32_t gone = (now - g->entered) / 1000;
    uint16_t left = gone >= SINK_MS ? 0 : (uint16_t)(1000 - gone * 1000 / SINK_MS);
    for (uint8_t i = 0; i < g->known; i++)
        if (g->servos[i].torque)
            tell(g->servos[i].id, SERVO_REG_TORQUE_LIMIT, left);
}

/* Where a servo is it has to be asked first, for the last answer is up to a round of questions old,
 * and an arm that jumps back by that is not at rest. poll() and learn() do it, one after the other. */
static void hold(guard *g, guard_why why, uint8_t who, uint32_t now) {
    blame(g, why, who);
    if (g->state != GUARD_RUN)
        return;
    enter(g, GUARD_HOLD, now);
    for (uint8_t i = 0; i < g->known; i++)
        g->servos[i].to_hold = true;
}

static void cut(guard *g, guard_why why, uint8_t who, uint32_t now) {
    blame(g, why, who);
    enter(g, GUARD_OFF, now);
}

/* --------------------------------------------------------- what is wrong */

static void about_supply(guard *g, bool on, uint32_t now) {
    if (past(g->short_since, RAIL_SHORT_MS, now))
        cut(g, WHY_SHORT, 0, now);
    else if (past(g->gone_since, SUPPLY_LOW_MS, now) && (g->why == WHY_LOW || (on && g->why == WHY_NOTHING))) {
        /* Unplugged. Plugged in again it starts again, as if USB did not keep the board awake. */
        enter(g, GUARD_OFF, now);
        g->why = WHY_NOTHING;
    } else if (past(g->high_since, SUPPLY_HIGH_MS, now) && (on || g->why == WHY_NOTHING))
        cut(g, WHY_HIGH, 0, now);
    else if (g->state == GUARD_RUN && past(g->strong_since, RAIL_MS, now))
        hold(g, WHY_CURRENT, 0, now);
    else if (g->state == GUARD_RUN && past(g->low_since, SUPPLY_LOW_MS, now))
        hold(g, WHY_LOW, 0, now);
}

static void about_servo(guard *g, const guard_servo *s, uint32_t now) {
    /* Without a good supply they say all sorts of things: that is judged by itself. */
    if (g->state != GUARD_RUN || g->low_since || g->high_since)
        return;
    if (s->missed + s->damaged >= BROKEN)
        hold(g, s->damaged > s->missed ? WHY_GARBLED : WHY_LOST, s->id, now);
    else if (s->temperature >= SERVO_HOT)
        hold(g, WHY_HOT, s->id, now);
    else if (past(s->strong_since, SERVO_MS, now))
        hold(g, WHY_BLOCKED, s->id, now);
    else if (s->faults)
        hold(g, WHY_FAULT, s->id, now);
}

/* Rest alone does not help: whoever goes on in GUARD_HOLD gets warmer or takes the supply down. */
static bool gets_worse(const guard *g) {
    if (g->why == WHY_CURRENT || g->why == WHY_LOW || g->why == WHY_HOT || g->why == WHY_BLOCKED)
        for (uint8_t i = 0; i < g->known; i++)
            if (g->servos[i].temperature >= SERVO_HOT || g->servos[i].strong_since)
                return true;
    return (g->why == WHY_CURRENT && g->strong_since) || (g->why == WHY_LOW && g->low_since);
}

static void clear(guard *g, uint32_t now) {
    if (g->state == GUARD_SINK)
        return; /* first it comes to rest */
    if (g->state == GUARD_HOLD)
        enter(g, GUARD_RUN, now);
    g->why = WHY_NOTHING;
    g->who = 0;
    for (uint8_t i = g->known; i--;) {
        guard_servo *s = &g->servos[i];
        /* If it is there after all, it is met again when the computer talks to it. */
        if (s->missed + s->damaged >= BROKEN)
            forget(g, s->id);
        else
            *s = (guard_servo){.id = s->id, .torque = s->torque, .position = s->position};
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
    reg[GUARD_REG_SERVOS] = g->known;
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

static bool moves_something(uint8_t code) {
    return code != SERVO_PING && code != SERVO_READ && code != SERVO_SYNC_READ;
}

static void forward(guard *g, uint32_t now) {
    if (!g->queued || g->asked != NOBODY)
        return;
    size_t n = packet_at_head(g, now);
    if (!n)
        return;
    const uint8_t *q = g->queue;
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

enum { POLL_AT = SERVO_REG_TORQUE, POLL_BYTES = SERVO_REG_CURRENT + 2 - SERVO_REG_TORQUE };

static void poll(guard *g, uint32_t now) {
    if (g->asked != NOBODY || !g->known || g->state == GUARD_OFF)
        return;
    uint8_t packet[8];
    for (uint8_t i = 0; i < g->known; i++)
        if (g->servos[i].to_hold) {
            ask(g, packet, servo_read(packet, g->servos[i].id, POLL_AT, POLL_BYTES), OURSELVES, 1, now);
            return;
        }
    if (now - g->polled < POLL_MS * 1000u)
        return;
    g->polled = now;
    /* One that did not answer is asked again at once. */
    if (g->next >= g->known || !(g->servos[g->next].missed + g->servos[g->next].damaged) ||
        g->servos[g->next].missed + g->servos[g->next].damaged >= BROKEN)
        g->next = (uint8_t)(g->next + 1 < g->known ? g->next + 1 : 0);
    ask(g, packet, servo_read(packet, g->servos[g->next].id, POLL_AT, POLL_BYTES), OURSELVES, 1, now);
}

static void learn(guard *g, const uint8_t *packet, uint32_t now) {
    guard_servo *s = find(g, servo_id(packet));
    if (!s || servo_id(packet) != g->asked_id || servo_bytes(packet) != POLL_BYTES)
        return;
    const uint8_t *reg = servo_data(packet) - POLL_AT;
    int32_t amps = servo_signed(servo_word(reg + SERVO_REG_CURRENT));
    s->torque = reg[SERVO_REG_TORQUE] == 1;
    s->position = servo_word(reg + SERVO_REG_POSITION);
    s->temperature = reg[SERVO_REG_TEMPERATURE];
    s->faults = servo_code(packet);
    s->moving = reg[SERVO_REG_MOVING];
    s->ma = (uint16_t)((amps < 0 ? -amps : amps) * 13 / 2);
    s->missed = s->damaged = 0;
    if (s->to_hold && s->torque)
        tell(s->id, SERVO_REG_GOAL, s->position);
    s->to_hold = false;
    since(&s->strong_since, s->ma > SERVO_MA, now);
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

void guard_start(guard *g, guard_why last_why, uint8_t last_who, uint32_t now) {
    *g = (guard){.last_why = last_why, .last_who = last_who, .polled = now};
    enter(g, GUARD_OFF, now);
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
    if (g->asked == NOBODY)
        return;
    g->asked_at = now;
    g->heard = true;
    if (!servo_feed(&g->reader, byte))
        return;
    if (g->asked == OURSELVES)
        learn(g, g->reader.bytes, now);
    else if (!g->renames)
        meet(g, servo_id(g->reader.bytes));
    if (g->answers != 255 && --g->answers == 0)
        g->asked = NOBODY;
}

void guard_supply(guard *g, uint32_t mv, int32_t ma, uint32_t now) {
    g->measured = true;
    g->mv = (uint16_t)(mv < 65535 ? mv : 65535);
    g->ma = ma;
    since(&g->low_since, mv < SUPPLY_LOW_MV, now);
    since(&g->high_since, mv > SUPPLY_HIGH_MV, now);
    since(&g->strong_since, ma > RAIL_MA, now);
    since(&g->short_since, ma > RAIL_SHORT_MA, now);
    since(&g->good_since, mv >= SUPPLY_BACK_MV && mv <= SUPPLY_HIGH_MV, now);
    since(&g->gone_since, mv < SUPPLY_GONE_MV, now);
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

void guard_button(guard *g, uint32_t now) {
    if (g->state == GUARD_RUN)
        hold(g, WHY_ASKED, 0, now);
    else
        clear(g, now);
}

void guard_step(guard *g, bool stop_ok, bool computer, uint32_t now) {
    g->stop_ok = stop_ok;
    /* The hardware has taken the supply away already. */
    if (!stop_ok && (g->state != GUARD_OFF || g->why != WHY_STOP))
        cut(g, WHY_STOP, 0, now);

    if (g->computer && !computer && g->state == GUARD_RUN)
        for (uint8_t i = 0; i < g->known; i++)
            if (g->servos[i].moving && g->state == GUARD_RUN)
                hold(g, WHY_COMPUTER, 0, now);
    if (computer && g->state == GUARD_HOLD && g->why == WHY_COMPUTER)
        clear(g, now);
    g->computer = computer;

    if (g->state == GUARD_OFF && g->why == WHY_NOTHING && stop_ok && past(g->good_since, SETTLE_MS, now)) {
        enter(g, GUARD_RUN, now);
        board_servo_supply(true);
    }
    if (g->state == GUARD_HOLD && past(stamp(g->entered), HOLD_MS, now) && gets_worse(g))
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
    forward(g, now);
    poll(g, now);

    if (g->to_remember && g->state != GUARD_RUN && g->asked == NOBODY) {
        g->to_remember = false;
        board_remember(g->last_why, g->last_who);
    }
}
