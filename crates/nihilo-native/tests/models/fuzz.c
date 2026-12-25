/* Any model, driven at random: whatever happens on its pins, its bus, its knobs and
 * its supply, it does nothing undefined, does not hang, and does the same again.
 *
 * Two parts get the same events, and everything about them is compared. Their
 * states lie at different addresses, so a pointer in there shows. A checksum of all
 * states is for the comparison with the same program compiled differently.
 *
 * fuzz <seed> <rounds> <events in each round>
 */
#define _POSIX_C_SOURCE 200809L
#include "bench.h"
#include "plan.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

extern const nh_model MODEL;

static uint64_t seed;
static uint32_t any(void) {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    return (uint32_t)(seed >> 16);
}
static int below(int n) {
    return (int)(any() % (uint32_t)n);
}
static double between(double low, double high) {
    return low + (high - low) * (any() / 4294967296.0);
}

/* ------------------------------------------------------------------- events */

typedef struct event {
    enum { WAIT, WIRE, VOLTAGE, KNOB, SUPPLY, KEY, AIR, SEND, READ, CALL, SOUND } what;
    int index;    /* pin, knob or port */
    double value; /* of a sound its frames in a second */
    nh_time duration;
    bool yes; /* supply on, transfer with a stop */
    int n;
    uint8_t bytes[64];
} event;

static int happen(bench *b, event *e) {
    switch (e->what) {
    case WAIT:
        bench_run(b, bench_now(b) + e->duration);
        return 0;
    case WIRE:
        bench_wire(b, e->index, (nh_out)e->n);
        return 0;
    case VOLTAGE:
        bench_volts(b, e->index, e->value);
        return 0;
    case KNOB:
        bench_stimulus(b, e->index, e->value);
        return 0;
    case SUPPLY:
        bench_power(b, e->yes);
        return 0;
    case KEY:
        bench_console(b, e->bytes[0]);
        return 0;
    case AIR:
        bench_ambient(b, e->value);
        return 0;
    case SEND:
        return bench_i2c_write(b, e->index, e->bytes, e->n, e->yes);
    case READ:
        return bench_i2c_read(b, e->index, e->bytes, e->n);
    case CALL:
        return bench_i2c_general(b, e->index, e->bytes[0]);
    case SOUND: {
        uint32_t in[2], out[2] = {0, 0};
        memcpy(in, e->bytes, sizeof in);
        int puts = (int)bench_sound(b, e->index, in[0], in[1], e->n, e->value, out);
        memcpy(e->bytes, out, sizeof out);
        return puts;
    }
    }
    return 0;
}

typedef struct twins {
    bench *a, *b;
    bool on;
} twins;

static void both(twins *t, const event *e) {
    event a = *e, b = *e;
    CHECK(happen(t->a, &a) == happen(t->b, &b) && memcmp(a.bytes, b.bytes, sizeof a.bytes) == 0);
}

/* What means something to this part, or anything from a nanosecond to a second. */
static event some_time(void) {
    double seconds = below(4) ? TIME[below(TIMES)] * between(0.9, 1.1) : pow(10, between(-9, 0));
    return (event){.what = WAIT, .duration = (nh_time)(seconds * (double)NH_S)};
}

static event some_transfer(void) {
    event e = {.what = below(5) ? SEND : READ, .index = below(PORTS), .yes = below(8) != 0};
    e.n = below(4) ? below(12) : below(64);
    for (int i = 0; i < e.n && e.what == SEND; i++)
        e.bytes[i] = below(3) ? WORD[below(WORDS)] : (uint8_t)any();
    if (MODEL.i2c_general && !below(20))
        return (event){.what = CALL, .index = e.index, .bytes = {below(3) ? 6 : (uint8_t)any()}};
    return e;
}

static event some_setting(void) {
    static const double silly[] = {-1e9, 1e9, 0, -1};
    int i = below(STIMULI);
    double v = below(4) ? between(LOW[i], HIGH[i]) : below(2) ? LOW[i] : HIGH[i];
    return (event){.what = KNOB, .index = i, .value = below(20) ? v : silly[below(4)]};
}

static event some_voltage(void) {
    double v = below(3) ? VOLT[below(VOLTS)] : between(-1, 25);
    return (event){.what = VOLTAGE, .index = below(PINS), .value = v};
}

/* One new level on a pin, or many as a signal has them. */
static void wiggle(twins *t) {
    event e = {.what = WIRE, .index = below(PINS)}, pause;
    int changes = below(3) ? 1 : below(200);
    for (int i = 0; i < changes; i++) {
        e.n = below(10) ? (i & 1 ? NH_LOW : NH_HIGH) : below(3);
        both(t, &e);
        pause = some_time();
        if (changes > 1)
            both(t, &pause);
    }
}

/* Some frames of one rate, most of them as a controller sends them */
static void play(twins *t) {
    static const int BITS[] = {32, 32, 32, 32, 16, 24};
    event e = {.what = SOUND, .index = below(PORTS), .n = BITS[below(6)]};
    e.value = below(4) ? 48000 : between(1000, 400000);
    event pause = {.what = WAIT, .duration = (nh_time)(1e12 / e.value)};
    for (int n = below(3) ? below(2000) : 1; n > 0; n--) {
        for (int i = 0; i < 8; i++)
            e.bytes[i] = (uint8_t)any();
        both(t, &e);
        both(t, &pause);
    }
}

static void type(twins *t) {
    for (int n = below(3) ? 1 : below(300); n > 0; n--)
        both(t, &(event){.what = KEY, .bytes = {(uint8_t)any()}});
}

/* -------------------------------------------------------------- comparisons */

static void compare_frames(twins *t) {
    nh_frame a = bench_frame(t->a), b = bench_frame(t->b);
    size_t size = (size_t)a.width * a.height * (a.rgb ? 3 : 1);
    CHECK(size <= NH_FRAME_BYTES && a.width == b.width && a.height == b.height && a.rgb == b.rgb);
    CHECK(memcmp(a.pixels, b.pixels, size) == 0);
}

/* FNV-1a, 64 bits. */
static uint64_t checksum = 0xcbf29ce484222325;
static void sum_up(const uint8_t *bytes, size_t n) {
    for (size_t i = 0; i < n; i++)
        checksum = (checksum ^ bytes[i]) * 0x100000001b3;
}

static void compare(twins *t) {
    CHECK(memcmp(bench_state(t->a), bench_state(t->b), MODEL.state_size) == 0);
    sum_up(bench_state(t->a), MODEL.state_size);
    for (int pin = 0; pin < PINS; pin++) {
        double amps = bench_load(t->a, pin);
        CHECK(isfinite(amps) && amps >= 0 && amps < 10 && amps == bench_load(t->b, pin));
        CHECK(bench_drives(t->a, pin) == bench_drives(t->b, pin) && bench_pulls(t->a, pin) == bench_pulls(t->b, pin));
        CHECK(bench_level(t->a, pin) == bench_level(t->b, pin));
    }
    for (int i = 0; i < VALUES; i++) {
        double a = bench_tuned(t->a, i), b = bench_tuned(t->b, i);
        CHECK(isnan(a) ? isnan(b)
                       : a == b && isfinite(a) && (a >= 0 || MODEL.sound)); /* a sound goes below the ground */
    }
}

static void compare_histories(const twins *t) {
    const bench_edge *a, *b;
    int n = bench_edges(t->a, &a);
    CHECK(n == bench_edges(t->b, &b));
    for (int i = 0; i < n; i++)
        CHECK(a[i].at == b[i].at && a[i].pin == b[i].pin && a[i].high == b[i].high);
    const char *log = bench_log(t->a), *said = bench_said(t->a);
    CHECK(strcmp(log, bench_log(t->b)) == 0 && strcmp(said, bench_said(t->b)) == 0);
    sum_up((const uint8_t *)log, strlen(log));
    sum_up((const uint8_t *)said, strlen(said));
}

/* ---------------------------------------------------------------- campaigns */

static void act(twins *t) {
    int what = below(100);
    event e;
    if (what < 30 && MODEL.sound && t->on)
        return play(t);
    if (what < 30 && MODEL.i2c_start && t->on)
        e = some_transfer();
    else if (what < 50 && PINS > 0)
        return wiggle(t);
    else if (what < 60 && STIMULI > 0)
        e = some_setting();
    else if (what < 65 && PINS > 0)
        e = some_voltage();
    else if (what < 68)
        e = (event){.what = SUPPLY, .yes = t->on = below(4) != 0};
    else if (what < 73 && MODEL.console)
        return type(t);
    else if (what < 75)
        e = (event){.what = AIR, .value = between(-60, 150)};
    else if (what < 78 && MODEL.frame)
        return compare_frames(t);
    else
        e = some_time();
    both(t, &e);
}

static bench *new_part(void) {
    bench *b = bench_new(&MODEL, PINS);
    for (int i = 0; i < PARAMS; i++)
        bench_param(b, i, PARAM[i]);
    for (int i = 0; i < STIMULI; i++)
        bench_stimulus(b, i, DEFAULT[i]);
    for (int pin = 0; pin < PINS; pin++)
        bench_volts(b, pin, 3.3);
    return b;
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    seed = strtoull(argv[1], NULL, 0) * 0x9e3779b97f4a7c15 + 1;
    int rounds = atoi(argv[2]), events = atoi(argv[3]);
    long faults = 0;
    for (int round = 0; round < rounds; round++) {
        alarm(60); /* a model that asks to be woken now, again and again, never returns */
        twins t = {new_part(), new_part(), true};
        both(&t, &(event){.what = SUPPLY, .yes = true});
        for (int i = 0; i < events; i++) {
            act(&t);
            compare(&t);
        }
        compare_histories(&t);
        faults += bench_faults(t.a);
        bench_free(t.a);
        bench_free(t.b);
    }
    printf("%ld faults, checksum %016llx\n", faults, (unsigned long long)checksum);
    return 0;
}
