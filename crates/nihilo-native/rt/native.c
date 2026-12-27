/* native.c - runs a program that is compiled for this computer in place of its chip's instructions, see nh_native.h.
 *
 * The model of the chip and nh_cortex.c know nothing of it: they take interrupts by moving the registers of an nh_cpu,
 * as ever. Main program and each handler that has begun have a stack of their own here. `pc` says which of them it is:
 * each rests at an address of its own in the vector table, where no instruction stands. */
#include "native.h"
#include "core.h"
#include "host.h"
#include "nh_native.h"

#include <stdlib.h>
#include <string.h>

/* Cycles for a load or store of the drivers with the instruction or two around it: RM0440 and Armv7-M have 2 for the
 * instruction and the buses of the peripherals 2 to 4 more. */
#define ACCESS 6
/* Cycles from one branch to the next with the code of an average driver or control loop. An estimate: joint24 has
 * 5 instructions there, some of them of the floating-point unit or from flash. */
#define WORK 8
/* So many branches without an access: the program waits for something that an interrupt changes. */
#define LONG 4096u

/* The thread, and handlers that interrupt each other: 16 priorities, HardFault and NMI. */
#define LEVELS 19
#define STACK_BYTES ((size_t)256 << 10)

typedef struct level {
    nh_fiber *fiber;
    void (*run)(void);
    uint32_t back; /* what LR held at the start of a handler */
    bool ended;    /* the stack is free for the next one */
} level;

typedef struct program {
    struct program *next;
    const nh_native *n;
    const nh_firmware *f;
    nh_part *p;
    nh_cortex *c;
    int depth; /* the level that runs */
    level levels[LEVELS];
    uint8_t *kept;   /* its variables while another chip with the same image runs */
    uint32_t polled; /* the last access was a read there, */
    uint32_t found;  /* which gave this */
    bool polls;
} program;

/* The variables of an image as they are at a reset. */
typedef struct initial {
    struct initial *next;
    const nh_native *n;
    uint8_t *data;
    program *in; /* whose variables stand there now */
} initial;

static program *programs, *now;
static initial *initials;
static nh_fiber *outside; /* where nh_native_run() waits */
static uint32_t branches; /* since the last access */

static size_t data_of(const nh_native *n) {
    return (size_t)(n->data_end - n->data);
}
static size_t bss_of(const nh_native *n) {
    return (size_t)(n->bss_end - n->bss);
}

static void *room(size_t size) {
    void *at = calloc(1, size ? size : 1);
    if (!at)
        nh_die("no memory for the firmware");
    return at;
}
static void copy(void *to, const void *from, size_t size) {
    if (size)
        memcpy(to, from, size);
}

static initial *initial_of(const nh_native *n) {
    initial *i = initials;
    while (i && i->n != n)
        i = i->next;
    if (!i) {
        i = room(sizeof *i);
        *i = (initial){initials, n, room(data_of(n)), NULL};
        copy(i->data, n->data, data_of(n));
        initials = i;
    }
    return i;
}

static program *program_of(const nh_native *n, const nh_firmware *f, nh_part *p, void *state) {
    program *w = programs;
    while (w && w->p != p)
        w = w->next;
    if (!w) {
        w = room(sizeof *w);
        *w = (program){.next = programs, .n = n, .f = f, .p = p, .kept = room(data_of(n) + bss_of(n))};
        programs = w;
    }
    w->c = state;
    return w;
}

/* The variables of an image stand in one place, and several chips may be flashed with it. */
static void variables(program *w) {
    const nh_native *n = w->n;
    initial *i = initial_of(n);
    if (i->in == w)
        return;
    if (i->in) {
        copy(i->in->kept, n->data, data_of(n));
        copy(i->in->kept + data_of(n), n->bss, bss_of(n));
    }
    copy(n->data, w->kept, data_of(n));
    copy(n->bss, w->kept + data_of(n), bss_of(n));
    i->in = w;
}

/* Where level n rests. */
static uint32_t rests(const program *w, int n) {
    return w->f->flash_base + 4 * (uint32_t)n;
}
static nh_cpu *cpu(const program *w) {
    return &w->c->cpu;
}

static void leave(program *w) {
    nh_fiber_switch(w->levels[w->depth].fiber, outside);
}

/* Lets everything come first that is due before the next access. What was computed since the last one has taken its
 * time. */
static void comes(program *w) {
    nh_cpu *c = cpu(w);
    c->budget -= (int64_t)branches * WORK;
    branches = 0;
    while (c->budget <= 0 || c->asleep || c->flash_until || c->pc != rests(w, w->depth))
        leave(w);
}

/* The body of each stack: one handler after the other. */
static void lives(void *arg) {
    level *l = arg;
    for (;;) {
        l->run();
        /* Only handlers return, and for the core that is a jump to what LR held; bit 0 says Thumb, and is taken away as
         * in nh_cortex.h. */
        program *w = now;
        comes(w);
        l->ended = true;
        w->depth--;
        w->n->event(w->p, w->c, NH_CPU_BAD_FETCH, l->back ^ 1);
        nh_fiber_switch(l->fiber, outside);
    }
}

static void begins(program *w, int depth, void (*run)(void)) {
    level *l = &w->levels[depth];
    w->depth = depth;
    l->run = run;
    l->back = cpu(w)->x[14];
    if (!l->ended) {
        /* New, or of a program that was cut short by a reset. */
        if (l->fiber)
            nh_fiber_end(l->fiber);
        l->fiber = nh_fiber_new(lives, l, STACK_BYTES);
        if (!l->fiber)
            nh_die("no memory for a stack of the firmware");
    }
    l->ended = false;
    cpu(w)->pc = rests(w, depth);
    w->polls = false;
}

/* The core stands where nobody rests: at the start of the program, of a handler, or in what a handler interrupted. */
static void arrives(program *w) {
    uint32_t at = cpu(w)->pc, start;
    for (int i = 0; i <= w->depth; i++)
        if (at == rests(w, i) && w->levels[i].fiber) {
            w->depth = i;
            return;
        }
    memcpy(&start, w->f->flash + 4, sizeof start);
    if (w->c->ipsr == 0 && at == (start & ~1u)) {
        copy(w->n->data, initial_of(w->n)->data, data_of(w->n));
        if (bss_of(w->n))
            memset(w->n->bss, 0, bss_of(w->n));
        branches = 0;
        begins(w, 0, w->n->begin);
        return;
    }
    if (w->c->ipsr >= *w->n->handlers_count || w->depth + 1 >= LEVELS)
        nh_die("`%s`: the firmware arrives at 0x%08x in exception %u, where none of it stands",
               nh_parts[w->p->index].path, at, w->c->ipsr);
    begins(w, w->depth + 1, w->n->handlers[w->c->ipsr]);
}

void nh_native_run(const nh_native *n, const nh_firmware *f, nh_part *p, void *state) {
    program *w = program_of(n, f, p, state);
    nh_cpu *c = cpu(w);
    if (!outside)
        outside = nh_fiber_here();
    now = w;
    variables(w);
    while (c->budget > 0 && !c->asleep) {
        if (c->flash_until) {
            nh_core_awaits_flash(p);
            continue;
        }
        if (c->pc != rests(w, w->depth) || !w->levels[w->depth].fiber)
            arrives(w);
        nh_fiber_switch(outside, w->levels[w->depth].fiber);
    }
    now = NULL;
}

/* ------------------------------------------------------------ for the program */

static uint32_t low(uint32_t value, int bytes) {
    return value & UINT32_MAX >> (32 - 8 * bytes);
}

uint32_t nh_native_read(uint32_t address, int bytes) {
    program *w = now;
    nh_cpu *c = cpu(w);
    comes(w);
    uint32_t value = 0;
    if (address - w->f->flash_base < w->f->flash_size) {
        nh_flash_load(w->p, address, &value, (uint32_t)bytes);
        c->budget -= ACCESS;
        w->polls = false;
        return value;
    }
    c->stays = c->counts = c->showing.width = 0;
    value = low(w->n->read(w->p, w->c, address, bytes), bytes);
    c->budget -= ACCESS;
    if (w->polls && w->polled == address && w->found == value && c->stays && c->budget > 0) {
        /* Whoever reads the same again waits for it to change, which cannot happen before that. */
        c->budget -= c->stays < (uint64_t)c->budget ? (int64_t)c->stays : c->budget;
    }
    w->polls = true;
    w->polled = address;
    w->found = value;
    return value;
}

void nh_native_write(uint32_t address, uint32_t value, int bytes) {
    program *w = now;
    comes(w);
    w->n->write(w->p, w->c, address, value, bytes);
    cpu(w)->budget -= ACCESS;
    w->polls = false;
}

uint32_t nh_native_mask(uint32_t masked) {
    program *w = now;
    comes(w);
    uint32_t was = w->n->csr(w->p, w->c, NH_CORTEX_PRIMASK, NH_CSR_WRITE, masked, true);
    cpu(w)->budget -= 1;
    return was;
}

static void event(nh_cpu_event what) {
    program *w = now;
    comes(w);
    w->n->event(w->p, w->c, what, 0);
    w->polls = false;
    comes(w);
}
void nh_native_sleep(void) {
    event(NH_CPU_WFI);
}
void nh_native_wait(void) {
    event(NH_CPU_WFE);
}

void nh_native_pass(uint32_t cycles) {
    program *w = now;
    comes(w);
    cpu(w)->budget -= cycles;
    w->polls = false;
    comes(w);
}

_Noreturn void nh_native_lacks(const char *what) {
    nh_die("`%s`: firmware compiled for this computer cannot have %s", nh_parts[now->p->index].path, what);
}

_Noreturn void nh_native_gives_up(void) {
    for (;;)
        event(NH_CPU_ILLEGAL);
}

/* clang calls this at each branch of the program, see src/native.rs. */
void __sanitizer_cov_trace_pc(void);
void __sanitizer_cov_trace_pc(void) {
    if (++branches >= LONG)
        comes(now);
}
