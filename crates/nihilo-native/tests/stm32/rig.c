#include "rig.h"

#include "../bench/bench.c"

enum { FLASH_BYTES = 0x80000, EVENTS = 256, WATCHERS = 4, STEADY = 32, VECTORS = 118 };
#define START 0x08000200u
#define HANDLERS 0x08001000u
#define HANDLER 16
#ifdef STM32G031
#define STACK 0x20002000u
#else
#define STACK 0x20005800u
#endif

bench *b;

typedef struct event {
    nh_time at;
    uint64_t number;
    void (*f)(void *);
    void *arg;
} event;

/* A value that the model has promised to keep until something calls it, see nh_core_steady(). */
typedef struct promise {
    uint32_t addr, value;
    int bytes;
    nh_time until;
} promise;

typedef struct cached {
    size_t at, bytes; /* in the state */
    uint32_t fill;
} cached;

static struct {
    const char *test;
    uint8_t flash[FLASH_BYTES];
    nh_firmware image;
    cached code, data;
    uint32_t data_wait;
    uint64_t period_fs;
    uint32_t wait;
    bool stands; /* since power-up, until the first nh_core_resume() */

    uint64_t stays;
    const void *shows;
    int shown_bytes;
    promise promises[STEADY];
    int promised, moves;

    nh_time stalled; /* until then */
    nh_time late;    /* what the last nh_core_resume() was given */
    double draws;    /* from the supply when that was said, A */

    bool lags, behind, sent_back; /* see nh_core_lags() */

    event events[EVENTS];
    int waiting;
    uint64_t numbers;
    void (*watchers[WATCHERS])(int pin, bool high);
    int watching, told; /* `told` edges have been shown to the watchers */
    int faults_seen, wakes, resets;
} r;

/* ------------------------------------------------- what nh_cpu.h asks for */

nh_cortex *core(void) {
    return b->state;
}
const nh_firmware *nh_firmware_of(const nh_part *p) {
    (void)p;
    return &r.image;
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
    (void)p;
    r.resets++;
}
int rig_resets(void) {
    return r.resets;
}
void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait) {
    (void)p;
    CHECK(period_fs > 0 && !r.behind && wait <= NH_WAIT_MAX);
    r.period_fs = period_fs;
    r.wait = wait;
}
void nh_core_passes(nh_part *p) {
    (void)p;
}
void nh_core_resume(nh_part *p, nh_time delay) {
    (void)p;
    r.late = delay;
    CHECK(!r.behind);
    r.stands = false;
    core()->cpu.asleep = 0;
}
void nh_core_steady(nh_part *p, uint64_t cycles) {
    (void)p;
    r.stays = cycles;
}
void nh_core_counts(nh_part *p, bool on) {
    (void)p;
    (void)on;
    CHECK(!r.behind);
}
void nh_core_shows(nh_part *p, const void *from, int width) {
    (void)p;
    size_t at = (size_t)((const uint8_t *)from - (const uint8_t *)b->state);
    CHECK((width == 1 || width == 2 || width == 4) && at + (size_t)width <= CHIP.state_size);
    r.shows = from;
    r.shown_bytes = width;
}
void nh_core_hides(nh_part *p) {
    (void)p;
    CHECK(!r.behind);
}

static void keep(cached *k, const void *cache, size_t size, uint32_t fill) {
    CHECK(!r.behind && fill <= NH_FILL_MAX);
    *k = (cached){(size_t)((const uint8_t *)cache - (const uint8_t *)b->state), size, fill};
}
void nh_core_cache(nh_part *p, void *cache, size_t size, uint32_t fill) {
    (void)p;
    keep(&r.code, cache, size, fill);
}
void nh_core_data_cache(nh_part *p, void *cache, size_t size, uint32_t fill, uint32_t wait) {
    (void)p;
    CHECK(wait <= NH_WAIT_MAX);
    keep(&r.data, cache, size, fill);
    r.data_wait = wait;
}
int rig_fill(void) {
    return (int)r.code.fill;
}
int rig_data_fill(void) {
    return (int)r.data.fill;
}
int rig_data_wait(void) {
    return (int)r.data_wait;
}
/* As if the core had fetched something */
void rig_fetches(void) {
    memset((uint8_t *)b->state + r.code.at, 1, r.code.bytes);
    memset((uint8_t *)b->state + r.data.at, 1, r.data.bytes);
}
static bool holds(const cached *k) {
    for (size_t i = 0; i < k->bytes; i++)
        if (((const uint8_t *)b->state)[k->at + i])
            return true;
    return false;
}
bool rig_cached(void) {
    return holds(&r.code);
}
bool rig_data_cached(void) {
    return holds(&r.data);
}

void nh_flash_load(const nh_part *p, uint32_t address, void *to, uint32_t bytes) {
    (void)p;
    uint32_t at = address - r.image.flash_base;
    CHECK(at < FLASH_BYTES && bytes <= FLASH_BYTES - at);
    memcpy(to, r.flash + at, bytes);
}
void nh_flash_store(nh_part *p, uint32_t address, const void *from, uint32_t bytes) {
    (void)p;
    uint32_t at = address - r.image.flash_base;
    CHECK(at < FLASH_BYTES && bytes <= FLASH_BYTES - at);
    memcpy(r.flash + at, from, bytes);
}
void nh_flash_waits(nh_part *p, nh_time until) {
    (void)p;
    r.stalled = until;
    r.draws = bench_load(b, PIN_VDD);
}
double rig_stalled_amps(void) {
    return r.draws;
}
nh_time rig_stalled(void) {
    return r.stalled;
}

/* Between the bench and the chip. The core is never there at first. What the chip does then
 * must not touch the core; if it wants the edge later, it must not have done anything. */
static void edge(nh_part *p, void *state, int pin, bool high) {
    size_t size = CHIP.state_size;
    uint8_t *before = memcpy(malloc(size), state, size);
    r.behind = r.lags;
    r.sent_back = false;
    CHIP.edge(p, state, pin, high);
    r.behind = false;
    if (r.sent_back) {
        CHECK(!memcmp(state, before, size));
        CHIP.edge(p, state, pin, high);
    } else if (r.lags) {
        CHECK(!memcmp(state, before, sizeof(nh_cortex)));
    }
    free(before);
}

nh_time rig_late(void) {
    return r.late;
}
double rig_hertz(void) {
    return 1e15 / (double)r.period_fs;
}
int rig_wait(void) {
    return (int)r.wait;
}
bool rig_runs(void) {
    return !r.stands && !core()->cpu.asleep;
}
int rig_wakes(void) {
    return r.wakes;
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

static void advance(nh_time until, bool (*done)(void)) {
    for (;;) {
        show_edges();
        if (done && done())
            return;
        int outside = first_event();
        nh_time other = outside < 0 ? NH_NEVER : r.events[outside].at, talk = talk_due(b);
        nh_time due = b->wake < other ? b->wake : other;
        due = talk < due ? talk : due;
        if (due > until)
            due = until;
        if (due > b->now)
            b->now = due;
        if (talk <= b->now) {
            talk_step(b);
        } else if (b->wake <= b->now && b->on) {
            b->wake = NH_NEVER;
            r.wakes++;
            b->m->wake(&b->part, moved(b));
            settle(b);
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
    settle(b);
    run_for(0);
}

static uint32_t mask_of(int bytes) {
    return ~0u >> (32 - 8 * bytes);
}

static uint32_t get_bytes(uint32_t addr, int bytes) {
    if (r.moves != b->moves)
        r.promised = 0;
    moved(b);
    r.stays = 0;
    r.shows = NULL;
    uint32_t v = JOINED(CHIP, _read)(&b->part, b->state, addr, bytes);
    for (int i = 0; i < r.promised; i++) {
        const promise *was = &r.promises[i];
        if (was->addr == addr && was->bytes == bytes && b->now < was->until)
            CHECK(v == was->value);
    }
    if (r.shows) {
        uint32_t shown = 0;
        memcpy(&shown, r.shows, (size_t)r.shown_bytes);
        CHECK(v == (shown & mask_of(bytes)));
    }
    if (!r.stays && !r.shows)
        r.promised = 0; /* such a read may have changed something, see nh_core_steady() */
    if (r.stays && r.promised < STEADY) {
        nh_time until = r.stays == NH_NEVER ? NH_NEVER : b->now + r.stays * (r.period_fs / 1000);
        r.promises[r.promised++] = (promise){addr, v, bytes, until};
    }
    r.moves = b->moves;
    played();
    return v;
}
static void set_bytes(uint32_t addr, uint32_t value, int bytes) {
    JOINED(CHIP, _write)(&b->part, moved(b), addr, value, bytes);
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
void set_bits(uint32_t addr, uint32_t bits) {
    set(addr, get(addr) | bits);
}
void clear_bits(uint32_t addr, uint32_t bits) {
    set(addr, get(addr) & ~bits);
}

void rig_primask(uint32_t value) {
    JOINED(CHIP, _csr)(&b->part, moved(b), NH_CORTEX_PRIMASK, NH_CSR_WRITE, value, true);
    played();
}

uint8_t *rig_flash(void) {
    return r.flash;
}

uint8_t *rig_ram(void) {
    b->fixed = true;
    return JOINED(CHIP, _ram)(b->state);
}

bool wait_bits(uint32_t addr, uint32_t mask, uint32_t value, nh_time limit) {
    for (nh_time end = b->now + limit;; run_for(100 * NH_NS)) {
        if ((get(addr) & mask) == value)
            return true;
        if (b->now > end)
            return false;
    }
}

void play(nh_cpu_event e, uint32_t arg) {
    JOINED(CHIP, _event)(&b->part, moved(b), e, arg);
    played();
}
void wfi(void) {
    play(NH_CPU_WFI, 0);
}

#define NVIC_ISER 0xe000e100u
#define NVIC_IPR 0xe000e400u
void enable(int irq) {
    set(NVIC_ISER + 4 * (uint32_t)(irq / 32), 1u << irq % 32);
}
void priority(int irq, int priority) {
#ifdef STM32G031 /* two bits, and only words can be written */
    uint32_t word = NVIC_IPR + (uint32_t)(irq & ~3), at = 8 * (uint32_t)(irq & 3);
    set(word, (get(word) & ~(255u << at)) | (uint32_t)priority << (at + 6));
#else
    set8(NVIC_IPR + (uint32_t)irq, (uint32_t)priority << 4);
#endif
}
int entered(void) {
    uint32_t n = core()->ipsr;
    if (!n)
        return NO_HANDLER;
    CHECK(core()->cpu.pc == HANDLERS + HANDLER * n);
    return (int)n - 16;
}
void leave(void) {
    CHECK(core()->ipsr);
    uint32_t to = core()->cpu.x[14] & ~1u;
    core()->cpu.pc = to;
    play(NH_CPU_BAD_FETCH, to);
}

/* ------------------------------------------------------------------- tests */

uint32_t random_below(uint32_t *seed, uint32_t n) {
    *seed = *seed * 1664525 + 1013904223;
    return (uint32_t)((uint64_t)(*seed >> 4) * n >> 28);
}

static void vector(uint32_t n, uint32_t value) {
    memcpy(r.flash + 4 * n, &value, 4);
}

void rig_new(void) {
    const char *test = r.test;
    if (b)
        bench_free(b);
    memset(&r, 0, sizeof r);
    r.test = test;
    r.stands = true;
    static nh_model model;
    model = CHIP;
    model.edge = edge;
    b = bench_new(&model, PINS);
#ifdef STM32G031
    static const int supplies[] = {PIN_VDD};
#else
    static const int supplies[] = {PIN_VDD, PIN_VDDA, PIN_VREF, PIN_VBAT};
#endif
    for (size_t i = 0; i < sizeof supplies / sizeof *supplies; i++) {
        bench_volts(b, supplies[i], 3.3);
        bench_wire(b, supplies[i], NH_HIGH);
    }
    bench_stimulus(b, STIM_CLOCK_ERROR, 0);
    bench_stimulus(b, STIM_SLOW_CLOCK, 32e3);
    bench_stimulus(b, STIM_REFERENCE, 1.212);
#ifndef STM32G031
    for (int i = STIM_ADC_OFFSET; i <= STIM_ADC_NOISE; i++) /* codes can be foretold; adc.c tries the errors */
        bench_stimulus(b, i, 0);
#endif
    memset(r.flash, 0xff, sizeof r.flash);
    vector(0, STACK);
    vector(1, START | 1);
    for (uint32_t n = 2; n < VECTORS; n++)
        vector(n, (HANDLERS + HANDLER * n) | 1);
    r.image =
        (nh_firmware){.flash = r.flash, .flash_base = 0x08000000, .flash_size = FLASH_BYTES, .ram_base = 0x20000000};
}

static bool started(void) {
    return !r.stands;
}

void rig_start(void) {
    rig_start_with(0);
}
void rig_start_with(double crystal) {
    rig_new();
#ifdef STM32G031
    CHECK(!crystal); /* It has no pins for one. */
#else
    bench_param(b, PARAM_HSE, crystal);
#endif
    rig_on();
}

void rig_off(void) {
    bench_power(b, false);
    r.stands = true;
    r.stalled = 0;
}

bool rig_is_on(void) {
    return b->on;
}

void rig_on(void) {
    bench_power(b, true);
    CHECK(run_until(started, 100 * NH_MS));
    CHECK(core()->cpu.pc == START);
}

void no_fault(void) {
    if (b->faults == r.faults_seen)
        return;
    printf("%s: not expected:\n%s", r.test, b->log);
    exit(1);
}

void expect_fault(const char *text) {
    const char *last = b->log, *end = b->log + strlen(b->log);
    for (const char *line = b->log; line < end; line = strchr(line, '\n') + 1)
        if (strstr(line, "FAULT ") && strstr(line, "FAULT ") < strchr(line, '\n'))
            last = line;
    if (b->faults != r.faults_seen + 1 || !strstr(last, text)) {
        printf("%s: expected one fault with \"%s\", not\n%s", r.test, text, b->log);
        exit(1);
    }
    r.faults_seen = b->faults;
}

void rig_end(void) {
    no_fault();
}

void test(const char *name) {
    fprintf(stderr, "%s\n", name); /* shown if it is the one that fails */
    r.test = name;
}

int verdict(void) {
    printf("ok\n");
    return 0;
}

#ifdef STM32G031
void rig_fast(void) {
    enum { PLL = 2 };
    set(FLASH_ACR, 0x700 | 2);
    CHECK((get(FLASH_ACR) & 7) == 2);
    set(RCC_PLLCFGR, 2 | 8 << 8 | BIT(28) | 1 << 29); /* 16 MHz * 8 / 2 */
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    set(RCC_CFGR, PLL);
    CHECK(wait_bits(RCC_CFGR, 7 << 3, PLL << 3, NH_MS));
    set(RCC_IOPENR, 0x2f);
    set_bits(RCC_APB1ENR, BIT(28)); /* PWR */
    set_bits(RCC_APB2ENR, BIT(0));
    CHECK_NEAR(rig_hertz(), 64e6, 200);
}
#else
void rig_fast(void) {
    enum { DIVIDED = 8 << 4, PLL = 3 };
    set_bits(RCC_APB1ENR, BIT(28)); /* PWR */
    set(PWR_CR5, 0);
    CHECK(wait_bits(PWR_SR2, BIT(10), 0, NH_MS));
    set(FLASH_ACR, 0x700 | 4);
    CHECK((get(FLASH_ACR) & 15) == 4);
    set(RCC_PLLCFGR, 2 | 3 << 4 | 85 << 8 | BIT(24)); /* 16 MHz / 4 * 85 / 2 */
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    set(RCC_CFGR, DIVIDED | PLL);
    CHECK(wait_bits(RCC_CFGR, 12, 12, NH_MS));
    run_for(NH_US);
    set(RCC_CFGR, PLL);
    set(RCC_AHB2ENR, 0x7f);
    set_bits(RCC_APB2ENR, BIT(0));
    CHECK_NEAR(rig_hertz(), 170e6, 500);
}
#endif
