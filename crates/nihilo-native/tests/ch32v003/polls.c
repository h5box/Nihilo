/* polls.c - runs waiting.c, translated, on the chip, and says all that can be seen of it.
 *
 *   polls <seed> [cut]
 *
 * The seed decides about the levels that waiting.c starts with, about edges at its pins and
 * about the clock. Edges that the chip can take without the core come while translated code is
 * under way, as with the real runtime. While translated code promises to do nothing that anybody
 * could notice, nothing may reach the chip. With `cut` the run ends every few cycles. Then
 * each piece runs twice, from copies of the same state at different addresses, and has to
 * leave the same bytes. */
#include <inttypes.h>
#include <stdarg.h>
#include <stddef.h>

#include "bench.h"
#include "nh_cpu.h"

/* Services for which the core has to stop, or tells the time. */
#define nh_now now_at_rest
#define nh_wake_at wake_at_rest
#define nh_drive drive_at_rest
#define nh_load load_at_rest
#define nh_fault fault_at_rest
#include "../bench/bench.c"
#undef nh_now
#undef nh_wake_at
#undef nh_drive
#undef nh_load
#undef nh_fault

extern const nh_model ch32v003;
NH_SOC_DECLARE(ch32v003);
NH_SOC_DECLARE(watched);

/* 1 if translated code asks the chip for everything, also for what nobody would notice. */
#ifndef NH_ASK
#define NH_ASK 0
#endif

/* What a run changes besides the state of the chip and the bench. */
typedef struct run {
    bool running, stands, changed, ended;
    nh_time due, line, limit; /* what the core has to stop for; the next edge from outside;
                                 the end of the present piece */
    nh_time calm;             /* nobody notices anything of the core before that */
    uint32_t seed;
    uint64_t retired, faults; /* of these a sum: a loop may run into one with every round */
    struct {
        bool waits, high;
        int pin;
    } aside; /* an edge that the chip is told of when the core has come to it */
} run;

static bench *b;
static run r;
static bool rehearsal;
static enum { HERE, BEHIND, LOOKING } core_is;
static bool sent_back;

/* By how much the clock of the chip is off: not at all; so that cycles take no round number of
 * picoseconds; and so that the core starts between 1 and 2 ps before a cycle of HCLK does. Then the
 * two do not keep their distance, see in_step() in soc/core.c. */
static const double errors[] = {0, 0.0073, -0.0110463};

static nh_cpu *core(void) {
    return b->state;
}

static nh_time first(nh_time a, nh_time b) {
    return a < b ? a : b;
}

static nh_time later(uint64_t cycles) {
    const nh_cpu *c = core();
    uint64_t cycle = (uint64_t)(c->target - c->budget) + cycles;
    return c->epoch + (nh_time)((unsigned __int128)cycle * c->period_fs / 1000);
}
static nh_time core_time(void) {
    return later(0);
}

/* Lets the budget end at the first cycle that does not begin before t. */
static void aim(nh_time t) {
    nh_cpu *c = core();
    int64_t position = c->target - c->budget;
    unsigned __int128 cycles =
        t <= c->epoch ? 0 : ((unsigned __int128)(t - c->epoch) * 1000 + c->period_fs - 1) / c->period_fs;
    c->target = cycles > INT64_MAX / 2 ? INT64_MAX / 2 : (int64_t)cycles;
    c->budget = c->target - position;
}

/* Cycles count from `t` on. */
static void restart(nh_time t) {
    nh_cpu *c = core();
    c->epoch = t;
    c->target = c->budget = 0;
    c->counter = NH_NO_COUNTER;
    if (r.running)
        aim(r.due);
}

/* -------------------------------------------------------------- services */

nh_time nh_now(const nh_part *p) {
    (void)p;
    return r.running ? core_time() : b->now;
}

static void stop_at(nh_time t) {
    if (r.running && t < r.due) {
        r.due = t;
        aim(t);
    }
}

void nh_wake_at(nh_part *p, nh_time t) {
    nh_time now = nh_now(p);
    b->wake = t < now ? now : t;
    stop_at(b->wake);
}

void nh_drive(nh_part *p, int pin, nh_out out) {
    if (b->drive[pin] == out)
        return;
    nh_time now = nh_now(p);
    if (!rehearsal)
        printf("%" PRIu64 " %d %d\n", now, pin, out);
    drive_at_rest(p, pin, out);
    r.changed = true;
    b->now = now;
    stop_at(now);
    if (pin == PIN_PD0 && out == NH_LOW)
        r.line = now + 20 * NH_US;
    r.ended = r.ended || (pin == PIN_PD0 && out == NH_HIGH);
}

/* Another current disturbs the circuit. */
void nh_load(nh_part *p, int pin, double amps) {
    nh_time now = nh_now(p);
    if (!rehearsal)
        printf("%" PRIu64 " %d takes %g A\n", now, pin, amps);
    load_at_rest(p, pin, amps);
    r.changed = true;
    b->now = now;
    stop_at(now);
}

static void add_up(uint64_t value) {
    r.faults = (r.faults ^ value) * 0x100000001b3;
}

void nh_fault(nh_part *p, const char *format, ...) {
    char text[200];
    va_list args;
    va_start(args, format);
    vsnprintf(text, sizeof text, format, args);
    va_end(args);
    add_up(nh_now(p));
    for (const char *t = text; *t; t++)
        add_up((uint8_t)*t);
    b->faults++;
}

const nh_firmware *nh_firmware_of(const nh_part *p) {
    (void)p;
    return &nh_image;
}

void nh_core_reset(nh_part *p) {
    (void)p; /* nothing hangs here */
}
void nh_core_lags(nh_part *p) {
    (void)p;
    core()->lags = true;
}

bool nh_core_ready(nh_part *p) {
    (void)p;
    sent_back = core_is != HERE;
    return !sent_back;
}

void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait) {
    nh_cpu *c = core();
    nh_time reached = core_time();
    (void)p;
    CHECK(core_is == HERE);
    c->period_fs = period_fs;
    c->wait = wait;
    restart(reached);
}

void nh_core_passes(nh_part *p) {
    (void)p;
}
void nh_core_resume(nh_part *p, nh_time delay) {
    nh_time reached = core_time(), now = nh_now(p);
    CHECK(core_is == HERE);
    core()->asleep = 0;
    restart((reached > now ? reached : now) + delay);
    bool out_of_step = (core()->epoch * 1000 + 2000) % core()->period_fs < 999;
    CHECK(!r.stands || out_of_step == (b->stimulus[STIM_CLOCK_ERROR] == errors[2]));
    r.stands = false;
}

void nh_core_steady(nh_part *p, uint64_t cycles) {
    (void)p;
    core()->stays = cycles;
}

void nh_core_counts(nh_part *p, bool on) {
    (void)p;
    CHECK(core_is == HERE);
    if (on)
        core()->counts = true;
    else
        core()->counter = NH_NO_COUNTER;
}

void nh_core_shows(nh_part *p, const void *from, int width) {
    (void)p;
    core()->showing.from = (uint32_t)((const uint8_t *)from - (const uint8_t *)b->state);
    core()->showing.width = (uint32_t)width;
}

void nh_core_hides(nh_part *p) {
    (void)p;
    CHECK(core_is == HERE);
    for (int i = 0; i < NH_KNOWN; i++)
        core()->shown[i].access = 0;
}

/* ------------------------------------------- the chip as translated code sees it */

static void noticed(void) {
    CHECK(NH_ASK || core_time() >= r.calm);
}
uint32_t watched_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    noticed();
    return ch32v003_read(p, state, addr, bytes);
}
void watched_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    noticed();
    ch32v003_write(p, state, addr, value, bytes);
}
uint32_t watched_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    noticed();
    return ch32v003_csr(p, state, csr, op, value, write);
}
void watched_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    noticed();
    ch32v003_event(p, state, event, arg);
}
uint8_t *watched_ram(void *state) {
    return ch32v003_ram(state);
}

/* ----------------------------------------------------------------- edges */

static uint32_t some(uint32_t *seed, uint32_t n) {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    return *seed % n;
}

/* One of the pins to which waiting.c listens takes another level. */
static void line(void) {
    static const int pins[] = {PIN_PC0, PIN_PC3, PIN_PC4, PIN_PC7, PIN_PD6};
    int pin = pins[some(&r.seed, 5)];
    bench_wire(b, pin, bench_level(b, pin) ? NH_LOW : NH_HIGH);
    r.line = b->now + 1 + some(&r.seed, 200 * NH_US);
}

/* Between the bench and the chip. */
static void edge(nh_part *p, void *state, int pin, bool high) {
    CHECK(!r.aside.waits);
    if (core_is == HERE || (core_is == BEHIND && core()->lags)) {
        sent_back = false;
        ch32v003.edge(p, state, pin, high);
        core()->steady = 0;
        r.aside.waits = sent_back;
    } else {
        r.aside.waits = true;
    }
    r.aside.high = high;
    r.aside.pin = pin;
}

static void edge_again(void) {
    r.aside.waits = false;
    edge(&b->part, moved(b), r.aside.pin, r.aside.high);
}

/* --------------------------------------------------------------- the run */

void nh_core_more(nh_part *p, uint64_t quiet, bool looks) {
    (void)p;
    nh_time here = later(0), there = later(quiet);
    r.calm = r.calm > there ? r.calm : there;
    r.running = false;
    core_is = looks ? LOOKING : BEHIND;
    if (r.aside.waits && here >= b->now)
        edge_again();
    while (!r.changed && !r.aside.waits && r.line <= there && r.line < first(b->wake, r.limit)) {
        b->now = r.line;
        line();
    }
    core_is = HERE;
    r.running = true;
    r.due = r.changed || r.aside.waits ? b->now : first(r.limit, first(b->wake, r.line));
    aim(r.due);
}

static void go(uint64_t cycles) {
    nh_cpu *c = core();
    r.limit = later(cycles);
    r.due = first(r.due, r.limit);
    aim(r.due);
    c->sp_min = UINT32_MAX;
    r.running = b->fixed = true;
    nh_image.run(&b->part, c);
    r.running = b->fixed = false;
    /* Nothing that stays depends on where the piece began. */
    r.retired += c->retired;
    c->retired = c->sp_min = 0;
    c->target -= c->budget;
    c->budget = 0;
}

/* Where the bench keeps what it has been told, before the long texts. */
#define TOLD offsetof(bench, said)

typedef struct snapshot {
    run r;
    _Alignas(max_align_t) uint8_t told[TOLD];
    void *state; /* the bytes of it, elsewhere */
    size_t logged;
} snapshot;

static void keep(snapshot *s) {
    s->r = r;
    memcpy(s->told, b, TOLD);
    s->state = malloc(b->m->state_size);
    memcpy(s->state, b->state, b->m->state_size);
    s->logged = strlen(b->log);
}

/* Goes back, to a state at another address. What the bench has noted of edges is only
 * longer. */
static void restore(const snapshot *s) {
    void *state = moved(b);
    bench_edge *noted = b->edge;
    int room = b->room;
    r = s->r;
    memcpy(b, s->told, TOLD);
    b->state = state;
    b->edge = noted;
    b->room = room;
    memcpy(state, s->state, b->m->state_size);
    b->log[s->logged] = 0;
}

static bool same(const snapshot *s) {
    bench *told = (bench *)s->told;
    told->state = b->state;
    told->edge = b->edge;
    told->room = b->room;
    return !memcmp(b->state, s->state, b->m->state_size) && !memcmp(b, s->told, TOLD) && strlen(b->log) == s->logged &&
           r.due == s->r.due && r.line == s->r.line && r.seed == s->r.seed && r.retired == s->r.retired &&
           r.changed == s->r.changed && r.aside.waits == s->r.aside.waits && r.ended == s->r.ended &&
           r.stands == s->r.stands && r.faults == s->r.faults && r.calm == s->r.calm;
}

static void go_twice(uint64_t cycles) {
    static snapshot before, after;
    keep(&before);
    rehearsal = true;
    go(cycles);
    rehearsal = false;
    keep(&after);
    restore(&before);
    go(cycles);
    CHECK(same(&after));
    free(before.state);
    free(after.state);
}

static void advance(uint32_t *cuts) {
    r.due = first(b->wake, r.line);
    if (r.aside.waits) {
        r.calm = 0;
        edge_again();
    } else if (!r.stands && !core()->asleep && core_time() < r.due) {
        if (*cuts)
            go_twice(1 + some(cuts, 60));
        else
            go(1 << 24);
    } else {
        CHECK(r.due < 10 * NH_S);
        b->now = r.due;
        r.calm = 0;
        if (b->now == b->wake) {
            b->wake = NH_NEVER;
            b->m->wake(&b->part, moved(b));
            core()->steady = 0;
        } else {
            line();
        }
    }
    if (r.changed) {
        r.changed = false;
        settle(b);
    }
}

static void print_bytes(const char *what, const void *from, size_t n) {
    const uint8_t *bytes = from;
    printf("%s", what);
    for (size_t i = 0; i < n; i++)
        printf("%s%02x", i % 32 ? "" : "\n", bytes[i]);
    printf("\n");
}

int main(int argc, char **argv) {
    uint32_t seed = argc > 1 ? 1 + (uint32_t)atoi(argv[1]) : 1, cuts = argc > 2 ? 0x9e3779b9u ^ seed : 0;
    nh_model model = ch32v003;
    model.edge = edge;
    b = bench_new(&model, 20);
    bench_volts(b, PIN_VDD, 3.3);
    bench_wire(b, PIN_VDD, NH_HIGH);
    bench_stimulus(b, STIM_CLOCK_ERROR, errors[(seed - 1) % 3]);
    bench_stimulus(b, STIM_SLOW_CLOCK, 128e3);
    bench_stimulus(b, STIM_REFERENCE, 1.2);
    bench_pull_up(b, PIN_PC1);
    bench_pull_up(b, PIN_PC2);
    static const int levels[] = {PIN_PC0, PIN_PC3, PIN_PC4, PIN_PC7};
    for (int i = 0; i < 4; i++)
        bench_wire(b, levels[i], (seed - 1) >> i & 1 ? NH_HIGH : NH_LOW);
    bench_wire(b, PIN_PD6, NH_HIGH);
    r.stands = true;
    r.line = NH_NEVER;
    r.seed = seed * 0x9e3779b9u | 1;
    bench_power(b, true);
    while (!r.ended)
        advance(&cuts);
    printf("%s", b->log);
    printf("%d faults, %" PRIx64 "\n", b->faults, r.faults);
    printf("%" PRIu64 " ps, %" PRIu64 " instructions, at 0x%x\n", core_time(), r.retired, core()->pc);
    print_bytes("registers", core()->x, sizeof core()->x);
    print_bytes("RAM", ch32v003_ram(b->state), nh_image.ram_size);
    print_bytes("state", b->state, b->m->state_size);
    bench_free(b);
    return 0;
}
