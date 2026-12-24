/* i2c_target.h - a target on two wires that only knows their levels, and measures them. After
 * UM10204, the specification of the bus, chapter 3.1; it shares nothing with the model. */
#ifndef I2C_TARGET_H
#define I2C_TARGET_H

#include "rig.h"

#include <stdio.h>
#include <string.h>

enum { TARGET_ADDRESS = 0x44, TARGET_LOG = 700 };

static struct {
    int scl, sda; /* pins */
    /* What it is to do */
    int refuse;      /* the byte that it does not acknowledge, the address is 0; -1 for none */
    nh_time stretch; /* it holds SCL for so long before every acknowledge */
    uint8_t (*says)(int n);
    bool others; /* on the bus, who leave off anywhere */
    /* What it does */
    bool c, d; /* levels */
    bool in, reads, addressed;
    int bit, byte, said;
    uint8_t shift;
    bool holds_sda;
    /* What it has seen: 'S', 'P', bytes, and 0x100 for each that was not acknowledged */
    int log[TARGET_LOG], count;
    nh_time rose, fell, changed, stopped;
    nh_time low, high, setup, hold, start_hold, stop_setup, restart_setup, idle, period; /* the shortest */
} t;

static void t_note(int what) {
    CHECK(t.count < TARGET_LOG);
    t.log[t.count++] = what;
}
static void t_least(nh_time *least, nh_time from) {
    nh_time d = bench_now(b) - from;
    if (d < *least)
        *least = d;
}
static void t_sda(void *low) {
    t.holds_sda = low;
    bench_wire(b, t.sda, low ? NH_LOW : NH_Z);
}
static void t_scl(void *low) {
    bench_wire(b, t.scl, low ? NH_LOW : NH_Z);
}
#define T_LOW ((void *)1)

/* Its data are valid 300 ns after SCL has fallen. */
static void t_puts(bool low) {
    if (low != t.holds_sda)
        at(bench_now(b) + 300 * NH_NS, t_sda, low ? T_LOW : NULL);
}

static void t_falls(void) {
    if (!t.in)
        return;
    if (t.bit == 8) { /* the acknowledge comes */
        bool address = !t.byte;
        if (address) {
            t.addressed = t.shift >> 1 == TARGET_ADDRESS;
            t.reads = t.shift & 1;
        }
        if (address || !t.reads)
            t_puts(t.addressed && t.byte != t.refuse);
        else
            t_puts(false);
        if (t.stretch) {
            t_scl(T_LOW);
            at(bench_now(b) + t.stretch, t_scl, NULL);
        }
        return;
    }
    if (t.bit == 9) {
        t.bit = 0;
        t.byte++;
    }
    if (t.addressed && t.reads && t.byte) {
        if (!t.bit)
            t.said++;
        t_puts(!(t.says(t.said - 1) >> (7 - t.bit) & 1));
    } else {
        t_puts(false);
    }
}

static void t_rises(void) {
    if (!t.in)
        return;
    if (t.bit < 8) {
        t.shift = (uint8_t)(t.shift << 1 | t.d);
    } else {
        t_note(t.shift | (t.d ? 0x100 : 0));
        if (t.d)
            t.addressed = false;
    }
    t.bit++;
}

static void t_watch(int pin, bool level) {
    if (pin == t.scl && level != t.c) {
        t.c = level;
        if (level) {
            t_least(&t.low, t.fell);
            t_least(&t.setup, t.changed);
            if (t.in && t.bit)
                t_least(&t.period, t.rose);
            t.rose = bench_now(b);
            t_rises();
        } else {
            t_least(&t.high, t.rose);
            if (t.in && !t.bit && !t.byte)
                t_least(&t.start_hold, t.changed);
            t.fell = bench_now(b);
            t_falls();
        }
    } else if (pin == t.sda && level != t.d) {
        t.d = level;
        t.changed = bench_now(b);
        if (!t.c) {
            t_least(&t.hold, t.fell);
            return;
        }
        if (level) {
            t_least(&t.stop_setup, t.rose);
            t.stopped = bench_now(b);
        } else {
            t_least(t.in ? &t.restart_setup : &t.idle, t.in ? t.rose : t.stopped);
        }
        /* The clock of a STOP or repeated START has read one bit that is none. */
        CHECK(t.others || (t.in ? t.bit == 1 : !level));
        t_note(level ? 'P' : 'S');
        t.in = !level;
        t.bit = t.byte = 0;
        t.addressed = false;
    }
}

static uint8_t t_counts(int n) {
    return (uint8_t)(0xa7 + 29 * n);
}

static void t_new(int scl, int sda) {
    memset(&t, 0, sizeof t);
    t.scl = scl;
    t.sda = sda;
    t.c = t.d = true;
    t.refuse = -1;
    t.says = t_counts;
    t.low = t.high = t.setup = t.hold = t.start_hold = t.stop_setup = t.restart_setup = t.idle = t.period = NH_S;
    bench_pull_up(b, scl);
    bench_pull_up(b, sda);
    watch(t_watch);
}

/* What has come over the wires since the last time */
static bool t_heard(const int *what, int n) {
    bool same = t.count == n && !memcmp(t.log, what, sizeof(int) * (size_t)n);
    if (!same) {
        for (int i = 0; i < t.count; i++)
            printf(" %x", (unsigned)t.log[i]);
        printf("\n");
    }
    t.count = 0;
    return same;
}
#define HEARD(...) CHECK(t_heard((const int[]){__VA_ARGS__}, sizeof((const int[]){__VA_ARGS__}) / sizeof(int)))
#define REFUSED 0x100

#endif
