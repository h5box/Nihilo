/* The computer as the board feels it: a load on 5 V that dies when they sag, a serial port, a sound output.
 *
 * With `program` at 0 the console is the serial port, byte for byte: that is where a real program is joined on.
 * With `program` at 1 it does what duck2/program.py does, at the same times, and says in words what it notices.
 * Left out: how long the computer takes to start, its own converters, and everything that software does. */
#include "nh_model.h"

#define BIT 1000000u /* ps: 1 Mbit/s */
#define SERVOS 14
enum { WRITE = 3, SYNC_READ = 0x82, SYNC_WRITE = 0x83, EVERYBODY = 254 };
enum { HELLO, GOALS, QUESTION, ANSWERS };
#define LEFT_ENDS 5
#define RIGHT_ENDS 10

typedef struct {
    uint32_t starts; /* kept while it is off */
    uint8_t out[1024];
    uint16_t head, tail;
    uint8_t in[256];
    uint16_t n;
    nh_time next, swings, asked, last;
    uint32_t slowest;                   /* us from the question to the last of the answers, at most */
    uint8_t phase, servo, step, writes; /* writes: the servo that is told register 85 once more */
    uint8_t loose;                      /* so many have been told to go loose */
    uint16_t silent, missing, told, forgot;
    double swing;
    bool runs, has[SERVOS], playing, said_all, placed;
    int goal[SERVOS];
    double was[SERVOS];
    uint32_t cycles, good, tone, jerks;
} pi;

/* The pose in which the duck begins, in steps of the servos */
static const int start[SERVOS] = {2049, 2083, 1637, 2940, 1537, 2046, 2006, 2462, 2947, 1529, 2048, 2048, 2048, 2048};
static const uint8_t hello[5][2] = {{55, 0}, {21, 22}, {85, 0}, {41, 0}, {55, 1}};

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}
static void number(nh_part *p, unsigned n) {
    char digits[10];
    int k = 0;
    do
        digits[k++] = (char)('0' + n % 10);
    while (n /= 10);
    while (k)
        nh_console(p, (uint8_t)digits[--k]);
}

static void more(nh_part *p, pi *s) {
    while (s->head != s->tail && nh_can_send(p, PORT_SERIAL)) {
        nh_msg m = nh_character(s->out[s->tail++ % 1024], BIT);
        nh_send(p, PORT_SERIAL, &m);
    }
}
static void put(pi *s, uint8_t byte) {
    s->out[s->head++ % 1024] = byte;
}
static void packet(nh_part *p, pi *s, uint8_t id, uint8_t code, const uint8_t *data, int n) {
    uint8_t sum = (uint8_t)(id + n + 2 + code);
    put(s, 0xff), put(s, 0xff), put(s, id), put(s, (uint8_t)(n + 2)), put(s, code);
    for (int i = 0; i < n; i++)
        put(s, data[i]), sum = (uint8_t)(sum + data[i]);
    put(s, (uint8_t)~sum);
    more(p, s);
}

/* Where the answer of a servo with n bytes stands in what has been heard, or -1 */
static int found(const pi *s, uint8_t id, int n) {
    for (int at = 0; at + 6 + n <= s->n; at++) {
        const uint8_t *a = s->in + at;
        if (a[0] != 0xff || a[1] != 0xff || a[2] != id || a[3] != n + 2)
            continue;
        uint8_t sum = 0;
        for (int i = 2; i < 5 + n; i++)
            sum = (uint8_t)(sum + a[i]);
        return (uint8_t)~sum == a[5 + n] ? at + 5 : -1; /* as program.py: the first that looks like it counts */
    }
    return -1;
}

/* sin(2 pi t) to 1 part in 1000, for t from 0 to 1 */
static double wave(double t) {
    double x = t < 0.5 ? t : t - 0.5, y = 16 * x * (0.5 - x);
    y = y * (0.775 + 0.225 * y);
    return t < 0.5 ? y : -y;
}

static void limb(nh_part *p, const char *name, uint16_t missing, int from, int to) {
    uint16_t mask = (uint16_t)(((1u << (to - from)) - 1) << from);
    if (!(missing & mask))
        return;
    say(p, name);
    say(p, " misses");
    for (int i = from; i < to; i++)
        if (missing >> i & 1)
            nh_console(p, ' '), number(p, (unsigned)i + 1);
    say(p, "\r\n");
}

/* Register 40 of all is 0 from now on: at once, or one a round, and each has to answer. */
static void let_go(nh_part *p, pi *s, bool at_once) {
    uint8_t all[2 + 2 * SERVOS] = {40, 1}, one[2] = {40, 0};
    if (s->loose == SERVOS)
        return;
    if (!s->loose)
        say(p, "lets go of all joints\r\n");
    if (at_once) {
        for (int i = 0; i < SERVOS; i++)
            all[2 + 2 * i] = (uint8_t)(i + 1);
        packet(p, s, EVERYBODY, SYNC_WRITE, all, sizeof all);
        s->loose = SERVOS;
    } else {
        packet(p, s, ++s->loose, WRITE, one, 2);
    }
}

static void goals(nh_part *p, pi *s) {
    uint8_t d[2 + 3 * SERVOS] = {42, 2};
    double lets_go = nh_stimulus(p, STIM_LETS_GO);
    if (lets_go > 0.5) {
        let_go(p, s, lets_go < 1.5);
        return;
    }
    s->loose = 0;
    /* It begins in the middle and comes to rest within a second: goals of a walk do not jump. */
    double far = nh_stimulus(p, STIM_SWING);
    if (s->swing == 0)
        s->swings = nh_now(p);
    s->swing = far < s->swing - 2 ? s->swing - 2 : far;
    double t = (double)(nh_now(p) - s->swings) / (2.0 * NH_S);
    double swing = s->swing * wave(t - (double)(uint64_t)t) * 4096 / 360;
    for (int i = 0; i < SERVOS; i++) {
        int goal = s->goal[i] = start[i] + (int)(i < RIGHT_ENDS ? swing : swing / 4); /* a neck nods */
        d[2 + 3 * i] = (uint8_t)(i + 1);
        d[3 + 3 * i] = (uint8_t)goal;
        d[4 + 3 * i] = (uint8_t)(goal >> 8);
    }
    packet(p, s, EVERYBODY, SYNC_WRITE, d, sizeof d);
}

static void judge(nh_part *p, pi *s) {
    uint16_t missing = 0;
    bool placed = true;
    for (int i = 0; i < SERVOS; i++) {
        int at = found(s, (uint8_t)(i + 1), 4);
        if (at < 0) {
            missing |= (uint16_t)(1u << i);
            s->has[i] = placed = false;
            continue;
        }
        int off = (s->in[at] | s->in[at + 1] << 8) - s->goal[i];
        placed &= off < 80 && off > -80;
        double now = (s->in[at] | s->in[at + 1] << 8) * 360.0 / 4096;
        double speed = s->has[i] ? (now - s->was[i]) * 50 : 0;
        if ((speed > nh_stimulus(p, STIM_QUICKEST) || -speed > nh_stimulus(p, STIM_QUICKEST)) && s->jerks < 20) {
            s->jerks++;
            say(p, "jerk of joint "), number(p, (unsigned)i + 1), say(p, ": ");
            number(p, (unsigned)(speed < 0 ? -speed : speed)), say(p, " degrees/s\r\n");
        }
        s->was[i] = now, s->has[i] = true;
    }
    if (placed != s->placed)
        say(p, placed ? "every joint within 7 degrees of its goal\r\n" : "joints are away from their goals\r\n");
    s->placed = placed;
    s->cycles++;
    s->good += !missing;
    uint32_t us = (uint32_t)((s->last - s->asked) / NH_US);
    if (!missing && us > s->slowest)
        s->slowest = us;
    if (missing != s->told || (!missing && !s->said_all)) {
        s->told = missing, s->said_all = !missing;
        if (!missing)
            say(p, "all 14 in 10 ms\r\n");
        limb(p, "left", missing, 0, LEFT_ENDS), limb(p, "right", missing, LEFT_ENDS, RIGHT_ENDS),
            limb(p, "neck", missing, RIGHT_ENDS, SERVOS);
    }
    s->forgot |= missing;
    if (s->cycles % 50 == 0)
        number(p, s->good), say(p, " of "), number(p, s->cycles), say(p, " complete, the last answer after "),
            number(p, s->slowest), say(p, " us at most\r\n");
}

static void go(nh_part *p, pi *s) {
    switch (s->phase) {
    case HELLO:
        if (s->step || s->servo) { /* the answer to the write before */
            uint8_t last = (uint8_t)(s->step ? s->servo : s->servo - 1);
            if (found(s, (uint8_t)(last + 1), 0) < 0)
                s->silent |= (uint16_t)(1u << last);
        }
        s->n = 0;
        if (s->servo == SERVOS) {
            say(p, s->silent ? "hello: some are silent\r\n" : "hello: all are there\r\n");
            limb(p, "left", s->silent, 0, LEFT_ENDS), limb(p, "right", s->silent, LEFT_ENDS, RIGHT_ENDS),
                limb(p, "neck", s->silent, RIGHT_ENDS, SERVOS);
            s->phase = GOALS;
            s->next = nh_now(p);
            return;
        }
        packet(p, s, (uint8_t)(s->servo + 1), WRITE, hello[s->step], 2);
        if (++s->step == 5)
            s->step = 0, s->servo++;
        s->next += 4 * NH_MS;
        return;
    case GOALS:
        goals(p, s);
        s->phase = QUESTION, s->next += 10 * NH_MS;
        return;
    case QUESTION: {
        uint8_t d[2 + SERVOS] = {56, 4};
        for (int i = 0; i < SERVOS; i++)
            d[2 + i] = (uint8_t)(i + 1);
        if (s->writes && found(s, s->writes, 0) >= 0) {
            s->forgot &= (uint16_t) ~(1u << (s->writes - 1));
            if (!s->forgot)
                say(p, "every servo knows again how to move\r\n");
        }
        s->writes = 0;
        s->n = 0;
        s->asked = nh_now(p);
        packet(p, s, EVERYBODY, SYNC_READ, d, sizeof d);
        s->phase = ANSWERS, s->next += 10 * NH_MS;
        return;
    }
    default:
        judge(p, s);
        goals(p, s);
        /* A servo that was silent and answers again has forgotten register 85: one of them is told after each goals. */
        for (int i = SERVOS - 1; i >= 0; i--)
            if (s->forgot >> i & 1 && found(s, (uint8_t)(i + 1), 4) >= 0)
                s->writes = (uint8_t)(i + 1);
        if (s->writes) {
            const uint8_t d[2] = {85, 0};
            packet(p, s, s->writes, WRITE, d, 2);
        }
        s->phase = QUESTION, s->next += 10 * NH_MS;
    }
}

#define RATE 48000
static void sound(nh_part *p, pi *s) {
    while (s->playing && nh_can_send(p, PORT_SOUND)) {
        double y = 0.35 * wave(s->tone++ % 48 / 48.0);
        uint32_t v = (uint32_t)(int32_t)(y * 2147483647.0);
        nh_msg m = nh_sound_frame(v, v, 32, 325521);
        nh_send(p, PORT_SOUND, &m);
    }
}

static void plan(nh_part *p, pi *s) {
    nh_wake_at(p, s->runs ? s->next : NH_NEVER);
}

static void begin(nh_part *p, pi *s) {
    bool runs = nh_stimulus(p, STIM_PROGRAM) > 0.5;
    if (runs && !s->runs) {
        s->phase = HELLO, s->servo = s->step = s->writes = 0, s->silent = s->forgot = 0,
        s->said_all = s->placed = false, s->told = 0;
        s->next = nh_now(p);
        for (int i = 0; i < SERVOS; i++)
            s->has[i] = false;
        say(p, "program starts\r\n");
    }
    s->runs = runs;
    bool plays = nh_stimulus(p, STIM_QUACK) > 0.5;
    nh_drive(p, PIN_GPIO4, plays ? NH_HIGH : NH_LOW);
    if (plays && !s->playing) {
        s->playing = true;
        sound(p, s);
    }
    s->playing = plays;
    nh_load(p, PIN_5V, nh_stimulus(p, STIM_AMPS));
    plan(p, s);
}

static void power(nh_part *p, void *state, bool on) {
    pi *s = state;
    if (!on)
        return;
    if (s->starts++)
        say(p, "\r\nRESTART: 5 V were gone\r\n");
    nh_drive(p, PIN_GPIO14, NH_HIGH);
    nh_pull(p, PIN_GPIO15, NH_HIGH);
    nh_listen(p, PORT_SERIAL, &(nh_msg){.bit_ps = BIT, .bits = 8});
    begin(p, s);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    begin(p, state);
}
static void wake(nh_part *p, void *state) {
    pi *s = state;
    if (s->runs && nh_now(p) >= s->next)
        go(p, s);
    plan(p, s);
}
static void console(nh_part *p, void *state, uint8_t byte) {
    pi *s = state;
    if (s->runs)
        return;
    put(s, byte);
    more(p, s);
}
static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)m, (void)good;
    if (port == PORT_SERIAL)
        more(p, state);
    else
        sound(p, state);
}
static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    pi *s = state;
    if (port != PORT_SERIAL)
        return;
    if (!s->runs) {
        if (!(m->flags & NH_BAD))
            nh_console(p, m->data[0]);
    } else if (s->n < sizeof s->in) {
        s->last = nh_now(p);
        s->in[s->n++] = m->flags & NH_BAD ? (uint8_t)~m->data[0] : m->data[0];
    }
}

const nh_model pi_zero = {
    .name = "Raspberry Pi Zero 2 W",
    .state_size = sizeof(pi),
    .keeps = sizeof(uint32_t),
    .power = power,
    .stimulus = stimulus,
    .wake = wake,
    .console = console,
    .sent = sent,
    .heard = heard,
};
