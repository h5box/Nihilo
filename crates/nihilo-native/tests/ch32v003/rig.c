#include "rig.h"

#include "../bench/bench.c"

enum { FLASH = 16384, RAM = 2048, EVENTS = 256, WATCHERS = 4, SYMBOLS = 512, STEADY = 16 };
#define RAM_AT 0x20000000u

bench *b;

typedef struct event {
    nh_time at;
    uint64_t number;
    void (*f)(void *);
    void *arg;
} event;

static struct {
    const char *test;
    uint8_t flash[FLASH];
    nh_firmware image;
    bool programmed, executes;

    /* The core. Its place in time is epoch + cycles * period. */
    bool stands; /* since power-up, until the first nh_core_resume() */
    nh_time epoch;
    uint64_t cycles, period_fs;
    uint32_t wait;
    uint32_t sp_min;
    uint64_t retired;
    bool lag;

    /* What the model has said of its registers, see nh_core_steady(). */
    uint64_t stays;
    bool counts;
    struct nh_known steady[STEADY], counter; /* the value of the counter when r.cycles was 0 */
    int steadies, moves;                     /* `moves` of the bench when the last one was noted */
    struct nh_shown shown[STEADY], showing;
    int shows;

    /* Edges come while the core is on its way, see nh_core_lags(). */
    bool lags, behind, sent_back;

    event events[EVENTS];
    int waiting;
    uint64_t numbers;
    void (*watchers[WATCHERS])(int pin, bool high);
    int watching, told; /* `told` edges have been shown to the watchers */
    void (*wires)(void);
    bool moved; /* the model has been called since the wires settled */
    int faults_seen, wakes;

    struct {
        char name[40];
        uint32_t value;
    } symbols[SYMBOLS];
    int symbol_count;
} r;

/* ------------------------------------------------- what nh_cpu.h asks for */

nh_cpu *cpu(void) {
    return b->state;
}

static nh_time core_time(void) {
    return r.epoch + (nh_time)((unsigned __int128)r.cycles * r.period_fs / 1000);
}

static nh_time core_place(void) {
    nh_time t = r.period_fs ? core_time() : 0;
    return t > b->now ? t : b->now;
}

const nh_firmware *nh_firmware_of(const nh_part *p) {
    (void)p;
    return r.programmed ? &r.image : NULL;
}

/* Cycles count from `t` on. */
static void restart(nh_time t) {
    r.epoch = cpu()->epoch = t;
    r.cycles = 0;
    r.counter.access = 0;
}

void nh_core_lags(nh_part *p) {
    (void)p;
    r.lags = true;
}

bool nh_core_ready(nh_part *p) {
    (void)p;
    r.sent_back = r.behind;
    return !r.behind;
}

void nh_core_reset(nh_part *p) {
    (void)p; /* nothing hangs here */
}
void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait) {
    (void)p;
    CHECK(period_fs > 0 && !r.behind);
    restart(core_place());
    r.period_fs = cpu()->period_fs = period_fs;
    r.wait = wait;
}

void nh_core_passes(nh_part *p) {
    (void)p;
}
void nh_core_resume(nh_part *p, nh_time delay) {
    (void)p;
    CHECK(!r.behind);
    restart(core_place() + delay);
    r.stands = false;
    cpu()->asleep = 0;
}

void nh_core_steady(nh_part *p, uint64_t cycles) {
    (void)p;
    r.stays = cycles;
}

void nh_core_counts(nh_part *p, bool on) {
    (void)p;
    CHECK(!r.behind);
    r.counts = on;
    if (!on)
        r.counter.access = 0;
}

void nh_core_shows(nh_part *p, const void *from, int width) {
    (void)p;
    uint32_t at = (uint32_t)((const uint8_t *)from - (const uint8_t *)b->state);
    CHECK((width == 1 || width == 2 || width == 4) && at + (uint32_t)width <= ch32v003.state_size);
    r.showing = (struct nh_shown){.from = at, .width = (uint32_t)width};
}

void nh_core_hides(nh_part *p) {
    (void)p;
    CHECK(!r.behind);
    r.shows = 0;
}

/* Between the bench and the chip. The core is never there at first. What the chip does then
 * must not touch the core; if it wants the edge later, it must not have done anything. */
static void edge(nh_part *p, void *state, int pin, bool high) {
    size_t size = ch32v003.state_size;
    uint8_t *before = memcpy(malloc(size), state, size), *ram = ch32v003_ram(state);
    r.behind = r.lags;
    r.sent_back = false;
    ch32v003.edge(p, state, pin, high);
    r.behind = false;
    if (r.sent_back) {
        CHECK(!memcmp(state, before, size));
        ch32v003.edge(p, state, pin, high);
    } else if (r.lags) {
        CHECK(!memcmp(state, before, sizeof(nh_cpu)));
        CHECK(!memcmp(ram, before + (ram - (uint8_t *)state), RAM));
    }
    free(before);
}

double rig_hertz(void) {
    return 1e15 / (double)r.period_fs;
}
int rig_wait(void) {
    return (int)r.wait;
}
nh_time rig_resumes(void) {
    return core_time();
}
int rig_wakes(void) {
    return r.wakes;
}
void rig_lag(bool on) {
    r.lag = on;
}

/* The part of nh_cpu that is not the model's. */
static void mark(void) {
    nh_cpu *c = cpu();
    c->period_fs = r.period_fs;
    c->epoch = r.epoch;
    c->target = c->budget = 0x3c3c3c3c3c3c3c3c;
    c->wait = c->sp_min = c->retired = 0x96969696;
}

static void check_marks(void) {
    nh_cpu *c = cpu();
    CHECK(c->period_fs == r.period_fs && c->epoch == r.epoch);
    CHECK(c->target == 0x3c3c3c3c3c3c3c3c && c->budget == 0x3c3c3c3c3c3c3c3c);
    CHECK(c->wait == 0x96969696 && c->sp_min == 0x96969696 && c->retired == 0x96969696);
    CHECK(c->x[0] == 0);
}

/* ------------------------------------------------------------ instructions */

typedef struct op {
    enum { ILLEGAL, CONSTANT, JAL, JALR, BRANCH, LOAD, STORE, WITH_IMM, WITH_REG, CSR, SYSTEM, FENCE } kind;
    uint32_t rd, rs1, rs2;
    uint32_t f; /* funct3; for `sub` and `sra` with bit 3 set */
    uint32_t imm;
} op;

static uint32_t bits(uint32_t v, int high, int low) {
    return v >> low & ((2u << (high - low)) - 1);
}

static uint32_t extend(uint32_t v, int width) {
    return (uint32_t)((int32_t)(v << (32 - width)) >> (32 - width));
}

static op decode(uint32_t w, uint32_t pc) {
    op o = {ILLEGAL, bits(w, 11, 7), bits(w, 19, 15), bits(w, 24, 20), bits(w, 14, 12), extend(w >> 20, 12)};
    switch (w & 0x7f) {
    case 0x37:
        return (op){CONSTANT, o.rd, 0, 0, 0, w & 0xfffff000};
    case 0x17:
        return (op){CONSTANT, o.rd, 0, 0, 0, pc + (w & 0xfffff000)};
    case 0x6f:
        o.imm = bits(w, 31, 31) << 20 | bits(w, 19, 12) << 12 | bits(w, 20, 20) << 11 | bits(w, 30, 21) << 1;
        return (op){JAL, o.rd, 0, 0, 0, extend(o.imm, 21)};
    case 0x67:
        o.kind = o.f ? ILLEGAL : JALR;
        o.rs2 = 0;
        return o;
    case 0x63:
        o.imm = bits(w, 31, 31) << 12 | bits(w, 7, 7) << 11 | bits(w, 30, 25) << 5 | bits(w, 11, 8) << 1;
        return (op){o.f == 2 || o.f == 3 ? ILLEGAL : BRANCH, 0, o.rs1, o.rs2, o.f, extend(o.imm, 13)};
    case 0x03:
        o.kind = o.f == 3 || o.f > 5 ? ILLEGAL : LOAD;
        o.rs2 = 0;
        return o;
    case 0x23:
        return (op){o.f > 2 ? ILLEGAL : STORE, 0, o.rs1, o.rs2, o.f, extend(bits(w, 31, 25) << 5 | o.rd, 12)};
    case 0x13:
        o.kind = WITH_IMM;
        if (o.f == 1 || o.f == 5) {
            uint32_t top = bits(w, 31, 25);
            o.kind = top == 0 || (top == 0x20 && o.f == 5) ? WITH_IMM : ILLEGAL;
            o.imm = o.rs2;
            o.f |= top ? 8 : 0;
        }
        o.rs2 = 0;
        return o;
    case 0x33: {
        uint32_t top = bits(w, 31, 25);
        o.kind = top == 0 || (top == 0x20 && (o.f == 0 || o.f == 5)) ? WITH_REG : ILLEGAL;
        o.f |= top ? 8 : 0;
        return o;
    }
    case 0x73:
        o.kind = o.f == 0 ? SYSTEM : o.f == 4 ? ILLEGAL : CSR;
        o.imm = w >> 20;
        o.rs2 = 0;
        return o;
    case 0x0f:
        return (op){FENCE, 0, 0, 0, 0, 0};
    }
    return o;
}

/* Compressed instructions, by the tables of the RISC-V manual (volume I, "C"). */
static op expand(uint32_t h) {
    uint32_t rd = bits(h, 11, 7), rs2 = bits(h, 6, 2), low = 8 + bits(h, 4, 2), high = 8 + bits(h, 9, 7);
    uint32_t imm6 = extend(bits(h, 12, 12) << 5 | rs2, 6);
    uint32_t word = bits(h, 12, 10) << 3 | bits(h, 6, 6) << 2 | bits(h, 5, 5) << 6;
    uint32_t jump = bits(h, 12, 12) << 11 | bits(h, 11, 11) << 4 | bits(h, 10, 9) << 8 | bits(h, 8, 8) << 10 |
                    bits(h, 7, 7) << 6 | bits(h, 6, 6) << 7 | bits(h, 5, 3) << 1 | bits(h, 2, 2) << 5;
    uint32_t branch =
        bits(h, 12, 12) << 8 | bits(h, 11, 10) << 3 | bits(h, 6, 5) << 6 | bits(h, 4, 3) << 1 | bits(h, 2, 2) << 5;
    static const uint8_t two[] = {8, 4, 6, 7}; /* sub, xor, or, and */
    switch ((h & 3) << 3 | bits(h, 15, 13)) {
    case 0:
        word = bits(h, 12, 11) << 4 | bits(h, 10, 7) << 6 | bits(h, 6, 6) << 2 | bits(h, 5, 5) << 3;
        return (op){word ? WITH_IMM : ILLEGAL, low, 2, 0, 0, word};
    case 2:
        return (op){LOAD, low, high, 0, 2, word};
    case 6:
        return (op){STORE, 0, high, low, 2, word};
    case 8:
        return (op){WITH_IMM, rd, rd, 0, 0, imm6};
    case 9:
        return (op){JAL, 1, 0, 0, 0, extend(jump, 12)};
    case 10:
        return (op){CONSTANT, rd, 0, 0, 0, imm6};
    case 11:
        if (rd == 2) {
            word = bits(h, 12, 12) << 9 | bits(h, 6, 6) << 4 | bits(h, 5, 5) << 6 | bits(h, 4, 3) << 7 |
                   bits(h, 2, 2) << 5;
            return (op){word ? WITH_IMM : ILLEGAL, 2, 2, 0, 0, extend(word, 10)};
        }
        return (op){imm6 ? CONSTANT : ILLEGAL, rd, 0, 0, 0, imm6 << 12};
    case 12:
        switch (bits(h, 11, 10)) {
        case 0:
            return (op){bits(h, 12, 12) ? ILLEGAL : WITH_IMM, high, high, 0, 5, rs2};
        case 1:
            return (op){bits(h, 12, 12) ? ILLEGAL : WITH_IMM, high, high, 0, 13, rs2};
        case 2:
            return (op){WITH_IMM, high, high, 0, 7, imm6};
        }
        return (op){bits(h, 12, 12) ? ILLEGAL : WITH_REG, high, high, low, two[bits(h, 6, 5)], 0};
    case 13:
        return (op){JAL, 0, 0, 0, 0, extend(jump, 12)};
    case 14:
    case 15:
        return (op){BRANCH, 0, high, 0, bits(h, 13, 13), extend(branch, 9)};
    case 16:
        return (op){bits(h, 12, 12) ? ILLEGAL : WITH_IMM, rd, rd, 0, 1, rs2};
    case 18:
        return (op){rd ? LOAD : ILLEGAL, rd, 2, 0, 2, bits(h, 12, 12) << 5 | bits(h, 6, 4) << 2 | bits(h, 3, 2) << 6};
    case 20:
        if (rs2)
            return (op){WITH_REG, rd, bits(h, 12, 12) ? rd : 0, rs2, 0, 0};
        if (!rd)
            return (op){bits(h, 12, 12) ? SYSTEM : ILLEGAL, 0, 0, 0, 0, 1};
        return (op){JALR, bits(h, 12, 12), rd, 0, 0, 0};
    case 22:
        return (op){STORE, 0, 2, rs2, 2, bits(h, 12, 9) << 2 | bits(h, 8, 7) << 6};
    }
    return (op){ILLEGAL, 0, 0, 0, 0, 0};
}

static uint32_t calculate(uint32_t f, uint32_t a, uint32_t c) {
    switch (f) {
    case 0:
        return a + c;
    case 1:
        return a << (c & 31);
    case 2:
        return (int32_t)a < (int32_t)c;
    case 3:
        return a < c;
    case 4:
        return a ^ c;
    case 5:
        return a >> (c & 31);
    case 6:
        return a | c;
    case 7:
        return a & c;
    case 8:
        return a - c;
    }
    return (uint32_t)((int32_t)a >> (c & 31));
}

static bool holds(uint32_t f, uint32_t a, uint32_t c) {
    bool less = f & 2 ? a < c : (int32_t)a < (int32_t)c;
    return (f & 4 ? less : a == c) != (f & 1);
}

/* Where instructions and constants lie, or NULL. */
static uint8_t *memory(uint32_t addr, uint32_t bytes) {
    if (addr <= FLASH - bytes)
        return r.flash + addr;
    if (addr - RAM_AT <= RAM - bytes)
        return ch32v003_ram(b->state) + (addr - RAM_AT);
    return NULL;
}

/* Around every call of the model by the core. */
static void outside_begins(void) {
    b->now = core_time();
    mark();
}
static void outside_ends(void) {
    check_marks();
    r.moved = true;
}

/* What the model has done to its pins reaches the wires, and through them the model again. Never
 * in the middle of an instruction: there the registers of the core are not up to date. */
static void outside_settles(void) {
    if (!r.moved)
        return;
    r.moved = false;
    settle(b);
    if (r.wires)
        r.wires();
}

static void tell(nh_cpu_event e, uint32_t arg) {
    r.steadies = 0;
    outside_begins();
    ch32v003_event(&b->part, b->state, e, arg);
    outside_ends();
}

/* Whether the model has said that a register shows bytes of its state, and what they hold. */
static bool shown(uint32_t addr, int bytes, uint32_t *v) {
    for (int i = 0; i < r.shows; i++) {
        const struct nh_shown *s = &r.shown[i];
        if (s->access != nh_access(addr, bytes))
            continue;
        *v = 0;
        memcpy(v, (const uint8_t *)b->state + s->from, s->width < (uint32_t)bytes ? s->width : (uint32_t)bytes);
        return true;
    }
    return false;
}

/* Keeps what the model has said of a register whose value is `v`. */
static void remember(uint32_t addr, int bytes, uint32_t v, uint64_t cycle) {
    if (r.showing.width) {
        CHECK(!r.stays && !r.counts);
        r.showing.access = nh_access(addr, bytes);
        r.shown[r.shows < STEADY ? r.shows++ : 0] = r.showing;
        return;
    }
    int i = 0;
    while (i < r.steadies && r.steady[i].access != nh_access(addr, bytes))
        i++;
    if (r.counts)
        r.counter = (struct nh_known){nh_access(addr, bytes), NH_NEVER, v - (uint32_t)cycle};
    else if (!r.stays)
        r.steadies = 0;
    else if (i < STEADY)
        r.steady[i] =
            (struct nh_known){nh_access(addr, bytes), cycle + r.stays < cycle ? NH_NEVER : cycle + r.stays, v};
    r.steadies += r.stays && i == r.steadies && i < STEADY;
}

/* What the model has said of its registers is over with every other call of it. */
static void forget_after_calls(void) {
    if (r.moves != b->moves)
        r.steadies = 0;
    r.moves = b->moves;
}

/* Asks the model each time, also for what it has said ahead, which has to be true. A test that
 * plays the program does not come at the start of a cycle, where alone it is known how far the
 * counter is. */
static uint32_t ask(uint32_t addr, int bytes, uint64_t cycle, bool played) {
    r.stays = r.showing.width = 0;
    r.counts = false;
    uint32_t expected;
    bool known = shown(addr, bytes, &expected);
    uint32_t v = ch32v003_read(&b->part, b->state, addr, bytes);
    if (known) {
        CHECK(v == expected);
        return v;
    }
    if (played && r.counts)
        return v;
    if (!played && r.counter.access == nh_access(addr, bytes)) {
        CHECK(v == (uint32_t)r.counter.value + (uint32_t)cycle);
        return v;
    }
    for (int i = 0; i < r.steadies; i++) {
        if (r.steady[i].access == nh_access(addr, bytes) && cycle < r.steady[i].until) {
            CHECK(v == r.steady[i].value);
            return v;
        }
    }
    remember(addr, bytes, v, cycle);
    return v;
}

static uint32_t load(uint32_t addr, uint32_t f) {
    int bytes = 1 << (f & 3);
    uint8_t *m = memory(addr, (uint32_t)bytes);
    uint32_t v = 0;
    if (m) {
        memcpy(&v, m, (size_t)bytes);
    } else {
        forget_after_calls();
        outside_begins();
        v = ask(addr, bytes, r.cycles, false);
        outside_ends();
    }
    return f & 4 || bytes == 4 ? v : extend(v, 8 * bytes);
}

static void store(uint32_t addr, uint32_t f, uint32_t v) {
    int bytes = 1 << (f & 3);
    uint8_t *m = memory(addr, (uint32_t)bytes);
    if (m && m - r.flash >= 0 && m - r.flash < FLASH)
        m = NULL;
    if (m) {
        memcpy(m, &v, (size_t)bytes);
        return;
    }
    r.steadies = 0;
    outside_begins();
    ch32v003_write(&b->part, b->state, addr, bytes == 4 ? v : v & ((1u << 8 * bytes) - 1), bytes);
    outside_ends();
}

typedef struct fetched {
    op o;
    uint32_t length;
    bool found, in_ram, seen; /* seen: others notice what it does */
} fetched;

static fetched fetch(uint32_t pc) {
    fetched i = {0};
    const uint8_t *m = memory(pc, 2);
    if (!m || (pc & 1))
        return i;
    uint32_t w = (uint32_t)(m[0] | m[1] << 8);
    i.length = (w & 3) == 3 ? 4 : 2;
    if (i.length == 4 && !(m = memory(pc, 4)))
        return i;
    w |= i.length == 4 ? (uint32_t)(m[2] | m[3] << 8) << 16 : 0;
    i.found = true;
    i.in_ram = pc >= RAM_AT;
    i.o = i.length == 4 ? decode(w, pc) : expand(w);
    if ((i.o.rd | i.o.rs1 | i.o.rs2) > 15 && !(i.o.kind == CSR && i.o.f > 4 && i.o.rd < 16))
        i.o.kind = ILLEGAL; /* RV32E */
    if (i.o.kind == ILLEGAL)
        i.o.imm = w;
    uint32_t addr = cpu()->x[i.o.rs1 & 15] + i.o.imm;
    bool access = i.o.kind == LOAD || i.o.kind == STORE;
    i.seen = i.o.kind == CSR || i.o.kind == SYSTEM || i.o.kind == ILLEGAL ||
             (access && (!memory(addr, 1u << (i.o.f & 3)) || (i.o.kind == STORE && addr < FLASH)));
    return i;
}

/* Executes one instruction. */
static void step(const fetched *i) {
    nh_cpu *c = cpu();
    uint32_t pc = c->pc, next = pc + i->length, target = 0, value = 0;
    const op *o = &i->o;
    if (!i->found) {
        tell(NH_CPU_BAD_FETCH, pc);
        return;
    }
    uint32_t wait = i->in_ram ? 0 : r.wait, u = c->x[o->rs1 & 15], v = c->x[o->rs2 & 15], addr = u + o->imm;
    uint64_t cost = 1 + (i->length == 4 ? wait : 0) + (o->kind == LOAD || o->kind == STORE);
    bool jumps = o->kind == JAL || o->kind == JALR || (o->kind == BRANCH && holds(o->f, u, v)), writes = false;
    r.retired++;
    switch (o->kind) {
    case CONSTANT:
        value = o->imm;
        writes = true;
        break;
    case JAL:
    case JALR:
        value = next;
        target = o->kind == JAL ? pc + o->imm : addr & ~1u;
        writes = true;
        break;
    case BRANCH:
        target = pc + o->imm;
        break;
    case LOAD:
    case STORE:
        if (addr & ((1u << (o->f & 3)) - 1)) {
            tell(o->kind == LOAD ? NH_CPU_LOAD_MISALIGNED : NH_CPU_STORE_MISALIGNED, addr);
            return;
        }
        if (o->kind == STORE)
            store(addr, o->f, v);
        else
            value = load(addr, o->f);
        writes = o->kind == LOAD;
        break;
    case WITH_IMM:
    case WITH_REG:
        value = calculate(o->f, u, o->kind == WITH_IMM ? o->imm : v);
        writes = true;
        break;
    case CSR:
        r.steadies = 0;
        outside_begins();
        value = ch32v003_csr(&b->part, b->state, (int)(o->imm & 0xfff), (nh_csr_op)((o->f & 3) - 1),
                             o->f & 4 ? o->rs1 : u, (o->f & 3) == 1 || o->rs1);
        outside_ends();
        writes = true;
        break;
    case SYSTEM:
        if (o->imm == 0x105) {
            c->pc = next;
            tell(NH_CPU_WFI, 0);
            if (!cpu()->asleep)
                r.cycles += cost;
        } else if (o->imm == 0x302) {
            nh_time before = r.epoch;
            tell(NH_CPU_MRET, 0);
            if (r.epoch == before)
                r.cycles += cost + 2 + wait;
        } else if (o->imm <= 1) {
            tell(o->imm ? NH_CPU_EBREAK : NH_CPU_ECALL, 0);
        } else {
            tell(NH_CPU_ILLEGAL, o->imm << 20 | 0x73);
        }
        return;
    case FENCE:
        break;
    case ILLEGAL:
        tell(NH_CPU_ILLEGAL, o->imm);
        return;
    }
    c = cpu();
    if (jumps)
        next = target, cost += 2 + wait;
    if (writes && o->rd) {
        c->x[o->rd] = value;
        if (o->rd == 2 && value < r.sp_min && value >= RAM_AT)
            r.sp_min = value;
    }
    c->pc = next;
    r.cycles += cost;
}

/* -------------------------------------------------------------------- time */

void at(nh_time t, void (*f)(void *), void *arg) {
    CHECK(r.waiting < EVENTS);
    r.events[r.waiting++] = (event){t, r.numbers++, f, arg};
}

void watch(void (*w)(int, bool)) {
    CHECK(r.watching < WATCHERS);
    r.watchers[r.watching++] = w;
}

void rig_wires(void (*w)(void)) {
    r.wires = w;
}

/* Index of the event outside that comes first, or -1. */
static int first_event(void) {
    int best = -1;
    for (int i = 0; i < r.waiting; i++)
        if (best < 0 || r.events[i].at < r.events[best].at ||
            (r.events[i].at == r.events[best].at && r.events[i].number < r.events[best].number))
            best = i;
    return best;
}

static void show_edges(void) {
    while (r.told < b->edges) {
        bench_edge e = b->edge[r.told++];
        for (int i = 0; i < r.watching; i++)
            r.watchers[i](e.pin, e.high);
    }
}

/* Whether the core may take one more step although something else is due. */
static bool lags(const fetched *i, nh_time due) {
    bool block_ends = i->o.kind == JAL || i->o.kind == JALR || i->o.kind == BRANCH;
    return r.lag && !i->seen && !block_ends && core_time() < due + 64 * r.period_fs / 1000;
}

static void advance(nh_time until, bool (*done)(void)) {
    for (;;) {
        show_edges();
        if (done && done())
            return;
        int outside = first_event();
        nh_time other = outside < 0 ? NH_NEVER : r.events[outside].at, due = b->wake < other ? b->wake : other;
        if (due > until)
            due = until;
        if (r.executes && b->on && !r.stands && !cpu()->asleep) {
            fetched i = fetch(cpu()->pc);
            if (core_time() < due || (due < until && lags(&i, due))) {
                step(&i);
                outside_settles();
                continue;
            }
        }
        if (due > b->now)
            b->now = due;
        if (b->wake <= b->now && b->on) {
            b->wake = NH_NEVER;
            moved(b);
            mark();
            r.wakes++;
            b->m->wake(&b->part, b->state);
            outside_ends();
            outside_settles();
        } else if (outside >= 0 && other <= b->now) {
            event e = r.events[outside];
            r.events[outside] = r.events[--r.waiting];
            e.f(e.arg);
        } else {
            return;
        }
    }
}

void run_to(nh_time t) {
    advance(t, NULL);
}
void run_for(nh_time t) {
    advance(b->now + t, NULL);
}
bool run_until(bool (*done)(void), nh_time limit) {
    advance(b->now + limit, done);
    return done();
}

/* ------------------------------------------------- the test as the program */

static void played(void) {
    outside_ends();
    outside_settles();
    run_for(0);
}

/* The cycle of the core that is under way. */
static uint64_t cycle_now(void) {
    bool runs = r.period_fs && b->now > r.epoch;
    return runs ? (uint64_t)((unsigned __int128)(b->now - r.epoch) * 1000 / r.period_fs) : 0;
}

static uint32_t get_bytes(uint32_t addr, int bytes) {
    forget_after_calls();
    moved(b);
    r.moves = b->moves;
    mark();
    uint32_t v = ask(addr, bytes, cycle_now(), true);
    played();
    return v;
}
static void set_bytes(uint32_t addr, uint32_t value, int bytes) {
    moved(b);
    mark();
    ch32v003_write(&b->part, b->state, addr, value, bytes);
    played();
}

uint32_t get(uint32_t addr) {
    return get_bytes(addr, 4);
}
uint32_t get16(uint32_t addr) {
    return get_bytes(addr, 2);
}
uint32_t get8(uint32_t addr) {
    return get_bytes(addr, 1);
}
void set(uint32_t addr, uint32_t value) {
    set_bytes(addr, value, 4);
}
void set16(uint32_t addr, uint32_t value) {
    set_bytes(addr, value, 2);
}
void set8(uint32_t addr, uint32_t value) {
    set_bytes(addr, value, 1);
}

uint32_t csr(int number) {
    moved(b);
    mark();
    uint32_t v = ch32v003_csr(&b->part, b->state, number, NH_CSR_SET, 0, false);
    played();
    return v;
}
void set_csr(int number, uint32_t value) {
    moved(b);
    mark();
    ch32v003_csr(&b->part, b->state, number, NH_CSR_WRITE, value, true);
    played();
}

void play(nh_cpu_event e, uint32_t arg) {
    moved(b);
    mark();
    ch32v003_event(&b->part, b->state, e, arg);
    played();
}
void wfi(void) {
    play(NH_CPU_WFI, 0);
}
void mret(void) {
    play(NH_CPU_MRET, 0);
}

enum { HANDLERS = 0x1000, HANDLER = 16 };

void rig_play(uint32_t intsyscr) {
    rig_start(NULL);
    for (uint32_t n = 0; n < VECTORS; n++)
        set(RAM_AT + 4 * n, HANDLERS + HANDLER * n);
    set_csr(MTVEC, RAM_AT | 3);
    set_csr(INTSYSCR, intsyscr);
    set_csr(MSTATUS, 1 << 3);
    cpu()->pc = 0x100;
    cpu()->x[2] = RAM_AT + RAM;
}

void enable(int vector) {
    set(vector < 32 ? PFIC_IENR1 : PFIC_IENR2, BIT(vector & 31));
}
void pend(int vector) {
    set(vector < 32 ? PFIC_IPSR1 : PFIC_IPSR2, BIT(vector & 31));
}
int entered(void) {
    uint32_t n = (cpu()->pc - HANDLERS) / HANDLER;
    return cpu()->pc >= HANDLERS && n < VECTORS ? (int)n : -1;
}

/* ---------------------------------------------------------------- firmware */

static uint32_t half(const uint8_t *p) {
    return (uint32_t)(p[0] | p[1] << 8);
}
static uint32_t word(const uint8_t *p) {
    return half(p) | half(p + 2) << 16;
}

/* An ELF file for RV32: the segments to be loaded, and the names. */
static void load_elf(const char *path) {
    FILE *f = fopen(path, "rb");
    CHECK(f != NULL);
    static uint8_t e[1 << 20];
    size_t size = fread(e, 1, sizeof e, f);
    fclose(f);
    CHECK(size > 52 && size < sizeof e && !memcmp(e, "\177ELF\1\1", 6));
    for (uint32_t i = 0; i < half(e + 44); i++) {
        const uint8_t *h = e + word(e + 28) + i * half(e + 42);
        uint32_t offset = word(h + 4), to = word(h + 12), bytes = word(h + 16);
        if (word(h) != 1 || !bytes)
            continue;
        CHECK(to + bytes <= FLASH);
        memcpy(r.flash + to, e + offset, bytes);
    }
    for (uint32_t i = 0; i < half(e + 48); i++) {
        const uint8_t *sections = e + word(e + 32), *s = sections + i * half(e + 46);
        if (word(s + 4) != 2)
            continue;
        const char *names = (const char *)e + word(sections + word(s + 24) * half(e + 46) + 16);
        for (uint32_t at = 0; at < word(s + 20) && r.symbol_count < SYMBOLS; at += 16) {
            const uint8_t *y = e + word(s + 16) + at;
            if (!names[word(y)] || names[word(y)] == '$')
                continue;
            snprintf(r.symbols[r.symbol_count].name, sizeof r.symbols->name, "%s", names + word(y));
            r.symbols[r.symbol_count++].value = word(y + 4);
        }
    }
}

uint32_t symbol(const char *name) {
    for (int i = 0; i < r.symbol_count; i++)
        if (!strcmp(r.symbols[i].name, name))
            return r.symbols[i].value;
    printf("the firmware has no symbol %s\n", name);
    exit(1);
}

uint32_t word_at(uint32_t addr) {
    CHECK(memory(addr, 4) != NULL);
    return word(memory(addr, 4));
}
uint32_t word_of(const char *name, int index) {
    return word_at(symbol(name) + 4 * (uint32_t)index);
}
int stack_used(void) {
    return (int)(RAM_AT + RAM - r.sp_min);
}
uint64_t instructions(void) {
    return r.retired;
}

/* ------------------------------------------------------------------- tests */

uint32_t random_below(uint32_t *seed, uint32_t n) {
    *seed = *seed * 1664525 + 1013904223;
    return (uint32_t)((uint64_t)(*seed >> 4) * n >> 28);
}

void rig_new(const char *elf) {
    const char *test = r.test;
    bool lag = r.lag;
    if (b)
        bench_free(b);
    memset(&r, 0, sizeof r);
    r.test = test;
    r.lag = lag;
    r.stands = true;
    r.sp_min = ~0u;
    static nh_model model;
    model = ch32v003;
    model.edge = edge;
    b = bench_new(&model, 20);
    bench_volts(b, PIN_VDD, 3.3);
    bench_wire(b, PIN_VDD, NH_HIGH);
    bench_stimulus(b, STIM_CLOCK_ERROR, 0);
    bench_stimulus(b, STIM_SLOW_CLOCK, 128e3);
    bench_stimulus(b, STIM_REFERENCE, 1.2);
    memset(r.flash, 0xff, sizeof r.flash);
    r.image = (nh_firmware){.flash = r.flash, .flash_size = FLASH, .ram_base = RAM_AT, .ram_size = RAM};
    r.programmed = elf != BLANK;
    r.executes = elf && elf != BLANK;
    if (r.executes)
        load_elf(elf);
}

static bool started(void) {
    return !r.stands;
}

void rig_start(const char *elf) {
    rig_new(elf);
    bench_power(b, true);
    CHECK(run_until(started, 100 * NH_MS));
    CHECK(cpu()->pc == 0);
}

void no_fault(void) {
    if (b->faults == r.faults_seen)
        return;
    printf("in %s, unexpected:\n%s", r.test, b->log);
    exit(1);
}

void fault(const char *text) {
    const char *last = b->log + strlen(b->log);
    while (last > b->log && (*last == 0 || *last == '\n' || last[-1] != '\n'))
        last--;
    if (b->faults == r.faults_seen || !strstr(last, text)) {
        printf("in %s, no fault with \"%s\", but\n%s", r.test, text, b->log);
        exit(1);
    }
    r.faults_seen = b->faults;
}

void rig_name(const char *name) {
    r.test = name;
}

void rig_end(void) {
    if (!b)
        return;
    no_fault();
    bench_free(b);
    b = NULL;
}

nh_time edge_of(int pin, bool high, nh_time from, int n) {
    for (int i = 0; i < b->edges; i++)
        if (b->edge[i].at >= from && b->edge[i].pin == pin && b->edge[i].high == high && n-- == 0)
            return b->edge[i].at;
    return NH_NEVER;
}

int edges_of(int pin, nh_time from, nh_time to) {
    int n = 0;
    for (int i = 0; i < b->edges; i++)
        n += b->edge[i].at >= from && b->edge[i].at < to && b->edge[i].pin == pin;
    return n;
}
