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

/* The time without a rest that lasts until `end`. Of its start-up nobody expects one. */
static void stretch_ends(const nh_core *k, nh_restless *r, nh_time end) {
    nh_time length = k->rested && end > k->since_rest ? end - k->since_rest : 0;
    if (!length) {
        return;
    }
    int class = 0;
    bool longest = true;
    while (class < NH_STRETCHES - 1 && length >> (NH_STRETCH_BITS + 1 + class)) {
        class ++;
    }
    for (int i = class; i < NH_STRETCHES; i++) {
        longest = longest && r->of[i].most < length;
    }
    r->from = longest ? k->since_rest : r->from;
    r->of[class].most = length > r->of[class].most ? length : r->of[class].most;
    r->of[class].count++;
}

nh_stretch nh_core_stretch(const nh_device *d, int core) {
    const nh_core *k = nh_core_at(d, core);
    nh_restless r = k->restless;
    if (k->awake) {
        stretch_ends(k, &r, d->now);
    }
    nh_stretch s = {.from = r.from};
    for (int i = NH_STRETCHES - 1; i >= 0 && !s.other; i--) {
        s.longest = s.longest ? s.longest : r.of[i].most;
        if (r.of[i].most > s.longest / 2) {
            s.times += r.of[i].count;
        } else {
            s.other = r.of[i].most;
        }
    }
    return s;
}

void nh_core_reset_stats(nh_device *d) {
    for (int core = 0; core < nh_board.cores; core++) {
        nh_core *k = nh_core_at(d, core);
        k->awake_for = 0;
        k->awake_since = k->awake_since < d->now ? d->now : k->awake_since;
        k->since_rest = k->since_rest < d->now ? d->now : k->since_rest;
        memset(&k->restless, 0, sizeof k->restless);
        k->instructions = 0;
        k->bites = 0;
        memset(k->bitten, 0, sizeof k->bitten);
        k->sp_min = UINT32_MAX;
        k->stack_told = false;
    }
}

nh_time nh_core_restless(const nh_device *d, int core) {
    const nh_core *k = nh_core_at(d, core);
    return k->awake && k->rested ? k->since_rest : NH_NEVER;
}
bool nh_core_rested(const nh_device *d, int core) {
    return nh_core_at(d, core)->rested;
}

/* It has worked until `end`, where it rests, or is reset or loses its supply. */
static void works_until(nh_device *d, int core, nh_time end, bool rests) {
    nh_core *k = nh_core_at(d, core);
    stretch_ends(k, &k->restless, end);
    nh_check_busy(d, nh_chips[core], k->rested ? k->since_rest : end, end, rests);
    k->rested = rests;
}

static void stands(nh_device *d, int core, bool rests) {
    nh_core *k = nh_core_at(d, core);
    if (k->awake) {
        k->awake = false;
        nh_core_turn(d, core);
        works_until(d, core, k->reach, rests);
        k->awake_for += k->reach > k->awake_since ? k->reach - k->awake_since : 0;
    }
}

void nh_core_slept(nh_device *d, int core) {
    stands(d, core, true);
}

void nh_core_bitten(nh_device *d, int core) {
    nh_core *k = nh_core_at(d, core);
    nh_cpu_at(d, core)->bitten = false;
    k->bitten[k->bites < NH_BITES_TOLD ? k->bites : NH_BITES_TOLD - 1] = nh_time_of(d);
    k->bites++;
    if (k->awake) {
        works_until(d, core, nh_time_of(d), false);
    }
    k->rested = false;
}

/* ----------------------------------------------------------------- running */

static nh_page *pages_of(const nh_device *d, int core) {
    return (nh_page *)((uint8_t *)(uintptr_t)d + nh_at.pages[core]);
}

void nh_core_run(nh_device *d, int core, nh_time stop) {
    nh_cpu *c = nh_cpu_at(d, core);
    nh_core *k = nh_core_at(d, core);
    const nh_firmware *f = nh_programs[core].firmware;
    int part = nh_chips[core];
    int64_t start = nh_cycle_of(c);
    nh_time origin = c->epoch;
    c->sp_min = UINT32_MAX;
    c->retired = 0;
    nh_core_stack(d, core, c->x[f->stack]);
    c->own = k->wrote ? (const uint8_t *)pages_of(d, core) - (const uint8_t *)c : 0;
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
    /* What starts the core anew within the run, such as an exception, has done something. And while it has asked for
     * its turn, another core may have done what comes first now, such as send a message: then it has let that by. */
    bool still =
        c->epoch == origin && c->target == start && k->awake && !c->asleep && !d->stale && k->reach == nh_core_now(c);
    if (still && !nh_trouble() && !nh_core_lets_by(d, core)) {
        nh_die("`%s`: the translated firmware stands still at 0x%08x", nh_parts[part].path, c->pc);
    }
    k->reach = nh_core_now(c);
    nh_core_turn(d, core);
    if (k->awake && c->asleep) {
        nh_core_slept(d, core);
    }
}

void nh_core_power(nh_device *d, int core) {
    nh_core *k = nh_core_at(d, core);
    k->reach = d->now;
    stands(d, core, false);
    k->rested = false;
    k->reach = 0;
    k->hung = false;
    nh_core_turn(d, core);
}

/* The time in which the core stood has passed for it too. */
void nh_core_goes_on(nh_device *d, int core) {
    nh_core *k = nh_core_at(d, core);
    nh_cpu *c = nh_cpu_at(d, core);
    if (!k->hung) {
        return;
    }
    k->hung = false;
    if (k->awake && nh_core_now(c) < d->now) {
        k->reach = c->epoch = d->now;
        c->target = c->budget = 0;
        c->counter = NH_NO_COUNTER;
    }
    nh_core_turn(d, core);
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

void nh_core_reset(nh_part *p) {
    chip x = ready_chip(p, "nh_core_reset");
    nh_chip_begins(x.d, p->index);
    nh_core_goes_on(x.d, x.core);
}

/* Where it stands in the state. */
static uint32_t cache_at(const nh_part *p, const nh_cpu *c, const void *cache, size_t size, size_t wanted,
                         uint32_t fill, const char *service) {
    size_t at = (size_t)((const uint8_t *)cache - (const uint8_t *)c), room = nh_parts[p->index].model->state_size;
    if (wanted != size || size > room || at > room - size || fill > NH_FILL_MAX) {
        nh_die("`%s`: %s() with %zu bytes and %u cycles for a line; its package asks for %zu bytes",
               nh_parts[p->index].path, service, size, fill, wanted);
    }
    return (uint32_t)at;
}

void nh_core_cache(nh_part *p, void *cache, size_t size, uint32_t fill) {
    nh_cpu *c = ready_chip(p, "nh_core_cache").cpu;
    const nh_firmware *f = nh_firmware_of(p);
    c->cache = cache_at(p, c, cache, size, f ? f->cache : size, fill, "nh_core_cache");
    c->fill = fill;
}

void nh_core_data_cache(nh_part *p, void *cache, size_t size, uint32_t fill, uint32_t wait) {
    nh_cpu *c = ready_chip(p, "nh_core_data_cache").cpu;
    const nh_firmware *f = nh_firmware_of(p);
    if (wait > NH_WAIT_MAX) {
        nh_die("`%s`: nh_core_data_cache() with %u wait states", nh_parts[p->index].path, wait);
    }
    c->data_cache = cache_at(p, c, cache, size, f ? f->data_cache : size, fill, "nh_core_data_cache");
    c->data_fill = fill;
    c->data_wait = wait;
}

void nh_core_maps(nh_part *p, const uint16_t *pages, uint32_t count) {
    nh_cpu *c = ready_chip(p, "nh_core_maps").cpu;
    const nh_firmware *f = nh_firmware_of(p);
    size_t at = (size_t)((const uint8_t *)pages - (const uint8_t *)c), room = nh_parts[p->index].model->state_size;
    if (at > room || count * sizeof *pages > room - at || (f && (!f->mapped || f->flash_size / f->mapped != count))) {
        nh_die("`%s`: nh_core_maps() with %u pages; its package has others", nh_parts[p->index].path, count);
    }
    c->pages = (uint32_t)at;
    c->moved = 0;
    for (uint32_t i = 0; f && i < count; i++) {
        c->moved |= f->expected[i] != NH_NO_PAGE && f->expected[i] != pages[i];
    }
}

/* From the start of the flash; the model is wrong if not all of it is there. */
static uint32_t in_flash(const nh_part *p, uint32_t address, uint32_t bytes, const char *service) {
    const nh_firmware *f = nh_firmware_of(p);
    if (!f || address - f->flash_base >= f->flash_size || bytes > f->flash_size - (address - f->flash_base)) {
        nh_die("`%s`: %s() with %u bytes at 0x%08x, which are not in its flash", nh_parts[p->index].path, service,
               bytes, address);
    }
    return address - f->flash_base;
}

void nh_flash_load(const nh_part *p, uint32_t address, void *to, uint32_t bytes) {
    chip x = chip_of(p, "nh_flash_load");
    nh_flash_get(nh_firmware_of(p), pages_of(x.d, x.core), in_flash(p, address, bytes, "nh_flash_load"), to, bytes);
}

void nh_flash_store(nh_part *p, uint32_t address, const void *from, uint32_t bytes) {
    chip x = ready_chip(p, "nh_flash_store");
    uint32_t at = in_flash(p, address, bytes, "nh_flash_store");
    const char *wrong = nh_flash_put(nh_firmware_of(p), pages_of(x.d, x.core), at, from, bytes);
    if (wrong) {
        nh_fault(p, "%u bytes of the flash at 0x%08x are written: %s", bytes, address, wrong);
        return;
    }
    nh_core_at(x.d, x.core)->wrote = true;
    x.cpu->own = (const uint8_t *)pages_of(x.d, x.core) - (const uint8_t *)x.cpu;
}

void nh_flash_waits(nh_part *p, nh_time until) {
    chip x = ready_chip(p, "nh_flash_waits");
    x.cpu->flash_until = until;
}

void nh_core_awaits_flash(nh_part *p) {
    chip x = ready_chip(p, "nh_core_awaits_flash");
    nh_cpu *c = x.cpu;
    if (c->flash_until > nh_core_now(c)) {
        c->epoch = c->flash_until;
        c->target = c->budget = 0;
        c->counter = NH_NO_COUNTER;
        stop_anew(x);
    }
    c->flash_until = 0;
}

/* Cycles that the entry of an exception stays well below. */
#define LEAD 1000

void nh_core_resume(nh_part *p, nh_time delay) {
    chip x = ready_chip(p, "nh_core_resume");
    nh_cpu *c = x.cpu;
    nh_core *k = nh_core_at(x.d, x.core);
    const nh_firmware *f = nh_firmware_of(p);
    if (f && f->cache && !c->cache) {
        nh_die("`%s`: nh_core_resume() before nh_core_cache()", nh_parts[p->index].path);
    }
    if (f && f->data_cache && !c->data_cache) {
        nh_die("`%s`: nh_core_resume() before nh_core_data_cache()", nh_parts[p->index].path);
    }
    if (f && f->mapped && !c->pages) {
        nh_die("`%s`: nh_core_resume() before nh_core_maps()", nh_parts[p->index].path);
    }
    if (!c->period_fs) {
        nh_die("`%s`: nh_core_resume() before nh_core_clock()", nh_parts[p->index].path);
    }
    nh_time now = nh_time_of(x.d), reached = nh_core_now(c), from = reached > now ? reached : now;
    /* From here on now() of the callback would be then, and whatever the model does to others would push them there. */
    if (x.d->running && x.d->core == x.core && delay / LEAD > c->period_fs / 1000) {
        nh_die("`%s`: nh_core_resume() %.4g us ahead while its program runs; ask for nh_wake_at() and do it there",
               nh_parts[p->index].path, (double)delay / (double)NH_US);
    }
    if (c->asleep) {
        k->reach = reached;
        nh_core_slept(x.d, x.core);
        c->asleep = 0;
    }
    c->epoch = delay < NH_NEVER - from ? from + delay : NH_NEVER;
    c->target = c->budget = 0;
    c->counter = NH_NO_COUNTER;
    k->reach = c->epoch;
    if (!k->awake && f && p->on) {
        k->awake = true;
        k->awake_since = k->since_rest = c->epoch;
    }
    nh_core_turn(x.d, x.core);
    stop_anew(x);
}

void nh_core_passes(nh_part *p) {
    chip x = chip_of(p, "nh_core_passes");
    nh_core *k = nh_core_at(x.d, x.core);
    nh_time now = nh_time_of(x.d);
    works_until(x.d, x.core, now, true);
    k->since_rest = now;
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
