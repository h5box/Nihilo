/* frame.c - the skeleton of an RP2040 or RP2350: refusals, the time, the way to the blocks and the functions that the
 * runtime calls. The file of the chip, which includes this one behind its blocks, has the lists of what there is and
 * its buses. SOC_NAME(x) makes the names that NH_SOC_DECLARE has declared, SOC_ARM is what nh_cortex.h has to know. */

static uint32_t assemble(const uint8_t *from, int bytes) {
    uint32_t v = 0;
    memcpy(&v, from, (size_t)bytes);
    return v;
}

static void refuse(nh_part *p, const char *what) {
    nh_fault(p, "%s is not modelled", what);
}

static uint32_t no_register(nh_part *p, const char *unit, uint32_t reg) {
    nh_core_steady(p, 0);
    nh_fault(p, "%s has no such register at offset 0x%03x", unit, (unsigned)reg);
    return 0;
}

static uint32_t put(uint32_t old, uint32_t value, how how) {
    return how == PUT ? value : how == FLIP ? old ^ value : how == SET ? old | value : old & ~value;
}

/* Of the register being read, which only shows what it holds: that stays so until a callback, or
 * until the cycle `change`. The core may be the first to see that begin, a cycle early by its own
 * count, see begin(). A read that does more says nothing. */
static void stays(nh_part *p, const chip *c, uint64_t change) {
    if (change == NEVER)
        nh_core_steady(p, NH_NEVER);
    else if (change > c->cycle + 1)
        nh_core_steady(p, change - c->cycle - 1);
}

static void stays_until(nh_part *p, const chip *c, nh_time change) {
    if (change == NH_NEVER)
        stays(p, c, NEVER);
    else if (c->clk.period[CLK_SYS] && change - c->now < NH_S)
        stays(p, c, c->cycle + (change - c->now) * 1000 / c->clk.period[CLK_SYS]);
}

/* ------------------------------------------------------------------- time */

static void begin(nh_part *p, chip *c) {
    c->now = nh_now(p);
    c->cycle = nh_cortex_cycle(p, c);
}

static void wait_for(chip *c, int what, uint64_t when) {
    if (c->due[what] == when)
        return;
    c->due[what] = when;
    c->replan = true;
}

static void wait_cycle(chip *c, int what, uint64_t cycle) {
    wait_for(c, what, cycle);
}

static void wait_time(chip *c, int what, nh_time when) {
    wait_for(c, what, when);
}

/* A part has a single wake-up, so the earliest of all is asked for. */
static __attribute__((noinline)) void plan(nh_part *p, chip *c) {
    if (c->dma.busy)
        dma_look(c);
    c->replan = false;
    uint64_t cycle = NEVER;
    for (int i = 0; i < CLOCKED; i++)
        cycle = c->due[i] < cycle ? c->due[i] : cycle;
    nh_time when = cycle == NEVER || !c->clk.period[CLK_SYS] ? NH_NEVER : nh_cortex_time(c, cycle);
    for (int i = CLOCKED; i < WAITS; i++)
        when = c->due[i] < when ? c->due[i] : when;
    nh_time core = c->held ? NH_NEVER : nh_cortex_due(c);
    when = core < when ? core : when;
    if (when == c->asked)
        return;
    c->asked = when;
    nh_wake_at(p, when);
}

typedef struct alarm {
    void (*ring)(nh_part *p, chip *c, int n);
    int n;
} alarm;
#define ALARM(name, function, n) [WAIT_##name] = {function, n},
static const alarm alarms[WAITS] = {CLOCKED_LIST(ALARM) TIMED_LIST(ALARM)};

/* ------------------------------------------------------------- the blocks */

/* A block of which only the name is known */
static const block_kind absent;

#define ROW(name, base, reset, kind, n) [B_##name] = {base, reset, n, &kind, #name},
static const block blocks[BLOCKS] = {BLOCK_LIST(ROW)};

static bool block_on(const chip *c, int n) {
    return blocks[n].reset == FREE || !(c->held_blocks >> blocks[n].reset & 1);
}

/* The bits of a word that its first `bytes` bytes have */
static uint32_t lanes(int bytes) {
    return ~0u >> (32 - 8 * bytes);
}

static void nowhere(nh_part *p, chip *c, uint32_t addr, bool write) {
    nh_fault(p, addr < ROM_BYTES ? "0x%08x is written, which is in the ROM" : "there is nothing at the address 0x%08x",
             (unsigned)addr);
    nh_cortex_refuses(p, c, addr, write);
    c->replan = true;
}

/* The block that takes an access, or -1 after a complaint */
static int block_of(nh_part *p, chip *c, uint32_t addr, bool write) {
    int n = block_at(addr);
    if (n < 0) {
        nowhere(p, c, addr, write);
        return -1;
    }
    const block *b = &blocks[n];
    if (!b->kind->read)
        refuse(p, b->name);
    else if (!block_on(c, n))
        nh_fault(p, "%s is used while it is held in reset (RESETS_RESET)", b->name);
    else
        return n;
    return -1;
}

static void irq_line(nh_part *p, chip *c, int irq, bool on) {
    nh_cortex_line(p, &SOC_ARM, c, irq, on);
    c->replan = true;
}

/* ---------------------------------------------- what the runtime calls */

uint32_t SOC_NAME(read)(nh_part *p, void *state, uint32_t addr, int bytes) {
    chip *c = state;
    begin(p, c);
    if (nh_cortex_owns(addr)) {
        uint32_t value = nh_cortex_read(p, &SOC_ARM, state, addr, bytes);
        plan(p, c);
        return value;
    }
    uint32_t value = bus_read(p, c, addr, bytes);
    if (c->replan || c->dma.busy)
        plan(p, c);
    return value;
}

void SOC_NAME(write)(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    chip *c = state;
    begin(p, c);
    if (nh_cortex_owns(addr)) {
        nh_cortex_write(p, &SOC_ARM, state, addr, value, bytes);
        plan(p, c);
        return;
    }
    bus_write(p, c, addr, value, bytes);
    if (c->replan || c->dma.busy)
        plan(p, c);
}

uint32_t SOC_NAME(csr)(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    begin(p, state);
    uint32_t old = nh_cortex_csr(p, &SOC_ARM, state, csr, op, value, write);
    plan(p, state);
    return old;
}

void SOC_NAME(event)(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    begin(p, state);
    if (!core_calls(p, state, event, arg))
        nh_cortex_event(p, &SOC_ARM, state, event, arg);
    plan(p, state);
}

uint8_t *SOC_NAME(ram)(void *state) {
    return ((chip *)state)->ram;
}

/* For the callbacks in which the registers of the core may be changed */
static void settle(nh_part *p, chip *c) {
    if (c->cause)
        chip_reset(p, c);
    if (!c->held)
        nh_cortex_look(p, &SOC_ARM, c);
    rom_left(p, c);
    plan(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    begin(p, c);
    c->asked = NEVER;
    for (int i = 0; i < WAITS;) {
        if (c->due[i] > (i < CLOCKED ? c->cycle : c->now)) {
            i++;
            continue;
        }
        c->due[i] = NEVER;
        alarms[i].ring(p, c, alarms[i].n);
        i = 0; /* it may have made something else due */
    }
    settle(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    int pad = c->pad_of[pin];
    if (pin == PIN_RUN && high != c->run) {
        if (!nh_core_ready(p))
            return;
        begin(p, c);
        run_edge(p, c, high);
        settle(p, c);
    }
    if (pin == PIN_USB_DP || pin == PIN_USB_DM) {
        if (!nh_core_ready(p))
            return;
        begin(p, c);
        usb_line(p, c);
        settle(p, c);
    }
    if (pad == NO_PAD)
        return;
    if ((c->io.heard >> pad & 1) && !nh_core_ready(p))
        return;
    begin(p, c);
    pad_level(p, c, pad, high);
    if (c->io.heard >> pad & 1)
        settle(p, c);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    chip *c = state;
    begin(p, c);
    clocks_update(p, c);
    settle(p, c);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    begin(p, state);
    int talk = port - NH_CHIP_PORT;
    if (talk < TALK_SPI0)
        uart_heard(p, state, talk, m);
    else if (talk < TALK_USB)
        spi_heard(p, state, talk - TALK_SPI0, m);
    else
        usb_heard(p, state, m);
    settle(p, state);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)m, (void)good;
    begin(p, state);
    if (port - NH_CHIP_PORT < TALK_SPI0)
        uart_sent(p, state, port - NH_CHIP_PORT);
    else if (port == USB_PORT)
        usb_sent(state);
    settle(p, state);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    nh_core_lags(p);
    c->now = nh_now(p);
    c->asked = NEVER;
    power_up(p, c);
    plan(p, c);
}
