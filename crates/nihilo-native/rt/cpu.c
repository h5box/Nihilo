/* cpu.c - the processor core between two events.
 *
 * The translated code counts `budget` down to the cycle `target`, the first one
 * that does not begin before the next event. What happens on the way, a pin
 * that changes or a timer that is set, only moves `target` closer: the core
 * stops at the next instruction somebody could notice, the scheduler looks what
 * comes first now, and the core goes on. */
#include "core.h"

#include <stdio.h>

/* Cycles in one go: few enough for `retired`, and for an answer now and then. */
#define STRETCH ((int64_t)1 << 24)

static int64_t cycle_of(const nh_cpu *c) {
    return c->target - c->budget;
}

/* When a cycle begins. */
static nh_time time_of(const nh_cpu *c, int64_t cycle) {
    uint64_t fs;
    if (!__builtin_mul_overflow((uint64_t)cycle, c->period_fs, &fs)) {
        return c->epoch + fs / 1000;
    }
    return c->epoch + (nh_time)((unsigned __int128)cycle * c->period_fs / 1000);
}

/* The first cycle that does not begin before t. */
static int64_t cycle_at(const nh_cpu *c, nh_time t) {
    if (t <= c->epoch) {
        return 0;
    }
    uint64_t length = t - c->epoch, fs;
    if (!__builtin_mul_overflow(length, 1000, &fs)) {
        return (int64_t)(fs / c->period_fs + (fs % c->period_fs != 0));
    }
    unsigned __int128 cycle = ((unsigned __int128)length * 1000 + c->period_fs - 1) / c->period_fs;
    return cycle > INT64_MAX ? INT64_MAX : (int64_t)cycle;
}

static void plan(const nh_device *d, nh_cpu *c) {
    int64_t now = cycle_of(c), stop = cycle_at(c, d->stop);
    stop = stop > now + STRETCH ? now + STRETCH : stop;
    c->target = stop > now ? stop : now;
    c->budget = c->target - now;
}

nh_time nh_core_now(const nh_device *d) {
    const nh_cpu *c = nh_cpu_at(d);
    return time_of(c, cycle_of(c));
}

void nh_core_stop(nh_device *d, nh_time t) {
    d->stop = t;
    plan(d, nh_cpu_at(d));
}

void nh_core_halt(nh_device *d) {
    nh_cpu *c = nh_cpu_at(d);
    if (d->running && c->budget > 0) {
        d->stop = nh_core_now(d);
        c->target = cycle_of(c);
        c->budget = 0;
    }
}

/* ------------------------------------------------------------- measurements */

/* How far below the RAM x[2] still is a stack pointer. */
#define BELOW 0x10000u

/* The stack is found too deep when the core comes back, which depends on how the
 * run is cut; the last event before does not. */
static void note_stack(nh_device *d, uint32_t sp) {
    const nh_firmware *f = nh_program;
    uint32_t end = f->ram_base + f->ram_size;
    if (sp >= d->sp_min || end - sp > f->ram_size + BELOW) {
        return;
    }
    d->sp_min = sp;
    if (sp < f->stack_limit && !d->stack_told) {
        static const char text[] = "the stack reaches static data";
        d->stack_told = true;
        nh_log(d, d->acted, nh_board.mcu, true, text, sizeof text - 1);
    }
}

nh_time nh_core_busy(const nh_device *d) {
    return d->awake_for + (d->awake && d->now > d->awake_since ? d->now - d->awake_since : 0);
}

void nh_core_reset_stats(nh_device *d) {
    d->awake_for = 0;
    d->awake_since = d->awake_since < d->now ? d->now : d->awake_since;
    d->instructions = 0;
    d->sp_min = UINT32_MAX;
    d->stack_told = false;
}

static void fall_asleep(nh_device *d) {
    if (d->awake) {
        d->awake = false;
        d->awake_for += d->reach > d->awake_since ? d->reach - d->awake_since : 0;
    }
}

/* ----------------------------------------------------------------- running */

/* What the core has done since the last time. */
static void take_stock(nh_device *d, nh_cpu *c) {
    note_stack(d, c->sp_min);
    d->instructions += c->retired;
    c->sp_min = UINT32_MAX;
    c->retired = 0;
}

static void set_off(nh_device *d, nh_cpu *c) {
    plan(d, c);
    nh_enter(nh_board.mcu, "the firmware");
    d->running = true;
}

void nh_core_run(nh_device *d, nh_time stop) {
    nh_cpu *c = nh_cpu_at(d);
    int64_t start = cycle_of(c);
    c->sp_min = UINT32_MAX;
    c->retired = 0;
    note_stack(d, c->x[2]);
    d->stop = stop;
    set_off(d, c);
    nh_program->run(nh_part_at(d, nh_board.mcu), c);
    d->running = false;
    d->stop = 0;
    take_stock(d, c);
    c->target = cycle_of(c);
    c->budget = 0;
    if (c->target == start && d->awake && !c->asleep && !d->stale && d->reach == nh_core_now(d)) {
        nh_die("`%s`: the translated firmware stands still at 0x%08x", nh_parts[nh_board.mcu].path, c->pc);
    }
    d->reach = nh_core_now(d);
    if (d->awake && c->asleep) {
        fall_asleep(d);
    }
}

void nh_core_more(nh_part *p, uint64_t quiet, bool looks) {
    nh_device *d = (nh_device *)((uint8_t *)(p - p->index) - nh_at.parts);
    nh_cpu *c = nh_cpu_at(d);
    int64_t cycle = cycle_of(c);
    nh_time here = time_of(c, cycle), reach = quiet ? time_of(c, cycle + (int64_t)quiet) : here;
    take_stock(d, c);
    d->running = false;
    d->stop = nh_meanwhile(d, here, reach, looks);
    set_off(d, c);
}

void nh_core_settle(nh_device *d, int part) {
    if (part == nh_board.mcu) {
        nh_cpu *c = nh_cpu_at(d);
        c->steady = 0;
        if (d->awake && c->asleep) {
            fall_asleep(d);
        }
    }
}

void nh_core_power(nh_device *d) {
    d->reach = d->now;
    fall_asleep(d);
    d->reach = 0;
}

/* ---------------------------------------------------------------- services */

static nh_device *chip(const nh_part *p, const char *service) {
    if (p->index != nh_board.mcu) {
        nh_die("`%s`: %s() is for microcontrollers", nh_parts[p->index].path, service);
    }
    const nh_part *first = p - p->index;
    return (nh_device *)((uint8_t *)(uintptr_t)first - nh_at.parts);
}

/* For services that interfere with the core. */
static nh_device *ready_chip(nh_part *p, const char *service) {
    nh_device *d = chip(p, service);
    if (!nh_core_waits()) {
        nh_die("`%s`: %s() in an edge() that nh_core_ready() has not agreed to", nh_parts[p->index].path, service);
    }
    return d;
}

const nh_firmware *nh_firmware_of(const nh_part *p) {
    return chip(p, "nh_firmware_of")->held ? NULL : nh_program;
}

void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait) {
    nh_device *d = ready_chip(p, "nh_core_clock");
    nh_cpu *c = nh_cpu_at(d);
    if (!period_fs || wait > NH_WAIT_MAX) {
        nh_die("`%s`: nh_core_clock() with a period of %llu fs and %u wait states", nh_parts[p->index].path,
               (unsigned long long)period_fs, wait);
    }
    c->epoch = nh_core_now(d);
    c->target = c->budget = 0;
    c->counter = NH_NO_COUNTER;
    c->period_fs = period_fs;
    c->wait = wait;
    if (d->running) {
        plan(d, c);
    }
}

void nh_core_resume(nh_part *p, nh_time delay) {
    nh_device *d = ready_chip(p, "nh_core_resume");
    nh_cpu *c = nh_cpu_at(d);
    if (!c->period_fs) {
        nh_die("`%s`: nh_core_resume() before nh_core_clock()", nh_parts[p->index].path);
    }
    nh_time now = nh_time_of(d), reached = nh_core_now(d), from = reached > now ? reached : now;
    if (c->asleep) {
        d->reach = reached;
        fall_asleep(d);
        c->asleep = 0;
    }
    c->epoch = delay < NH_NEVER - from ? from + delay : NH_NEVER;
    c->target = c->budget = 0;
    c->counter = NH_NO_COUNTER;
    d->reach = c->epoch;
    if (!d->awake && nh_firmware_of(p) && p->on) {
        d->awake = true;
        d->awake_since = c->epoch;
    }
    if (d->running) {
        plan(d, c);
    }
}

void nh_core_steady(nh_part *p, uint64_t cycles) {
    nh_cpu_at(chip(p, "nh_core_steady"))->stays = cycles;
}

void nh_core_counts(nh_part *p, bool on) {
    nh_cpu *c = nh_cpu_at(ready_chip(p, "nh_core_counts"));
    if (on) {
        c->counts = true;
    } else {
        c->counter = NH_NO_COUNTER;
    }
}

void nh_core_lags(nh_part *p) {
    nh_cpu_at(chip(p, "nh_core_lags"))->lags = true;
}

bool nh_core_ready(nh_part *p) {
    chip(p, "nh_core_ready");
    return nh_core_waits();
}
