#include "bench.h"

#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define ONES(n) ((1u << (n)) - 1)
enum { MAX_PINS = 64, MAX_VALUES = 512, MAX_TEXT = 65536 };

struct nh_part {
    bench *b;
};

/* A port that carries messages */
enum { MAX_PORTS = NH_CHIP_PORT + NH_CHIP_PORTS };
typedef struct talker {
    nh_wire kind; /* NH_NO_PORT: no pins are known */
    int pins[4];
    bool listens;
    bool heard; /* what nh_hearing() says */
    nh_msg as;
    nh_when word; /* of a target */
    nh_time settles;
    uint32_t before, out;
    nh_msg queue[NH_QUEUE];
    int queued;
    bool sending;
    nh_time begun;
    int step; /* bits that have begun; with SPI edges of the clock */
    uint32_t answer;
    bool hears; /* a character comes in, since `start` */
    nh_time start;
    int taken;
    uint32_t got;
} talker;

typedef struct bench_shaft {
    nh_time at;
    double angle, speed, torque, inertia, dry, viscous, low, high;
    bool stops;
} bench_shaft;

struct bench {
    nh_part part;
    const nh_model *m;
    void *state;
    bool on;
    nh_time now, wake;
    uint64_t which;
    int pins;
    nh_out wire[MAX_PINS], drive[MAX_PINS], pull[MAX_PINS];
    bool hears_pulses[MAX_PINS];
    bench_train train[MAX_PINS];
    bool hangs[MAX_PINS], pulled_up[MAX_PINS], level[MAX_PINS], told[MAX_PINS];
    double volts[MAX_PINS], load[MAX_PINS];
    double param[MAX_VALUES], stimulus[MAX_VALUES], tuned[MAX_VALUES], leans[MAX_VALUES], amps[MAX_VALUES];
    bench_shaft shaft[MAX_PINS];
    double ambient;
    bool settling;
    int moves;  /* of the state, one for each call of the model */
    int stays;  /* so many calls yet before it moves */
    int seldom; /* calls from one move to the next, 0 for a move with each */
    bool fixed; /* it stays where it is: translated code is under way */
    int edges, room, faults;
    bench_edge *edge;
    uint8_t *pixels;
    talker talker[MAX_PORTS];
    nh_out sends[MAX_PINS]; /* a message under way, which goes before `drive` */
    char said[MAX_TEXT], log[MAX_TEXT];
    uint8_t aired[NH_RADIO_BYTES];
    size_t air; /* bytes of the last packet */
};

bench *bench_new(const nh_model *m, int pins) {
    bench *b = calloc(1, sizeof *b);
    b->part.b = b;
    b->m = m;
    b->pins = pins;
    b->wake = NH_NEVER;
    b->ambient = 25;
    for (int i = 0; i < MAX_VALUES; i++)
        b->stimulus[i] = b->tuned[i] = NAN;
    for (int i = 0; i < MAX_PINS; i++)
        b->volts[i] = NAN;
    b->state = calloc(1, m->state_size + 1);
    return b;
}

void bench_free(bench *b) {
    free(b->state);
    free(b->edge);
    free(b->pixels);
    free(b);
}

void bench_moves_every(bench *b, int calls) {
    b->seldom = calls - 1;
}

/* The state at a new address, the old one spoiled. */
static void *moved(bench *b) {
    b->moves++;
    if (b->fixed || b->stays-- > 0)
        return b->state;
    b->stays = b->seldom;
    void *next = malloc(b->m->state_size + 1);
    memcpy(next, b->state, b->m->state_size);
    memset(b->state, 0xa5, b->m->state_size);
    free(b->state);
    return b->state = next;
}

static bool resolve(const bench *b, int pin) {
    if (b->wire[pin])
        return b->wire[pin] == NH_HIGH;
    if (b->on && b->sends[pin])
        return b->sends[pin] == NH_HIGH;
    if (b->on && b->drive[pin])
        return b->drive[pin] == NH_HIGH;
    if (b->on && b->pull[pin])
        return b->pull[pin] == NH_HIGH;
    return b->pulled_up[pin];
}

/* A start bit begins, or ends what is left of a stop bit. */
static void line_moves(bench *b, int pin, bool level);

/* Brings levels up to date and reports changes until nothing moves. */
static void settle(bench *b) {
    if (b->settling)
        return;
    b->settling = true;
    for (int pin = 0, quiet = 0, turns = 0; quiet < b->pins; pin = (pin + 1) % b->pins, turns++) {
        bench_check(turns < 100000, "wires come to rest", __FILE__, __LINE__);
        bool level = resolve(b, pin);
        if (level != b->level[pin]) {
            b->level[pin] = level;
            if (b->edges == b->room)
                b->edge = realloc(b->edge, sizeof *b->edge * (size_t)(b->room = b->room ? 2 * b->room : 1024));
            b->edge[b->edges++] = (bench_edge){b->now, pin, level};
            line_moves(b, pin, level);
        }
        if (b->on && b->told[pin] != level) {
            b->told[pin] = level;
            if (b->m->edge)
                b->m->edge(&b->part, moved(b), pin, level);
            quiet = 0;
        } else {
            quiet++;
        }
    }
    b->settling = false;
}

void bench_param(bench *b, int index, double value) {
    b->param[index] = value;
}

void bench_ambient(bench *b, double celsius) {
    b->ambient = celsius;
}

void bench_stimulus(bench *b, int index, double value) {
    b->stimulus[index] = value;
    if (b->on && b->m->stimulus)
        b->m->stimulus(&b->part, moved(b), index, value);
    settle(b);
}

void bench_pwm(bench *b, int pin, double hertz, double duty) {
    bench_check(b->on && b->m->pwm, "the model hears pulses", __FILE__, __LINE__);
    nh_pulses pulses = {.start = b->now, .hertz = hertz, .duty = duty};
    bench_check(b->m->pwm(&b->part, moved(b), pin, &pulses), "the model does without the edges", __FILE__, __LINE__);
    settle(b);
}

void bench_power(bench *b, bool on) {
    if (on == b->on)
        return;
    b->on = on;
    memset(b->told, 0, sizeof b->told);
    if (on) {
        memset(b->state, 0, b->m->state_size);
        for (int i = 0; i < b->pins; i++)
            b->level[i] = resolve(b, i);
    }
    if (b->m->power)
        b->m->power(&b->part, moved(b), on);
    if (!on) {
        memset(b->drive, 0, sizeof b->drive);
        memset(b->pull, 0, sizeof b->pull);
        memset(b->load, 0, sizeof b->load);
        memset(b->talker, 0, sizeof b->talker);
        memset(b->sends, 0, sizeof b->sends);
        for (int i = 0; i < MAX_VALUES; i++)
            b->tuned[i] = NAN;
        memset(b->leans, 0, sizeof b->leans);
        b->wake = NH_NEVER;
    }
    settle(b);
}

void bench_wire(bench *b, int pin, nh_out level) {
    b->wire[pin] = level;
    settle(b);
}

void bench_pull_up(bench *b, int pin) {
    b->pulled_up[pin] = true;
    settle(b);
}

void bench_volts(bench *b, int pin, double volts) {
    b->volts[pin] = volts;
}

void bench_hangs(bench *b, int pin, bool hangs) {
    b->hangs[pin] = hangs;
}

void bench_amps(bench *b, int element, double amps) {
    b->amps[element] = amps;
}

void bench_console(bench *b, uint8_t byte) {
    if (b->on && b->m->console)
        b->m->console(&b->part, moved(b), byte);
    settle(b);
}

/* ---------------------------------------------------------------- transfers */

static int bits_of(const nh_msg *m) {
    return m->bits ? m->bits : 8;
}
static bool is_serial(const talker *t) {
    return t->kind == NH_UART || t->kind == NH_HALF;
}
static int ear_of(const talker *t) {
    return t->pins[t->kind == NH_HALF ? 0 : 1];
}

static void told(bench *b, int port, const nh_msg *m) {
    if (b->on && b->m->heard)
        b->m->heard(&b->part, moved(b), port, m);
}

/* The next bit begins, or the message is over: false. */
static bool serial_step(bench *b, talker *t, const nh_msg *m) {
    int count = bits_of(m), i = t->step++;
    bool parity = m->flags & (NH_EVEN | NH_ODD);
    int marks = 1 + count + parity;
    uint32_t value = nh_value(m) & ONES(count);
    if (i == marks + (m->flags & NH_STOP2 ? 2 : 1))
        return false;
    bool level = i >= marks;
    if (i && i <= count)
        level = value >> (i - 1) & 1;
    else if (i == count + 1 && parity)
        level = __builtin_parity(value) != !!(m->flags & NH_ODD);
    if (m->flags & NH_BREAK)
        level = i >= marks;
    b->sends[t->pins[0]] = level ? NH_HIGH : NH_LOW;
    return true;
}

/* The clock moves each half bit; one of its two edges reads, at the other one the data change. */
static bool spi_step(bench *b, talker *t, const nh_msg *m) {
    int edge = t->step++, count = bits_of(m), place = (edge - 1) / 2;
    bool late = m->flags & NH_CPHA, second = edge > 0 && edge % 2 == 0;
#define SHIFT(i) (m->flags & NH_LSB ? (i) : count - 1 - (i))
    if (edge)
        b->sends[t->pins[0]] = (edge & 1) != !!(m->flags & NH_CPOL) ? NH_HIGH : NH_LOW;
    if (edge && second == late && t->pins[2] >= 0)
        t->answer |= (uint32_t)b->level[t->pins[2]] << SHIFT(place);
    int next = late ? (edge & 1 ? place : -1) : edge && !second ? -1 : edge / 2;
    if (next >= 0 && next < count && t->pins[1] >= 0)
        b->sends[t->pins[1]] = nh_value(m) >> SHIFT(next) & 1 ? NH_HIGH : NH_LOW;
#undef SHIFT
    return edge < 2 * count;
}

static nh_time send_due(const talker *t) {
    if (!t->queued || !t->kind || t->kind == NH_CAN || t->kind == NH_USBFS)
        return NH_NEVER;
    return t->sending ? t->begun + (nh_time)t->step * t->queue[0].bit_ps / (t->kind == NH_SPI ? 2 : 1) : t->begun;
}
/* In the middle of each bit, and at the end of the stop bit */
static nh_time hear_due(const talker *t) {
    int bits = bits_of(&t->as) + 2;
    if (!t->hears)
        return NH_NEVER;
    return t->start + (nh_time)t->as.bit_ps * (t->taken < bits ? 2 * t->taken + 1 : 2 * bits) / 2;
}

static void message_over(bench *b, int port, bool good) {
    talker *t = &b->talker[port];
    nh_msg m = t->queue[0];
    t->queue[0] = t->queue[1];
    t->queued--;
    t->sending = false;
    t->begun = b->now;
    for (int i = 0; t->kind && i < 3; i++)
        if (t->pins[i] >= 0)
            b->sends[t->pins[i]] = NH_Z;
    uint32_t answer = t->answer;
    bool spi = t->kind == NH_SPI;
    if (b->on && b->m->sent)
        b->m->sent(&b->part, moved(b), port, &m, good);
    if (spi) {
        nh_msg back = nh_spi_word(answer, bits_of(&m), m.bit_ps, m.flags);
        told(b, port, &back);
    }
    settle(b);
}

static void character_over(bench *b, int port) {
    talker *t = &b->talker[port];
    int count = bits_of(&t->as);
    uint32_t value = t->got >> 1 & ONES(count);
    bool stop = t->got >> (count + 1) & 1;
    nh_msg m = nh_spi_word(value, count, t->as.bit_ps, stop ? 0 : NH_BAD | (value ? 0 : NH_BREAK));
    m.length = count > 8 ? 2 : 1;
    t->hears = false;
    told(b, port, &m);
}

static void line_moves(bench *b, int pin, bool level) {
    for (int port = 0; port < MAX_PORTS; port++) {
        talker *t = &b->talker[port];
        if (!is_serial(t) || ear_of(t) != pin || !t->listens || level || (t->kind == NH_HALF && t->sending))
            continue;
        if (t->hears && t->taken == bits_of(&t->as) + 2)
            character_over(b, port);
        if (!t->hears) {
            t->hears = true;
            t->start = b->now;
            t->taken = 0;
            t->got = 0;
        }
    }
}

static nh_time talk_due(const bench *b) {
    nh_time due = NH_NEVER;
    for (int port = 0; b->on && port < MAX_PORTS; port++) {
        nh_time a = send_due(&b->talker[port]), h = hear_due(&b->talker[port]);
        due = a < due ? a : due;
        due = h < due ? h : due;
    }
    return due;
}

static void talk_step(bench *b) {
    for (int port = 0; port < MAX_PORTS; port++) {
        talker *t = &b->talker[port];
        if (hear_due(t) <= b->now) {
            if (t->taken == bits_of(&t->as) + 2) {
                character_over(b, port);
            } else {
                t->got |= (uint32_t)b->level[ear_of(t)] << t->taken++;
                t->hears = !(t->got & 1); /* no start bit */
            }
        } else if (send_due(t) <= b->now) {
            if (!t->sending) {
                t->sending = true;
                t->step = 0;
                t->answer = 0;
            }
            bool more = t->kind == NH_SPI ? spi_step(b, t, &t->queue[0]) : serial_step(b, t, &t->queue[0]);
            if (!more)
                message_over(b, port, true);
        } else {
            continue;
        }
        settle(b);
        return;
    }
}

const nh_msg *bench_sending(const bench *b, int port) {
    return b->talker[port].queued ? &b->talker[port].queue[0] : NULL;
}
void bench_over(bench *b, int port, bool good) {
    bench_check(b->talker[port].queued, "a message is under way", __FILE__, __LINE__);
    message_over(b, port, good);
}
void bench_spoil(bench *b, int port) {
    b->talker[port].queue[0].flags |= NH_BAD;
    bench_over(b, port, false);
}
void bench_tell(bench *b, int port, const nh_msg *m) {
    told(b, port, m);
    settle(b);
}

static uint32_t word_came(bench *b, int port, uint32_t in, int bits, nh_when word) {
    talker *t = &b->talker[port];
    bench_check(b->on && b->m->spi, "the model answers on SPI", __FILE__, __LINE__);
    t->word = word;
    t->settles = 0;
    t->out = b->m->spi(&b->part, moved(b), port, in, bits);
    settle(b);
    return t->out;
}
uint32_t bench_spi(bench *b, int port, uint32_t in, int bits) {
    return word_came(b, port, in, bits, (nh_when){.from = b->now, .until = b->now});
}
uint32_t bench_word(bench *b, int port, uint32_t in, int bits, nh_time bit) {
    const talker *t = &b->talker[port];
    nh_time from = b->now;
    uint32_t read = 0;
    for (int i = 0; i < bits; i++)
        read = read << 1 | ((from + i * bit < t->settles ? t->before : t->out) >> (bits - 1 - i) & 1);
    bench_run(b, from + bits * bit);
    word_came(b, port, in, bits, (nh_when){.from = from, .until = b->now, .bit_ps = (uint32_t)bit});
    return read;
}
unsigned bench_sound(bench *b, int port, uint32_t left, uint32_t right, int bits, double frames, uint32_t out[2]) {
    bench_check(b->on && b->m->sound, "the model hears I2S", __FILE__, __LINE__);
    nh_msg m = nh_sound_frame(left, right, bits, (uint32_t)(1e12 / frames / 2 / bits + 0.5));
    unsigned puts = b->m->sound(&b->part, moved(b), port, &m, out);
    settle(b);
    return puts;
}
const nh_msg *bench_listens(const bench *b, int port) {
    return b->talker[port].listens ? &b->talker[port].as : NULL;
}

void bench_run(bench *b, nh_time t) {
    for (;;) {
        nh_time due = talk_due(b);
        if (due <= t && due <= b->wake) {
            b->now = due > b->now ? due : b->now;
            talk_step(b);
            continue;
        }
        if (b->wake > t)
            break;
        if (b->wake > b->now)
            b->now = b->wake;
        b->wake = NH_NEVER;
        b->m->wake(&b->part, moved(b));
        settle(b);
    }
    if (t > b->now)
        b->now = t;
}

nh_time bench_now(const bench *b) {
    return b->now;
}
nh_out bench_drives(const bench *b, int pin) {
    return b->sends[pin] ? b->sends[pin] : b->drive[pin];
}
nh_out bench_pulls(const bench *b, int pin) {
    return b->pull[pin];
}
double bench_hertz(const bench *b, int pin, double *duty) {
    if (duty)
        *duty = b->train[pin].duty;
    return b->train[pin].hertz;
}
bool bench_level(const bench *b, int pin) {
    return b->level[pin];
}
double bench_load(const bench *b, int pin) {
    return b->load[pin];
}
double bench_tuned(const bench *b, int element_param) {
    return b->tuned[element_param];
}
double bench_leans(const bench *b, int element_param) {
    return b->leans[element_param];
}
void *bench_state(bench *b) {
    return b->state;
}

nh_frame bench_frame(bench *b) {
    nh_frame f = {0};
    if (!b->pixels)
        b->pixels = malloc(NH_FRAME_BYTES);
    memset(b->pixels, 0, NH_FRAME_BYTES);
    f.pixels = b->pixels;
    if (b->on)
        b->m->frame(&b->part, b->state, &f);
    return f;
}

int bench_edges(const bench *b, const bench_edge **list) {
    *list = b->edge;
    return b->edges;
}

int bench_i2c_write(bench *b, int port, const uint8_t *bytes, int n, bool stop) {
    int done = -1;
    if (b->m->i2c_start(&b->part, moved(b), port, false))
        for (done = 0; done < n && b->m->i2c_write(&b->part, moved(b), port, bytes[done]);)
            done++;
    if (stop && b->m->i2c_stop)
        b->m->i2c_stop(&b->part, moved(b), port);
    settle(b);
    return done;
}

int bench_i2c_read(bench *b, int port, uint8_t *bytes, int n) {
    bool ack = b->m->i2c_start(&b->part, moved(b), port, true);
    for (int i = 0; ack && i < n; i++)
        bytes[i] = b->m->i2c_read(&b->part, moved(b), port);
    if (b->m->i2c_stop)
        b->m->i2c_stop(&b->part, moved(b), port);
    settle(b);
    return ack ? n : -1;
}

bool bench_i2c_general(bench *b, int port, uint8_t byte) {
    bool ack = b->m->i2c_general(&b->part, moved(b), port, byte);
    settle(b);
    return ack;
}

const char *bench_said(const bench *b) {
    return b->said;
}
const char *bench_log(const bench *b) {
    return b->log;
}
int bench_faults(const bench *b) {
    return b->faults;
}

void bench_check(bool ok, const char *text, const char *file, int line) {
    if (ok)
        return;
    printf("%s:%d: not true: %s\n", file, line, text);
    exit(1);
}

void bench_near(double value, double want, double error, const char *text, const char *file, int line) {
    if (fabs(value - want) <= error)
        return;
    printf("%s:%d: %s is %.9g, not %.9g\n", file, line, text, value, want);
    exit(1);
}

/* ---------------------------------------------------- services of nh_model.h */

nh_time nh_now(const nh_part *p) {
    return p->b->now;
}
void nh_wake_at(nh_part *p, nh_time t) {
    p->b->wake = t;
}
void nh_drive(nh_part *p, int pin, nh_out out) {
    p->b->drive[pin] = out;
    p->b->train[pin].hertz = p->b->train[pin].duty = 0;
}
/* There are no transfers here, only edges; what passes them on is tried in a device. */
void nh_pass(nh_part *p, int from, int to, nh_time delay, bool on) {
    (void)p, (void)from, (void)to, (void)delay, (void)on;
}
void nh_pull(nh_part *p, int pin, nh_out pull) {
    p->b->pull[pin] = pull;
}
/* The net rests at low, as between parts that all have pwm(). */
static void pulse(nh_part *p, int pin, double hertz, double duty, bool around) {
    if (!(hertz > 0 && hertz <= 1e8) || !(duty >= 0 && duty <= 1)) { /* as rt/talk.c has it */
        fprintf(stderr, "a pulse train of %g Hz and a duty of %g\n", hertz, duty);
        abort();
    }
    nh_drive(p, pin, NH_LOW);
    p->b->train[pin] = (bench_train){p->b->now, hertz, duty, around, p->b->train[pin].times + 1};
}
void nh_pwm(nh_part *p, int pin, double hertz, double duty) {
    pulse(p, pin, hertz, duty, false);
}
void nh_pwm_around(nh_part *p, int pin, double hertz, double duty) {
    pulse(p, pin, hertz, duty, true);
}
bool nh_pulses_heard(nh_part *p, int pin) {
    return p->b->hears_pulses[pin];
}
void bench_hears_pulses(bench *b, int pin, bool on) {
    b->hears_pulses[pin] = on;
}
bench_train bench_pulses(const bench *b, int pin) {
    return b->train[pin];
}
bool nh_level(nh_part *p, int pin) {
    return p->b->level[pin];
}
bool nh_wired(const nh_part *p, int pin) {
    (void)p, (void)pin;
    return true;
}
double nh_volts(nh_part *p, int pin) {
    double v = p->b->volts[pin];
    return isnan(v) ? (p->b->level[pin] ? 3.3 : 0) : v;
}
/* The bench does not follow voltages: the model looks itself. */
bool nh_call_when(nh_part *p, int pin, double volts) {
    (void)p, (void)pin, (void)volts;
    return false;
}
/* On the bench nobody compares two runs. */
uint32_t nh_converted(nh_part *p, int pin, uint32_t code, uint32_t most) {
    (void)p, (void)pin, (void)most;
    return code;
}
bool nh_hangs(nh_part *p, int pin) {
    const bench *b = p->b;
    return b->hangs[pin] && b->drive[pin] == NH_Z && b->pull[pin] == NH_Z;
}
double nh_amps(nh_part *p, int element) {
    return p->b->amps[element];
}
/* Nobody has wired a coil to the bridges here. */
double nh_henries(nh_part *p, int element) {
    (void)p, (void)element;
    return 0;
}
void nh_load(nh_part *p, int pin, double amps) {
    p->b->load[pin] = amps;
}

/* A shaft on its own: nothing but the part hangs on it. */
static bench_shaft *shaft_of(nh_part *p, int pin) {
    bench_shaft *s = &p->b->shaft[pin];
    double t = (double)(p->b->now - s->at) * 1e-12;
    s->at = p->b->now;
    if (!(s->inertia > 0))
        return s;
    /* Friction slows down and never turns back: pieces of 10 us, their friction at the end of each. */
    int pieces = (int)ceil(t / 1e-5);
    double h = pieces ? t / pieces : 0, to = s->angle;
    for (int i = 0; i < pieces; i++) {
        double mass = s->inertia / h, pushed = mass * s->speed + s->torque, before = s->speed;
        s->speed = copysign(fmax(fabs(pushed) - s->dry, 0), pushed) / (mass + s->viscous);
        to += (before + s->speed) / 2 * h;
    }
    bool stands = s->stops && (to < s->low || to > s->high);
    s->angle = !stands ? to : to < s->low ? s->low : s->high;
    s->speed = stands ? 0 : s->speed;
    return s;
}
double nh_angle(nh_part *p, int pin) {
    return shaft_of(p, pin)->angle;
}
double nh_speed(nh_part *p, int pin) {
    return shaft_of(p, pin)->speed;
}
void nh_torque(nh_part *p, int pin, double newton_metres) {
    shaft_of(p, pin)->torque = newton_metres;
}
void nh_inertia(nh_part *p, int pin, double kgm2) {
    shaft_of(p, pin)->inertia = kgm2;
}
void nh_friction(nh_part *p, int pin, double dry, double viscous) {
    bench_shaft *s = shaft_of(p, pin);
    bench_check(dry >= 0 && viscous >= 0, "friction does not drive, for which the runtime ends otherwise", __FILE__,
                __LINE__);
    s->dry = dry;
    s->viscous = viscous;
}
void nh_stops(nh_part *p, int pin, double lowest, double highest) {
    bench_shaft *s = shaft_of(p, pin);
    bench_check(lowest <= highest, "the stops are in order, for which the runtime ends otherwise", __FILE__, __LINE__);
    s->stops = true;
    s->low = lowest;
    s->high = highest;
}
nh_shaft_load nh_on_shaft(nh_part *p, int pin) {
    (void)p, (void)pin;
    return (nh_shaft_load){0, 0};
}

double nh_stimulus(nh_part *p, int index) {
    double v = p->b->stimulus[index];
    return isnan(v) ? p->b->ambient : v;
}
double nh_param(nh_part *p, int index) {
    return p->b->param[index];
}
double nh_ambient(nh_part *p) {
    return p->b->ambient;
}
int nh_node(const nh_part *p) {
    (void)p;
    return 0;
}
uint64_t nh_which(const nh_part *p) {
    return p->b->which;
}
void bench_which(bench *b, uint64_t which) {
    b->which = which;
}
void nh_tune(nh_part *p, int param, double value) {
    p->b->tuned[param] = value;
}
void nh_lean(nh_part *p, int param, double by) {
    p->b->leans[param] = by;
}

void nh_attach(nh_part *p, int port, nh_wire kind, const int pins[4]) {
    bench *b = p->b;
    talker *t = &b->talker[port];
    bench_check(port >= NH_CHIP_PORT && port < MAX_PORTS, "the port is one of a chip", __FILE__, __LINE__);
    for (int i = 0; t->kind && i < 4; i++)
        if (t->pins[i] >= 0)
            b->sends[t->pins[i]] = NH_Z;
    *t = (talker){.kind = kind};
    if (kind)
        memcpy(t->pins, pins, sizeof t->pins);
}
void nh_listen(nh_part *p, int port, const nh_msg *as) {
    talker *t = &p->b->talker[port];
    t->listens = as != NULL;
    if (as)
        t->as = *as;
    else
        t->hears = false;
}
nh_when nh_when_of(nh_part *p, int port) {
    return p->b->talker[port].word;
}
void nh_answer_from(nh_part *p, int port, nh_time when, uint32_t before) {
    p->b->talker[port].settles = when;
    p->b->talker[port].before = before;
}
bool nh_can_send(nh_part *p, int port) {
    return p->b->talker[port].queued < NH_QUEUE;
}
bool nh_hearing(nh_part *p, int port) {
    return p->b->talker[port].heard;
}
bool nh_passed_on(nh_part *p, int port) {
    (void)p, (void)port;
    return false; /* no transceiver here */
}
void bench_hearing(bench *b, int port, bool someone) {
    b->talker[port].heard = someone;
}
void nh_send(nh_part *p, int port, const nh_msg *m) {
    talker *t = &p->b->talker[port];
    bench_check(t->queued < NH_QUEUE, "the message finds room", __FILE__, __LINE__);
    bench_check(m->bit_ps > 0, "the message has a rate", __FILE__, __LINE__);
    if (port >= NH_CHIP_PORT && !t->kind)
        return; /* goes nowhere, and sent() never comes */
    if (!t->queued)
        t->begun = p->b->now;
    t->queue[t->queued++] = *m;
}

void nh_console(nh_part *p, uint8_t byte) {
    size_t n = strlen(p->b->said);
    if (n + 1 < MAX_TEXT)
        p->b->said[n] = (char)byte;
}

void nh_radio(nh_part *p, const void *bytes, size_t length) {
    p->b->air = length < NH_RADIO_BYTES ? length : NH_RADIO_BYTES;
    memcpy(p->b->aired, bytes, p->b->air);
}
const void *bench_aired(const bench *b, size_t *length) {
    *length = b->air;
    return b->aired;
}
void bench_radio(bench *b, const void *bytes, size_t length) {
    if (b->on && b->m->radio)
        b->m->radio(&b->part, moved(b), bytes, length);
    settle(b);
}

static void add_line(bench *b, const char *mark, const char *format, va_list args) {
    size_t n = strlen(b->log);
    n += (size_t)snprintf(b->log + n, MAX_TEXT - n, "%.9f %s", (double)b->now * 1e-12, mark);
    if (n < MAX_TEXT)
        n += (size_t)vsnprintf(b->log + n, MAX_TEXT - n, format, args);
    if (n < MAX_TEXT)
        snprintf(b->log + n, MAX_TEXT - n, "\n");
}

void nh_note(nh_part *p, const char *format, ...) {
    va_list args;
    va_start(args, format);
    add_line(p->b, "", format, args);
    va_end(args);
}

void nh_note_once(nh_part *p, const char *format, ...) {
    va_list args;
    va_start(args, format);
    add_line(p->b, "", format, args);
    va_end(args);
}

void nh_fault(nh_part *p, const char *format, ...) {
    va_list args;
    va_start(args, format);
    add_line(p->b, "FAULT ", format, args);
    va_end(args);
    p->b->faults++;
}

/* What the judge of a whole device makes of these, tests/habits.rs of nihilo-lab says. */
void nh_debugger_off(nh_part *p, int pin, bool off) {
    (void)p, (void)pin, (void)off;
}
void nh_level_set(nh_part *p, int pin, bool shows) {
    (void)p, (void)pin, (void)shows;
}
void nh_wears(nh_part *p, uint32_t at, uint32_t bytes, double cycles) {
    (void)p, (void)at, (void)bytes, (void)cycles;
}
