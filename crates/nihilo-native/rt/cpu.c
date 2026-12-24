/* cpu.c - the processor core between two events.
 *
 * The translated code counts `budget` down to the cycle `target`, the first one
 * that does not begin before the next event. What happens on the way, a pin
 * that changes or a timer that is set, only moves `target` closer: the core
 * stops at the next instruction somebody could notice, the scheduler looks what
 * comes first now, and the core goes on. */
#include "core.h"

#include <stdio.h>

/* ------------------------------------------------------------- measurements */

/* How far below the RAM it still is a stack pointer. */
#define BELOW 0x10000u

void nh_core_stack(nh_device *d, uint32_t sp) {
    const nh_firmware *f = nh_program;
    uint32_t end = f->ram_base + f->ram_size;
    if (sp >= d->sp_min || end - sp > f->ram_size + BELOW) {
        return;
    }
    d->sp_min = sp;
    if (sp < f->stack_limit && !d->stack_told) {
        static const char text[] = "the stack reaches static data";
        d->stack_told = true;
        nh_write_line(d, d->acted, nh_board.mcu, true, text, sizeof text - 1);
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

void nh_core_slept(nh_device *d) {
    if (d->awake) {
        d->awake = false;
        d->awake_for += d->reach > d->awake_since ? d->reach - d->awake_since : 0;
    }
}

/* ----------------------------------------------------------------- running */

void nh_core_run(nh_device *d, nh_time stop) {
    nh_cpu *c = nh_cpu_at(d);
    int64_t start = nh_cycle_of(c);
    c->sp_min = UINT32_MAX;
    c->retired = 0;
    nh_core_stack(d, c->x[nh_program->stack]);
    nh_core_stop(d, stop);
    nh_enter(nh_board.mcu, "the firmware");
    d->running = true;
    nh_program->run(nh_part_at(d, nh_board.mcu), c);
    d->running = false;
    d->stop = 0;
    nh_core_stock(d, c);
    c->target = nh_cycle_of(c);
    c->budget = 0;
    bool still = c->target == start && d->awake && !c->asleep && !d->stale && d->reach == nh_core_now(d);
    if (still && !nh_trouble()) {
        nh_die("`%s`: the translated firmware stands still at 0x%08x", nh_parts[nh_board.mcu].path, c->pc);
    }
    d->reach = nh_core_now(d);
    if (d->awake && c->asleep) {
        nh_core_slept(d);
    }
}

void nh_core_power(nh_device *d) {
    d->reach = d->now;
    nh_core_slept(d);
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
        nh_core_stop(d, d->stop);
    }
}

void nh_core_cache(nh_part *p, void *cache, size_t size, uint32_t fill) {
    nh_cpu *c = nh_cpu_at(ready_chip(p, "nh_core_cache"));
    const nh_firmware *f = nh_firmware_of(p);
    size_t at = (size_t)((const uint8_t *)cache - (const uint8_t *)c), room = nh_parts[p->index].model->state_size;
    if ((f && f->cache != size) || size > room || at > room - size || fill > NH_FILL_MAX) {
        nh_die("`%s`: nh_core_cache() with %zu bytes and %u cycles for a line; its package asks for %zu bytes",
               nh_parts[p->index].path, size, fill, f ? f->cache : 0);
    }
    c->cache = (uint32_t)at;
    c->fill = fill;
}

void nh_core_resume(nh_part *p, nh_time delay) {
    nh_device *d = ready_chip(p, "nh_core_resume");
    nh_cpu *c = nh_cpu_at(d);
    const nh_firmware *f = nh_firmware_of(p);
    if (f && f->cache && !c->cache) {
        nh_die("`%s`: nh_core_resume() before nh_core_cache()", nh_parts[p->index].path);
    }
    if (!c->period_fs) {
        nh_die("`%s`: nh_core_resume() before nh_core_clock()", nh_parts[p->index].path);
    }
    nh_time now = nh_time_of(d), reached = nh_core_now(d), from = reached > now ? reached : now;
    if (c->asleep) {
        d->reach = reached;
        nh_core_slept(d);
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
        nh_core_stop(d, d->stop);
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

void nh_core_shows(nh_part *p, const void *from, int width) {
    nh_cpu *c = nh_cpu_at(chip(p, "nh_core_shows"));
    size_t at = (size_t)((const uint8_t *)from - (const uint8_t *)c);
    if ((width != 1 && width != 2 && width != 4) || at > nh_parts[p->index].model->state_size - (size_t)width) {
        nh_die("`%s`: nh_core_shows() for %d bytes that are none of its state", nh_parts[p->index].path, width);
    }
    c->showing.from = (uint32_t)at;
    c->showing.width = (uint32_t)width;
}

void nh_core_hides(nh_part *p) {
    nh_cpu *c = nh_cpu_at(ready_chip(p, "nh_core_hides"));
    for (int i = 0; i < NH_KNOWN; i++) {
        c->shown[i].access = 0;
    }
    c->showed = 0;
}

void nh_core_lags(nh_part *p) {
    nh_cpu_at(chip(p, "nh_core_lags"))->lags = true;
}

bool nh_core_ready(nh_part *p) {
    chip(p, "nh_core_ready");
    return nh_core_waits();
}
