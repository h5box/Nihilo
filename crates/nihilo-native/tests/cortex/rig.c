#include "rig.h"

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct nh_part {
    int unused;
};

chip it;
int resets, sleeps, deep_sleeps;
static nh_part part;
static nh_time now, asked, begun;
static uint32_t vectors[256];
static int fault_count;
static char last[300];
static const nh_firmware firmware;

/* ------------------------------------------------- services of the runtime */

nh_time nh_now(const nh_part *p) {
    (void)p;
    return now;
}
void nh_wake_at(nh_part *p, nh_time t) {
    (void)p;
    asked = t;
}
int notes;
void nh_note_once(nh_part *p, const char *format, ...) {
    (void)p, (void)format;
    notes++;
}
void nh_fault(nh_part *p, const char *format, ...) {
    (void)p;
    va_list args;
    va_start(args, format);
    vsnprintf(last, sizeof last, format, args);
    va_end(args);
    fault_count++;
}
const nh_firmware *nh_firmware_of(const nh_part *p) {
    (void)p;
    return &firmware;
}
void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait) {
    (void)p, (void)period_fs, (void)wait;
}
void nh_core_passes(nh_part *p) {
    (void)p;
}
void nh_core_resume(nh_part *p, nh_time delay) {
    (void)p;
    begun = (begun > now ? begun : now) + delay;
    it.core.cpu.asleep = 0;
}
void nh_core_steady(nh_part *p, uint64_t cycles) {
    (void)p, (void)cycles;
}
void nh_core_counts(nh_part *p, bool on) {
    (void)p, (void)on;
}

/* --------------------------------------------------------------- the chip */

static uint8_t *memory(uint32_t addr, int bytes) {
    static uint8_t none[4];
    if (addr - RAM <= RAM_BYTES - (uint32_t)bytes)
        return it.ram + (addr - RAM);
    if (addr <= sizeof vectors - (uint32_t)bytes)
        return (uint8_t *)vectors + addr;
    memset(none, 0, sizeof none);
    return NULL;
}
static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    uint32_t value = 0;
    const uint8_t *at = memory(addr, bytes);
    if (at)
        memcpy(&value, at, (size_t)bytes);
    else
        nh_cortex_refuses(p, state, addr, false);
    return value;
}
static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    uint8_t *at = memory(addr, bytes);
    if (at)
        memcpy(at, &value, (size_t)bytes);
    else
        nh_cortex_refuses(p, state, addr, true);
}
static void reset(nh_part *p, void *state, nh_cortex_reason why) {
    (void)why;
    resets++;
    nh_cortex_reset(p, &arm, state, 0);
}
static nh_time doze(nh_part *p, void *state, bool on, bool deep) {
    (void)p, (void)state;
    sleeps += on;
    deep_sleeps += on && deep;
    return 0;
}

static const char *const names[NH_CORTEX_IRQS] = {[3] = "RTC_WKUP"};
nh_cortex_chip arm = {
    .irqs = 102,
    .systick_divider = 8,
    .calibration = 0x1234,
    .irq_names = names,
    .read = bus_read,
    .write = bus_write,
    .reset = reset,
    .sleep = doze,
};

static void plan(void) {
    nh_wake_at(&part, nh_cortex_due(&it.core));
}

void start(nh_cortex_kind kind) {
    memset(&it, 0, sizeof it);
    now = begun = 0;
    fault_count = resets = sleeps = deep_sleeps = 0;
    arm.kind = kind;
    arm.irqs = kind == NH_CORTEX_M0PLUS ? 32 : 102;
    arm.priority_bits = kind == NH_CORTEX_M0PLUS ? 2 : 4;
    vectors[0] = STACK;
    vectors[1] = CODE | 1;
    for (int n = 2; n < 256; n++)
        vectors[n] = HANDLER(n) | 1;
    nh_cortex_clock(&part, &it, CYCLE * 1000, 0);
    nh_cortex_power(&part, &arm, &it, 0);
    plan();
}
void vector(int n, uint32_t value) {
    vectors[n] = value;
}

static void due(void) {
    while (asked <= now) {
        asked = NH_NEVER;
        nh_cortex_look(&part, &arm, &it);
        plan();
    }
}
void work(uint64_t cycles) {
    nh_time end = now + cycles * CYCLE;
    due();
    while (asked < end) {
        now = asked;
        due();
    }
    now = end;
    due();
}
uint64_t cycle(void) {
    return nh_cortex_cycle(&part, &it);
}
uint64_t begins(void) {
    return begun / CYCLE;
}

uint32_t get(uint32_t addr) {
    uint32_t value = nh_cortex_read(&part, &arm, &it, addr, 4);
    plan();
    due();
    return value;
}
void set(uint32_t addr, uint32_t value) {
    nh_cortex_write(&part, &arm, &it, addr, value, 4);
    plan();
    due();
}
void set8(uint32_t addr, uint32_t value) {
    nh_cortex_write(&part, &arm, &it, addr, value, 1);
    plan();
    due();
}
uint32_t ram(uint32_t addr) {
    uint32_t value;
    memcpy(&value, it.ram + (addr - RAM), 4);
    return value;
}
void event(int what, uint32_t arg) {
    nh_cortex_event(&part, &arm, &it, (nh_cpu_event)what, arg);
    plan();
    due();
}
uint32_t csr(int number, nh_csr_op op, uint32_t value) {
    uint32_t old = nh_cortex_csr(&part, &arm, &it, number, op, value, true);
    plan();
    due();
    return old;
}
void line(int irq, bool on) {
    nh_cortex_line(&part, &arm, &it, irq, on);
    plan();
    due();
}
void core(uint32_t what, uint32_t number, uint32_t reg) {
    event(NH_CPU_CORE, what | number << 8 | reg << 16);
}
void bx(uint32_t to) {
    PC = to ^ 1;
    event(NH_CPU_BAD_FETCH, to ^ 1);
}
void bx_lr(void) {
    bx(X[14]);
}

/* ----------------------------------------------------------------- verdict */

int faults(void) {
    int n = fault_count;
    fault_count = 0;
    return n;
}
bool said(const char *text) {
    bool yes = strstr(last, text);
    if (!yes)
        printf("the last fault: %s\n", last);
    last[0] = 0;
    return yes;
}
void check(bool ok, const char *text, int at) {
    if (!ok) {
        printf("line %d: not %s\n", at, text);
        exit(1);
    }
}
void equal(uint64_t value, uint64_t want, const char *text, int at) {
    if (value != want) {
        printf("line %d: %s is 0x%llx, not 0x%llx\n", at, text, (unsigned long long)value, (unsigned long long)want);
        exit(1);
    }
}
