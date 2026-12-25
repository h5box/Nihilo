#include "chip.h"

#include <string.h>

enum { LINE = 5, PERIOD_FS = 10000000 };

/* What lies at an address, NULL if a part of it is outside of the memories. */
static uint8_t *memory(nh_part *p, chip *s, uint32_t address, uint32_t size) {
    uint32_t ram = address - RAM_BASE, flash = address - FLASH_BASE;
    if (ram < RAM_SIZE && size <= RAM_SIZE - ram)
        return s->ram + ram;
    if (flash < FLASH_SIZE && size <= FLASH_SIZE - flash)
        return (uint8_t *)(uintptr_t)nh_firmware_of(p)->flash + flash;
    return NULL;
}

static uint32_t bus_read(nh_part *p, void *state, uint32_t address, int bytes) {
    uint32_t value = 0;
    const uint8_t *from = memory(p, state, address, (uint32_t)bytes);
    if (from) {
        memcpy(&value, from, (size_t)bytes);
    } else {
        nh_fault(p, "nothing to read at %08x", address);
        nh_cortex_refuses(p, state, address, false);
    }
    return value;
}
static void bus_write(nh_part *p, void *state, uint32_t address, uint32_t value, int bytes) {
    chip *s = state;
    if (address - RAM_BASE <= RAM_SIZE - (uint32_t)bytes) {
        memcpy(s->ram + (address - RAM_BASE), &value, (size_t)bytes);
    } else {
        nh_fault(p, "nothing to write to at %08x", address);
        nh_cortex_refuses(p, state, address, true);
    }
}

static const nh_cortex_chip arm;

static void start(nh_part *p, void *state, nh_cortex_reason why) {
    trace(p, "start", why, 0, 0);
    nh_cortex_reset(p, &arm, state, 0);
}
static const nh_cortex_chip arm = {
    .kind = KIND,
    .irqs = 32,
    .priority_bits = KIND == NH_CORTEX_M0PLUS ? 2 : 4,
    .vectors = FLASH_BASE,
    .cpuid = 0x410fd213,
    .secure = true,
    .read = bus_read,
    .write = bus_write,
    .reset = start,
};

static void plan(nh_part *p, chip *s) {
    nh_wake_at(p, s->finished ? nh_now(p) : nh_cortex_due(&s->core));
}
static void trace_core(nh_part *p, const char *what, uint32_t a, uint32_t b, const chip *s) {
    uint32_t sum = s->core.ipsr;
    for (int i = 0; i < NH_FLAGS; i++)
        sum = (sum << 5 | sum >> 27) ^ s->cpu.flags[i];
    for (int i = 0; i < 32; i++)
        sum = (sum << 5 | sum >> 27) ^ s->cpu.s[i];
    trace(p, what, a, b, sum);
    trace_registers(p, &s->cpu);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_cortex_clock(p, state, PERIOD_FS, chip_wait);
    nh_cortex_power(p, &arm, state, 0);
    plan(p, state);
}
static void wake(nh_part *p, void *state) {
    chip *s = state;
    trace_core(p, "wake", s->cpu.pc, 0, s);
    nh_cortex_look(p, &arm, s);
    plan(p, s);
}
void chip_line(nh_part *p, chip *s) {
    trace(p, "line", 0, 0, 0);
    nh_cortex_pulse(p, &arm, s, LINE);
    plan(p, s);
}

uint8_t *test_chip_ram(void *state) {
    return ((chip *)state)->ram;
}
uint32_t test_chip_read(nh_part *p, void *state, uint32_t address, int bytes) {
    noticed(p);
    uint32_t value =
        nh_cortex_owns(address) ? nh_cortex_read(p, &arm, state, address, bytes) : bus_read(p, state, address, bytes);
    trace(p, "read", address, value, (uint32_t)bytes);
    plan(p, state);
    return value;
}
void test_chip_write(nh_part *p, void *state, uint32_t address, uint32_t value, int bytes) {
    noticed(p);
    trace(p, "write", address, value, (uint32_t)bytes);
    if (nh_cortex_owns(address))
        nh_cortex_write(p, &arm, state, address, value, bytes);
    else
        bus_write(p, state, address, value, bytes);
    plan(p, state);
}
uint32_t test_chip_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    noticed(p);
    trace(p, "special", (uint32_t)csr, value, (uint32_t)op << 1 | write);
    uint32_t old = nh_cortex_csr(p, &arm, state, csr, op, value, write);
    plan(p, state);
    return old;
}

/* What the program asks a debugger for, by "Semihosting for AArch32 and AArch64": r0 is the number,
 * r1 points at the arguments. */
static void debugger(nh_part *p, chip *s) {
    enum { OPEN = 1, WRITE0 = 4, WRITE = 5, EXIT = 0x18 };
    const uint32_t *args = (const uint32_t *)(const void *)memory(p, s, s->cpu.x[1], 12);
    if (s->cpu.x[0] == OPEN) {
        s->cpu.x[0] = 1;
    } else if (s->cpu.x[0] == WRITE && args && memory(p, s, args[1], args[2])) {
        say(p, memory(p, s, args[1], args[2]), args[2]);
        s->cpu.x[0] = 0;
    } else if (s->cpu.x[0] == EXIT) {
        s->finished = true;
        s->code = s->cpu.x[1] == 0x20026 ? 0 : 1;
    } else {
        nh_fault(p, "the debugger does not know request %u", s->cpu.x[0]);
        s->finished = true;
        s->code = -1;
    }
}

void test_chip_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    noticed(p);
    chip *s = state;
    trace_core(p, "event", event, s->cpu.pc, s);
    const uint8_t *insn = event == NH_CPU_EBREAK ? memory(p, s, s->cpu.pc, 2) : NULL;
    if (insn && insn[0] == 0xab) {
        s->cpu.pc += 2;
        debugger(p, s);
    } else {
        nh_cortex_event(p, &arm, state, event, arg);
    }
    plan(p, s);
}

const nh_model test_chip = {.name = "test_chip", .state_size = sizeof(chip), .power = power, .wake = wake};
