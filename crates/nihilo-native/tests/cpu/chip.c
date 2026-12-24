#include "chip.h"

#include <string.h>

enum { MIE = 1 << 3, MPIE = 1 << 7 };
enum { TIMER = 1 << 7, LINE = 1 << 11 };
enum { FULL_SPEED_FS = 20833333 };

static void arm(nh_part *p, chip *s) {
    bool now = s->reset || s->finished || (s->mstatus & MIE && s->pending & s->mie);
    now |= s->written.done && s->written.done <= nh_now(p);
    nh_time next = s->flag > nh_now(p) && s->flag < s->tick ? s->flag : s->tick;
    next = s->written.done && s->written.done < next ? s->written.done : next;
    nh_wake_at(p, now ? nh_now(p) : next);
}

/* What the counter is. The core starts its cycles up to a picosecond early, so what
 * lies on the border of a cycle may count with it or not: `even` if there is none. */
static uint32_t count(nh_part *p, const chip *s, bool *even) {
    uint64_t fs = (nh_now(p) - s->since) * 1000 + 2000, phase = fs % s->period_fs;
    *even = s->pace == 1 && phase >= 999 && phase < s->period_fs - 999;
    return s->count + (s->pace ? (uint32_t)(fs / s->period_fs / s->pace) : 0);
}

/* It goes on from here in another way. */
static void count_anew(nh_part *p, chip *s) {
    bool even;
    s->count = count(p, s, &even);
    s->since = nh_now(p);
    nh_core_counts(p, false);
}

static void enter(nh_part *p, chip *s, uint32_t cause, uint32_t value) {
    trace(p, "trap", cause, s->cpu.pc, value);
    trace_registers(p, &s->cpu);
    s->mepc = s->cpu.pc;
    s->mcause = cause;
    s->mtval = value;
    s->mstatus = s->mstatus & MIE ? MPIE : 0;
    s->cpu.pc = s->mtvec & ~3u;
}

/* Only where registers are up to date. */
static void interrupt(nh_part *p, chip *s) {
    uint32_t due = s->pending & s->mie;
    if (due && s->cpu.asleep)
        nh_core_resume(p, 3 * NH_NS);
    if (due && s->mstatus & MIE) {
        enter(p, s, 0x80000000u | (due & LINE ? 11 : 7), 0);
        nh_core_resume(p, 100 * NH_NS);
    }
}

static void start(nh_part *p, chip *s) {
    uint32_t starts = s->starts + 1;
    /* RAM keeps what it has. */
    memset(&s->mstatus, 0, offsetof(chip, ram) - offsetof(chip, mstatus));
    s->starts = starts;
    s->tick = NH_NEVER;
    s->since = nh_now(p);
    s->period_fs = FULL_SPEED_FS;
    const nh_firmware *f = nh_firmware_of(p);
    s->cpu.pc = f->flash_base;
    if (ARM) {
        memcpy(&s->cpu.x[13], f->flash, 4);
        memcpy(&s->cpu.pc, f->flash + 4, 4);
        s->cpu.pc ^= 1;
    }
    nh_core_clock(p, FULL_SPEED_FS, chip_wait);
#ifdef CACHE_LINES
    nh_core_cache(p, &s->cache, sizeof s->cache, chip_fill);
#endif
#ifdef DATA_LINES
    nh_core_data_cache(p, &s->data_cache, sizeof s->data_cache, chip_fill, chip_wait);
#endif
    nh_core_resume(p, 0);
    trace(p, "start", starts, 0, 0);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        start(p, state);
}

static void wake(nh_part *p, void *state) {
    chip *s = state;
    if (s->reset)
        start(p, s);
#ifdef PAGES
    if (s->written.done && s->written.done <= nh_now(p)) {
        trace(p, "written", s->written.address, s->written.value, 0);
        nh_flash_store(p, s->written.address, &s->written.value, (uint32_t)s->written.bytes);
        s->written.done = 0;
    }
#endif
    if (s->tick <= nh_now(p)) {
        trace(p, "tick", 0, 0, 0);
        s->tick += s->timer_ns * NH_NS;
        s->pending |= TIMER;
    }
    interrupt(p, s);
    arm(p, s);
}

void chip_line(nh_part *p, chip *s) {
    trace(p, "line", 0, 0, 0);
    s->pending |= LINE;
    s->level++;
    interrupt(p, s);
    arm(p, s);
}

uint8_t *test_chip_ram(void *state) {
    return ((chip *)state)->ram;
}

/* The runner stops as soon as the core comes back. */
static void finish(chip *s, int32_t code) {
    s->code = code;
    s->finished = true;
}

static bool is_scratch(uint32_t address) {
    return (address & ~3u) == REG_SCRATCH || address - REG_PAGE < 4096;
}

static uint32_t read_count(nh_part *p, const chip *s) {
    bool even;
    uint32_t value = count(p, s, &even);
    if (even)
        nh_core_counts(p, true);
    else if (!s->pace)
        nh_core_steady(p, NH_NEVER);
    return value;
}

static uint32_t read_level(nh_part *p, const chip *s) {
    if (s->shut)
        return 0;
    nh_core_shows(p, &s->level, sizeof s->level);
    return s->level;
}

/* It is 0 again as soon as it has been taken. */
static uint32_t take_flag(nh_part *p, chip *s) {
    bool flag = nh_now(p) >= s->flag;
    s->flag = flag ? NH_NEVER : s->flag;
    return flag;
}

static uint32_t get(nh_part *p, chip *s, uint32_t address) {
    switch (address) {
    case REG_COUNT:
        return read_count(p, s);
    case REG_FLAG:
        nh_core_steady(p, NH_NEVER);
        return nh_now(p) >= s->flag;
    case REG_TAKE:
        return take_flag(p, s);
    case REG_LEVEL:
        return read_level(p, s);
    case REG_NOW:
        return (uint32_t)(nh_now(p) / NH_NS);
    case REG_READY:
        return nh_now(p) >= s->ready;
    case REG_BUSY:
        return s->written.done > nh_now(p);
    case REG_ACK:
        return s->pending;
    case REG_RESET:
        return s->starts;
    case VIRT_STATUS:
        return 0x20;
    default:
        nh_fault(p, "nothing to read at %08x", address);
        return 0xdeadbeef;
    }
}

uint32_t test_chip_read(nh_part *p, void *state, uint32_t address, int bytes) {
    noticed(p);
    chip *s = state;
    uint32_t value = 0;
    if (is_scratch(address))
        value = s->scratch >> 8 * (address & 3); /* bits above the size are not cleared */
    else
        value = get(p, s, address);
    trace(p, bytes == 4 ? "r4" : bytes == 2 ? "r2" : "r1", address, value, 0);
    return value;
}

void test_chip_write(nh_part *p, void *state, uint32_t address, uint32_t value, int bytes) {
    noticed(p);
    chip *s = state;
#ifdef PAGES
    /* Takes its time, and what is written comes at the end of it. */
    if (address - FLASH_BASE < FLASH_SIZE) {
        trace(p, "flash", address, value, (uint32_t)bytes);
        s->written = (struct written){nh_now(p) + 7 * NH_US, address, value, bytes};
        nh_flash_waits(p, s->written.done);
        arm(p, s);
        return;
    }
#endif
    trace(p, bytes == 4 ? "w4" : bytes == 2 ? "w2" : "w1", address, value, 0);
    if (is_scratch(address)) {
        memcpy((uint8_t *)&s->scratch + (address & 3), &value, (size_t)bytes);
        return;
    }
    switch (address) {
    case REG_OUT:
    case VIRT_SERIAL:
        say(p, &(uint8_t){(uint8_t)value}, 1);
        break;
    case REG_READY:
        s->ready = nh_now(p) + value * NH_NS;
        break;
    case REG_TIMER:
        s->timer_ns = value;
        s->tick = value ? nh_now(p) + value * NH_NS : NH_NEVER;
        break;
    case REG_ACK:
        s->pending &= ~((value & 1 ? TIMER : 0) | (value & 2 ? LINE : 0));
        break;
    case REG_SPEED:
        count_anew(p, s);
        s->period_fs = (uint64_t)FULL_SPEED_FS * (value & 0xff ? value & 0xff : 1);
        nh_core_clock(p, s->period_fs, value >> 8 & 3);
        break;
    case REG_COUNT:
        count_anew(p, s);
        s->count = value;
        break;
    case REG_PACE:
        count_anew(p, s);
        s->pace = value;
        break;
    case REG_FLAG:
        s->flag = nh_now(p) + value * NH_NS;
        break;
    case REG_LEVEL:
        s->level = (uint16_t)value;
        break;
    case REG_GATE:
        s->shut = value & 1;
        nh_core_hides(p);
        break;
    case REG_PIN:
        disturb(p);
        break;
    case REG_RESET:
        s->reset = true;
        break;
    case VIRT_SWITCH:
        finish(s, 0);
        break;
    default:
        nh_fault(p, address - FLASH_BASE < FLASH_SIZE ? "writing flash is not modelled" : "nothing to write to at %08x",
                 address);
    }
    arm(p, s);
}

uint32_t test_chip_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    noticed(p);
    chip *s = state;
    trace(p, op == NH_CSR_WRITE ? "csrw" : op == NH_CSR_SET ? "csrs" : "csrc", (uint32_t)csr, value, write);
    uint32_t *r;
    switch (csr) {
    case 0x300:
        r = &s->mstatus;
        break;
    case 0x304:
        r = &s->mie;
        break;
    case 0x305:
        r = &s->mtvec;
        break;
    case 0x340:
        r = &s->mscratch;
        break;
    case 0x341:
        r = &s->mepc;
        break;
    case 0x342:
        r = &s->mcause;
        break;
    case 0x343:
        r = &s->mtval;
        break;
    default:
        nh_fault(p, "no control register %03x", csr);
        return 0;
    }
    uint32_t old = *r;
    if (write)
        *r = op == NH_CSR_WRITE ? value : op == NH_CSR_SET ? old | value : old & ~value;
    s->mstatus &= MIE | MPIE;
    arm(p, s);
    return old;
}

/* What lies at an address, NULL if a part of it is outside of the memories. */
static const uint8_t *memory(nh_part *p, const chip *s, uint32_t address, uint32_t size) {
    const nh_firmware *f = nh_firmware_of(p);
    uint32_t ram = address - f->ram_base, flash = address - f->flash_base;
    if (ram < f->ram_size && size <= f->ram_size - ram)
        return s->ram + ram;
    if (flash < f->flash_size && size <= f->flash_size - flash)
        return f->flash + flash;
    return NULL;
}

/* write() and exit(). RV32E has its numbers in t0. */
static void system_call(nh_part *p, chip *s) {
    /* On Arm the numbers are others, in r7, and the arguments begin with r0. */
    uint32_t *x = s->cpu.x, *a = x + (ARM ? 0 : 10);
    uint32_t number = ARM ? x[7] == 4 ? 64 : 93 : x[17] ? x[17] : x[5];
    trace(p, "call", number, a[1], a[2]);
    s->cpu.pc += ARM ? 2 : 4;
    if (number == 64) {
        const uint8_t *from = memory(p, s, a[1], a[2]);
        if (from)
            say(p, from, a[2]);
        else
            nh_fault(p, "%u bytes at %08x are not all there", a[2], a[1]);
        a[0] = from ? a[2] : (uint32_t)-14; /* EFAULT */
    } else {
        finish(s, (int32_t)a[0]);
    }
}

void test_chip_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    static const uint32_t cause[] = {
        [NH_CPU_ECALL] = 11,          [NH_CPU_EBREAK] = 3,           [NH_CPU_ILLEGAL] = 2,
        [NH_CPU_LOAD_MISALIGNED] = 4, [NH_CPU_STORE_MISALIGNED] = 6, [NH_CPU_BAD_FETCH] = 1,
    };
    noticed(p);
    chip *s = state;
    /* A jump that does not hit a whole instruction is not at the address itself. */
    uint32_t why = event == NH_CPU_BAD_FETCH && arg != s->cpu.pc ? 0 : cause[event];
    if (event == NH_CPU_WFI) {
        trace(p, "wfi", s->cpu.pc, 0, 0);
        s->cpu.asleep = 1;
    } else if (event == NH_CPU_MRET) {
        trace(p, "mret", s->mepc, 0, 0);
        s->cpu.pc = s->mepc;
        s->mstatus = s->mstatus & MPIE ? MIE | MPIE : MPIE;
    } else if (event == NH_CPU_ECALL && s->mtvec == 0) {
        system_call(p, s);
    } else if (s->mtvec == 0) {
        nh_fault(p, "exception %u at %08x, %08x", why, s->cpu.pc, arg);
        finish(s, -1);
    } else {
        enter(p, s, why, arg);
    }
    interrupt(p, s);
    arm(p, s);
}

const nh_model test_chip = {.name = "test_chip", .state_size = sizeof(chip), .power = power, .wake = wake};
