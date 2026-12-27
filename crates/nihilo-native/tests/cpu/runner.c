/* runner.c - what nh_cpu.h promises to a processor and its model, without a
 * circuit around it. Cuts the run into pieces wherever it is told to; then
 * every piece also runs on a copy of the state, with the same result, and the
 * state moves to another address after it.
 *
 *   --cut one | <seed>   pieces of one cycle, or of random length
 *   --lines <seed>       pulls the line from outside at random times, and lets other
 *                        things happen of which the chip hears nothing
 *   --end <us>           gives up then; 1 s without
 *   --wait <n>           wait states of the flash after a reset; 1 without
 *   --fill <n>           cycles for a line that is not in the cache; 20 without
 *   --trace <file>       everything that leaves the core, one line each
 *   --registers          and a sum of all registers at each trap
 *   --ram <file>         registers and RAM at the end
 *   --quiet              no console output
 *
 * What the firmware says goes to stdout, a line of numbers to stderr. */
#include "chip.h"

#include <inttypes.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifndef NH_ASK
#define NH_ASK 0
#endif

typedef unsigned __int128 wide;

uint32_t chip_wait = 1, chip_fill = 20;

struct nh_part {
    chip *s;
    bool running;
    nh_time now, wake, due, line, other;
    nh_time end, limit; /* of the whole run and of the present piece */
    uint64_t others;
    FILE *trace;
    bool quiet, rehearsal, registers;
    uint64_t retired, runs;
    uint32_t sp_min, faults;
    int64_t ahead;
    nh_time calm; /* nobody notices anything of the core before that, unless something happens to it */
};

static nh_time later(const nh_cpu *c, uint64_t cycles) {
    return c->epoch + (nh_time)((wide)((uint64_t)(c->target - c->budget) + cycles) * c->period_fs / 1000);
}
static nh_time core_time(const nh_cpu *c) {
    return later(c, 0);
}

/* Lets the budget end at the first cycle that is not before t. */
static void aim(nh_cpu *c, nh_time t) {
    int64_t position = c->target - c->budget, most = position + (1 << 30);
    wide cycles = t <= c->epoch ? 0 : ((wide)(t - c->epoch) * 1000 + c->period_fs - 1) / c->period_fs;
    c->target = cycles > (wide)most ? most : (int64_t)cycles;
    c->budget = c->target - position;
}

/* Cycles count from `t` on. */
static void restart(nh_part *p, nh_time t) {
    nh_cpu *c = &p->s->cpu;
    c->epoch = t;
    c->target = c->budget = 0;
    c->counter = NH_NO_COUNTER;
    if (p->running)
        aim(c, p->due);
}

nh_time nh_now(const nh_part *p) {
    return p->running ? core_time(&p->s->cpu) : p->now;
}
void nh_wake_at(nh_part *p, nh_time t) {
    p->wake = t < nh_now(p) ? nh_now(p) : t;
    if (p->running && p->wake < p->due) {
        p->due = p->wake;
        aim(&p->s->cpu, p->due);
    }
}
const nh_firmware *nh_firmware_of(const nh_part *p) {
    (void)p;
    return &nh_image;
}
void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait) {
    nh_cpu *c = &p->s->cpu;
    /* The core may be a little further than the event that is handled. */
    nh_time reached = c->period_fs ? core_time(c) : 0;
    c->period_fs = period_fs;
    c->wait = wait;
    restart(p, reached);
}
void nh_core_cache(nh_part *p, void *cache, size_t size, uint32_t fill) {
    if (size != nh_image.cache)
        abort();
    p->s->cpu.cache = (uint32_t)((const uint8_t *)cache - (const uint8_t *)p->s);
    p->s->cpu.fill = fill;
}
void nh_core_data_cache(nh_part *p, void *cache, size_t size, uint32_t fill, uint32_t wait) {
    if (size != nh_image.data_cache)
        abort();
    p->s->cpu.data_cache = (uint32_t)((const uint8_t *)cache - (const uint8_t *)p->s);
    p->s->cpu.data_fill = fill;
    p->s->cpu.data_wait = wait;
}
void nh_core_passes(nh_part *p) {
    (void)p;
}
void nh_core_resume(nh_part *p, nh_time delay) {
    nh_time reached = core_time(&p->s->cpu), now = nh_now(p);
    p->s->cpu.asleep = 0;
    restart(p, (reached > now ? reached : now) + delay);
}

void nh_core_awaits_flash(nh_part *p) {
    nh_cpu *c = &p->s->cpu;
    if (c->flash_until > core_time(c))
        restart(p, c->flash_until);
    c->flash_until = 0;
}
void nh_debugger_off(nh_part *p, int pin, bool off) {
    (void)p, (void)pin, (void)off;
}
void nh_level_set(nh_part *p, int pin, bool shows) {
    (void)p, (void)pin, (void)shows;
}
void nh_wears(nh_part *p, uint32_t at, uint32_t bytes, double cycles) {
    (void)p, (void)at, (void)bytes, (void)cycles;
}
void nh_flash_waits(nh_part *p, nh_time until) {
    p->s->cpu.flash_until = until;
}
#ifdef PAGES
void nh_flash_store(nh_part *p, uint32_t address, const void *from, uint32_t bytes) {
    const char *wrong = nh_flash_put(&nh_image, p->s->pages, address - FLASH_BASE, from, bytes);
    if (wrong)
        nh_fault(p, "%s", wrong);
    p->s->cpu.own = (const uint8_t *)p->s->pages - (const uint8_t *)p->s;
}
#endif

void nh_core_steady(nh_part *p, uint64_t cycles) {
    p->s->cpu.stays = cycles;
}
void nh_core_counts(nh_part *p, bool on) {
    if (on)
        p->s->cpu.counts = true;
    else
        p->s->cpu.counter = NH_NO_COUNTER;
}
void nh_core_shows(nh_part *p, const void *from, int width) {
    p->s->cpu.showing.from = (uint32_t)((const uint8_t *)from - (const uint8_t *)p->s);
    p->s->cpu.showing.width = (uint32_t)width;
}
void nh_core_hides(nh_part *p) {
    for (int i = 0; i < NH_KNOWN; i++)
        p->s->cpu.shown[i].access = 0;
}

static void message(nh_part *p, const char *kind, const char *format, va_list list) {
    fprintf(stderr, "%s at %" PRIu64 " ps: ", kind, nh_now(p));
    vfprintf(stderr, format, list);
    fputc('\n', stderr);
}
void nh_fault(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    if (!p->rehearsal)
        message(p, "fault", format, list);
    va_end(list);
    p->faults++;
}
void nh_note(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    if (!p->rehearsal)
        message(p, "note", format, list);
    va_end(list);
}
void nh_note_once(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    if (!p->rehearsal)
        message(p, "note", format, list);
    va_end(list);
}

void trace(nh_part *p, const char *what, uint32_t a, uint32_t b, uint32_t c) {
    if (p->trace && !p->rehearsal)
        fprintf(p->trace, "%" PRIu64 " %s %x %x %x\n", nh_now(p), what, a, b, c);
}
void trace_registers(nh_part *p, const nh_cpu *c) {
    uint32_t sum = 0;
    for (int i = 1; i < 32; i++)
        sum = (sum << 5 | sum >> 27) ^ c->x[i];
    if (p->registers)
        trace(p, "registers", sum, 0, 0);
}
void noticed(nh_part *p) {
    if (!NH_ASK && p->calm && nh_now(p) < p->calm) {
        fprintf(stderr, "the core does something before %" PRIu64 " ps and was to be calm until %" PRIu64 "\n",
                nh_now(p), p->calm);
        exit(1);
    }
    p->calm = 0;
}
void disturb(nh_part *p) {
    p->other = p->due = nh_now(p);
    aim(&p->s->cpu, p->due);
}
void say(nh_part *p, const uint8_t *bytes, uint32_t n) {
    if (!p->quiet && !p->rehearsal)
        fwrite(bytes, 1, n, stdout);
}

static uint64_t next(uint64_t *seed) {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    return *seed ^= *seed << 17;
}

static nh_time first(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* The runtime dates a stack that is too deep by the last of these events. */
static void other(nh_part *p) {
    p->now = p->other;
    trace(p, "other", p->sp_min, 0, 0);
    p->other += next(&p->others) % (2 * NH_US);
}

/* What the core has done since the last time. The stack has not grown while the core was calm. */
static void take_stock(nh_part *p) {
    nh_cpu *c = &p->s->cpu;
    if (c->sp_min < p->sp_min)
        noticed(p);
    p->sp_min = c->sp_min < p->sp_min ? c->sp_min : p->sp_min;
    p->retired += (uint64_t)(int32_t)c->retired;
    c->sp_min = UINT32_MAX;
    c->retired = 0;
}

void nh_core_more(nh_part *p, uint64_t quiet, bool looks) {
    (void)looks;
    nh_cpu *c = &p->s->cpu;
    nh_time there = later(c, quiet), chips = first(p->wake, p->line);
    take_stock(p);
    p->calm = there > p->calm ? there : p->calm;
    p->running = false;
    while (p->other <= there && p->other < first(chips, p->limit))
        other(p);
    p->running = true;
    p->due = first(p->limit, first(chips, p->other));
    aim(c, p->due);
}

/* The state at another address, the old one spoiled. */
static void move(nh_part *p) {
    chip *to = malloc(sizeof *to);
    memcpy(to, p->s, sizeof *to);
    memset(p->s, 0xa5, sizeof *to);
    free(p->s);
    p->s = to;
}

static void run(nh_part *p, int64_t piece) {
    nh_cpu *c = &p->s->cpu;
    p->limit = first(p->end, later(c, (uint64_t)piece));
    p->due = first(p->due, p->limit);
    aim(c, p->due);
    c->sp_min = UINT32_MAX;
    c->retired = 0;
    p->running = true;
    nh_image.run(p, p->s);
    take_stock(p);
    p->running = false;
    c = &p->s->cpu;
    p->ahead = -c->budget > p->ahead ? -c->budget : p->ahead;
    p->runs++;
}

static void run_twice(nh_part *p, int64_t piece) {
    nh_part copy = *p;
    copy.rehearsal = true;
    copy.s = malloc(sizeof *copy.s);
    memcpy(copy.s, p->s, sizeof *copy.s);
    run(&copy, piece);
    run(p, piece);
    if (memcmp(copy.s, p->s, sizeof *copy.s) != 0 || copy.wake != p->wake || copy.other != p->other ||
        copy.faults != p->faults) {
        fprintf(stderr, "a second run from the same state differs\n");
        exit(1);
    }
    free(copy.s);
}

int main(int argc, char **argv) {
    uint64_t cuts = 0, lines = 0;
    const char *ram = NULL;
    nh_part p = {.wake = NH_NEVER, .line = NH_NEVER, .other = NH_NEVER, .end = NH_S, .sp_min = UINT32_MAX};
    for (int i = 1; i < argc; i++) {
        const char *next_word = i + 1 < argc ? argv[i + 1] : "0";
        if (strcmp(argv[i], "--quiet") == 0)
            p.quiet = true;
        if (strcmp(argv[i], "--registers") == 0)
            p.registers = true;
        if (strcmp(argv[i], "--cut") == 0)
            cuts = strcmp(next_word, "one") == 0 ? 1 : 2 + strtoull(next_word, NULL, 0) * 0x9e3779b97f4a7c15;
        if (strcmp(argv[i], "--lines") == 0)
            lines = 1 + strtoull(next_word, NULL, 0) * 0x9e3779b97f4a7c15;
        if (strcmp(argv[i], "--end") == 0)
            p.end = strtoull(next_word, NULL, 0) * NH_US;
        if (strcmp(argv[i], "--wait") == 0)
            chip_wait = (uint32_t)strtoul(next_word, NULL, 0);
        else if (strcmp(argv[i], "--fill") == 0)
            chip_fill = (uint32_t)strtoul(next_word, NULL, 0);
        if (strcmp(argv[i], "--trace") == 0)
            p.trace = fopen(next_word, "w");
        if (strcmp(argv[i], "--ram") == 0)
            ram = next_word;
    }
    p.s = calloc(1, sizeof *p.s);
    p.s->cpu.asleep = 1;
    p.others = lines + 1;
    test_chip.power(&p, p.s, true);
    if (lines) {
        p.line = 50 * NH_US;
        p.other = 30 * NH_US;
    }
    clock_t begun = clock();
    while (!p.s->finished) {
        nh_cpu *c = &p.s->cpu;
        p.due = first(first(p.wake, p.line), first(p.other, p.end));
        if (!c->asleep && core_time(c) < p.due) {
            if (cuts == 0) {
                run(&p, 1 << 30);
            } else {
                run_twice(&p, cuts == 1 ? 1 : (int64_t)(next(&cuts) % 40) + 1);
                move(&p);
            }
            continue;
        }
        p.now = p.due;
        if (p.now == p.end)
            break;
        if (p.now == p.wake) {
            p.wake = NH_NEVER;
            test_chip.wake(&p, p.s);
        } else if (p.now == p.line) {
            p.line += next(&lines) % (15 * NH_US);
            chip_line(&p, p.s);
        } else {
            other(&p);
            continue;
        }
        p.s->cpu.steady = 0;
        p.calm = 0;
    }
    double host = (double)(clock() - begun) / CLOCKS_PER_SEC;
    nh_time reached = core_time(&p.s->cpu);
    fflush(stdout);
    fprintf(stderr,
            "code %d time %" PRIu64 " retired %" PRIu64 " sp %x faults %u ahead %" PRId64 " runs %" PRIu64
            " host %.6f\n",
            p.s->finished ? p.s->code : -1, reached, p.retired, p.sp_min, p.faults, p.ahead, p.runs, host);
    if (ram) {
        FILE *f = fopen(ram, "wb");
        fwrite(p.s->cpu.x, 1, sizeof p.s->cpu.x, f);
        fwrite(p.s->ram, 1, sizeof p.s->ram, f);
        fclose(f);
    }
    if (p.trace)
        fclose(p.trace);
    free(p.s);
    return 0;
}
