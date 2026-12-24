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

void nh_core_stack(nh_device *d, int core, uint32_t sp) {
    const nh_firmware *f = nh_programs[core].firmware;
    nh_core *k = nh_core_at(d, core);
    uint32_t end = f->ram_base + f->ram_size;
    if (sp >= k->sp_min || end - sp > f->ram_size + BELOW) {
        return;
    }
    k->sp_min = sp;
    if (sp < f->stack_limit && !k->stack_told) {
        static const char text[] = "the stack reaches static data";
        k->stack_told = true;
        nh_write_line(d, d->acted, nh_chips[core], true, text, sizeof text - 1);
    }
}

nh_time nh_core_busy(const nh_device *d, int core) {
    const nh_core *k = nh_core_at(d, core);
    return k->awake_for + (k->awake && d->now > k->awake_since ? d->now - k->awake_since : 0);
}

void nh_core_reset_stats(nh_device *d) {
    for (int core = 0; core < nh_board.cores; core++) {
        nh_core *k = nh_core_at(d, core);
        k->awake_for = 0;
        k->awake_since = k->awake_since < d->now ? d->now : k->awake_since;
        k->instructions = 0;
        k->sp_min = UINT32_MAX;
        k->stack_told = false;
    }
}

void nh_core_slept(nh_core *k) {
    if (k->awake) {
        k->awake = false;
        k->awake_for += k->reach > k->awake_since ? k->reach - k->awake_since : 0;
    }
}

/* ----------------------------------------------------------------- running */

void nh_core_run(nh_device *d, int core, nh_time stop) {
    nh_cpu *c = nh_cpu_at(d, core);
    nh_core *k = nh_core_at(d, core);
    const nh_firmware *f = nh_programs[core].firmware;
    int part = nh_chips[core];
    int64_t start = nh_cycle_of(c);
    c->sp_min = UINT32_MAX;
    c->retired = 0;
    nh_core_stack(d, core, c->x[f->stack]);
    d->core = core;
    nh_core_stop(d, stop);
    nh_enter(part, "the firmware");
    d->running = true;
    f->run(nh_part_at(d, part), c);
    d->running = false;
    d->stop = 0;
    d->core = 0; /* which one it was depends on how the run is cut */
    nh_core_stock(d, core);
    c->target = nh_cycle_of(c);
    c->budget = 0;
    bool still = c->target == start && k->awake && !c->asleep && !d->stale && k->reach == nh_core_now(c);
    if (still && !nh_trouble()) {
        nh_die("`%s`: the translated firmware stands still at 0x%08x", nh_parts[part].path, c->pc);
    }
    k->reach = nh_core_now(c);
    if (k->awake && c->asleep) {
        nh_core_slept(k);
    }
}

void nh_core_power(nh_device *d, int core) {
    nh_core *k = nh_core_at(d, core);
    k->reach = d->now;
    nh_core_slept(k);
    k->reach = 0;
}

/* ---------------------------------------------------------------- services */

/* A part that is a microcontroller. */
typedef struct chip {
    nh_device *d;
    int core;
    nh_cpu *cpu;
} chip;

static chip chip_of(const nh_part *p, const char *service) {
    int core = nh_parts[p->index].core;
    if (core < 0) {
        nh_die("`%s`: %s() is for microcontrollers", nh_parts[p->index].path, service);
    }
    const nh_part *first = p - p->index;
    nh_device *d = (nh_device *)((uint8_t *)(uintptr_t)first - nh_at.parts);
    return (chip){d, core, nh_cpu_at(d, core)};
}

/* For services that interfere with the core. */
static chip ready_chip(nh_part *p, const char *service) {
    chip x = chip_of(p, service);
    if (!nh_core_is_here(x.core)) {
        nh_die("`%s`: %s() in an edge() that nh_core_ready() has not agreed to", nh_parts[p->index].path, service);
    }
    return x;
}

/* What it is told while it runs may have to stop it sooner. */
static void stop_anew(chip x) {
    if (x.d->running && x.d->core == x.core) {
        nh_core_stop(x.d, x.d->stop);
    }
}

const nh_firmware *nh_firmware_of(const nh_part *p) {
    chip x = chip_of(p, "nh_firmware_of");
    return nh_core_at(x.d, x.core)->held ? NULL : nh_programs[x.core].firmware;
}

/* The core reads the flash of the image, which does not change. */
void nh_flash_store(nh_part *p, uint32_t address, const void *from, uint32_t bytes) {
    (void)from;
    nh_fault(p, "firmware that writes flash is not modelled (%u bytes at 0x%08x)", (unsigned)bytes, (unsigned)address);
}
void nh_flash_waits(nh_part *p, nh_time until) {
    (void)p;
    (void)until;
}

void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait) {
    chip x = ready_chip(p, "nh_core_clock");
    nh_cpu *c = x.cpu;
    if (!period_fs || wait > NH_WAIT_MAX) {
        nh_die("`%s`: nh_core_clock() with a period of %llu fs and %u wait states", nh_parts[p->index].path,
               (unsigned long long)period_fs, wait);
    }
    c->epoch = nh_core_now(c);
    c->target = c->budget = 0;
    c->counter = NH_NO_COUNTER;
    c->period_fs = period_fs;
    c->wait = wait;
    stop_anew(x);
}

void nh_core_cache(nh_part *p, void *cache, size_t size, uint32_t fill) {
    nh_cpu *c = ready_chip(p, "nh_core_cache").cpu;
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
    chip x = ready_chip(p, "nh_core_resume");
    nh_cpu *c = x.cpu;
    nh_core *k = nh_core_at(x.d, x.core);
    const nh_firmware *f = nh_firmware_of(p);
    if (f && f->cache && !c->cache) {
        nh_die("`%s`: nh_core_resume() before nh_core_cache()", nh_parts[p->index].path);
    }
    if (!c->period_fs) {
        nh_die("`%s`: nh_core_resume() before nh_core_clock()", nh_parts[p->index].path);
    }
    nh_time now = nh_time_of(x.d), reached = nh_core_now(c), from = reached > now ? reached : now;
    if (c->asleep) {
        k->reach = reached;
        nh_core_slept(k);
        c->asleep = 0;
    }
    c->epoch = delay < NH_NEVER - from ? from + delay : NH_NEVER;
    c->target = c->budget = 0;
    c->counter = NH_NO_COUNTER;
    k->reach = c->epoch;
    if (!k->awake && nh_firmware_of(p) && p->on) {
        k->awake = true;
        k->awake_since = c->epoch;
    }
    stop_anew(x);
}

void nh_core_steady(nh_part *p, uint64_t cycles) {
    chip_of(p, "nh_core_steady").cpu->stays = cycles;
}

void nh_core_counts(nh_part *p, bool on) {
    nh_cpu *c = ready_chip(p, "nh_core_counts").cpu;
    if (on) {
        c->counts = true;
    } else {
        c->counter = NH_NO_COUNTER;
    }
}

void nh_core_shows(nh_part *p, const void *from, int width) {
    nh_cpu *c = chip_of(p, "nh_core_shows").cpu;
    size_t at = (size_t)((const uint8_t *)from - (const uint8_t *)c);
    if ((width != 1 && width != 2 && width != 4) || at > nh_parts[p->index].model->state_size - (size_t)width) {
        nh_die("`%s`: nh_core_shows() for %d bytes that are none of its state", nh_parts[p->index].path, width);
    }
    c->showing.from = (uint32_t)at;
    c->showing.width = (uint32_t)width;
}

void nh_core_hides(nh_part *p) {
    nh_cpu *c = ready_chip(p, "nh_core_hides").cpu;
    for (int i = 0; i < NH_KNOWN; i++) {
        c->shown[i].access = 0;
    }
    c->showed = 0;
}

void nh_core_lags(nh_part *p) {
    chip_of(p, "nh_core_lags").cpu->lags = true;
}

bool nh_core_ready(nh_part *p) {
    return nh_core_is_here(chip_of(p, "nh_core_ready").core);
}
