/* soc.c - an STM32: everything around its core. soc/chip.h says what the model is written after; the
 * other files of soc/ hold the blocks. This one has the time, the buses and the functions the runtime
 * calls. The file of a chip defines what it has and includes this one. */
#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "soc/chip.h"

/* Later parts use the names of register bits that earlier ones define. */
/* clang-format off */
#include "soc/clock.c"
#include "soc/pins.c"
#ifdef CHIP_IS_G0
#include "soc/exti_g0.c"
#else
#include "soc/exti_g4.c"
#endif
#include "soc/rtc.c"
#include "soc/tamp.c"
#include "soc/power.c"
#include "soc/flash.c"
#include "soc/dma.c"
#include "soc/dmamux.c"
#include "soc/timer.c"
#ifdef CHIP_IS_G0
#include "soc/timer_g0.c"
#include "soc/adc_g0.c"
#include "soc/debug_g0.c"
#else
#include "soc/timer_g4.c"
#include "soc/adc.c"
#include "soc/dac.c"
#include "soc/opamp.c"
#include "soc/comp.c"
#include "soc/cordic.c"
#include "soc/lptim.c"
#include "soc/fmac.c"
#endif
#include "soc/crc.c"
#include "soc/talk.c"
#include "soc/usart.c"
#include "soc/spi.c"
#include "soc/i2c_lines.c"
#include "soc/i2c.c"
#include "soc/watchdog.c"
#ifndef CHIP_IS_G0
#include "soc/can.c"
#include "soc/crs.c"
#include "soc/usb.c"
#include "soc/rng.c"
#endif
#include "soc/comms.c"
/* clang-format on */

static void no_register(nh_part *p, const char *unit, uint32_t reg) {
    nh_core_steady(p, 0);
    nh_fault(p, "%s has no such register at offset 0x%02x", unit, (unsigned)reg);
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
    c->replan = false;
    uint64_t cycle = NEVER;
    for (int i = 0; i < CLOCKED; i++)
        cycle = c->due[i] < cycle ? c->due[i] : cycle;
    nh_time when = cycle == NEVER || !c->rcc.hclk ? NH_NEVER : nh_cortex_time(c, cycle);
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
static const alarm alarms[WAITS] = {MOTOR_CLOCKED(ALARM) COMMS_CLOCKED(ALARM) MOTOR_TIMED(ALARM) COMMS_TIMED(ALARM)};

/* ------------------------------------------------------------------ buses */

/* A block of which only the name is known */
static const block_kind absent;

#define ROW(name, base, size, bus, bit, kind, n) [B_##name] = {base, size, bus, bit, n, &kind, #name},
#define SIGNAL_ROW(name, kind, n) [B_##name] = {0, 0, FREE, 0, n, &kind, #name},
#ifdef CHIP_IS_G0
#define SIGNAL_ROWS SIGNAL_ROW(I2S1, absent, 0) SIGNAL_ROW(I2S, absent, 0) SIGNAL_ROW(TIM15, absent, 0)
#else
#define SIGNAL_ROWS                                                                                                    \
    SIGNAL_ROW(COMP1, comp_pin_kind, 0)                                                                                \
    SIGNAL_ROW(COMP2, comp_pin_kind, 1)                                                                                \
    SIGNAL_ROW(COMP3, comp_pin_kind, 2)                                                                                \
    SIGNAL_ROW(COMP4, comp_pin_kind, 3)                                                                                \
    SIGNAL_ROW(I2S, absent, 0) SIGNAL_ROW(I2S2, absent, 0) SIGNAL_ROW(I2S3, absent, 0)
#endif
static const block blocks[BLOCKS] = {MOTOR_BLOCKS(ROW) COMMS_BLOCKS(ROW) SIGNAL_ROW(SYS, absent, 0) SIGNAL_ROWS
#ifdef CHIP_IS_BIG
                                         SIGNAL_ROW(COMP5, comp_pin_kind, 4) SIGNAL_ROW(COMP6, comp_pin_kind, 5)
                                             SIGNAL_ROW(COMP7, comp_pin_kind, 6) SIGNAL_ROW(FMC, absent, 0)
                                                 SIGNAL_ROW(QUADSPI1, absent, 0)
#endif
};

/* Blocks begin at multiples of 256 bytes: at 0x40000000 up to 192 KiB, at 0x48000000, at 0x50000000
 * and, for the generator of random numbers, at 0x50060000 up to 8 KiB each. */
#define PLACE(a)                                                                                                       \
    ((a) < 0x48000000u ? ((a) >> 8 & 0x3ff)                                                                            \
                       : 0x400 | ((a) >> 24 & 0x10) << 2 | ((a) >> 18 & 1) << 7 | ((a) >> 8 & 0x3f))
#define UNITS_BASE 0x40000000u
#define AT(name, base, size, ...) [PLACE(base)... PLACE(base + size - 1)] = B_##name + 1,
static const uint8_t block_at[0x500] = {MOTOR_BLOCKS(AT) COMMS_BLOCKS(AT)};

/* The bits of a word that its first `bytes` bytes have */
static uint32_t lanes(int bytes) {
    return ~0u >> (32 - 8 * bytes);
}

/* A word after some of its bytes, from number `at` on, were written */
static uint32_t merged(uint32_t word, uint32_t value, uint32_t at, int bytes) {
    uint32_t mask = lanes(bytes) << 8 * at;
    return (word & ~mask) | (value << 8 * at & mask);
}

static uint32_t assemble(const uint8_t *from, int bytes) {
    uint32_t v = 0;
    memcpy(&v, from, (size_t)bytes);
    return v;
}

static void nowhere(nh_part *p, chip *c, uint32_t addr, bool write) {
    if (c->dma.moves) { /* 12.4.7: the controller has a flag for that, the core learns nothing. */
        c->dma.bad = true;
        return;
    }
    nh_fault(p, "there is nothing at the address 0x%08x", (unsigned)addr);
    nh_cortex_refuses(p, c, addr, write);
    c->replan = true;
}

static bool block_on(const chip *c, int n) {
    return c->open[n / 32] >> n % 32 & 1;
}

/* The block that takes an access, or -1 after a complaint. Without a clock a block answers with
 * zeros and takes nothing: RM 7.2.17 only says that its registers cannot be read or written then. */
static int block_of(nh_part *p, chip *c, uint32_t addr, bool write) {
    uint32_t place = PLACE(addr);
    int n = (addr >> 29 == 2 && place < sizeof block_at ? block_at[place] : 0) - 1;
    if (n < 0 || addr - blocks[n].base >= blocks[n].size) {
        nowhere(p, c, addr, write);
        return -1;
    }
    const block *b = &blocks[n];
    if (block_on(c, n) && b->kind->read)
        return n;
    if (!b->kind->read)
        nh_fault(p, "%s is not modelled", b->name);
    else if (!(c->rcc.on[b->bus] & BIT(b->bit)))
        nh_fault(p, "%s is used while its clock is off (" CITE("7.2.17", "5.2.17") ")", b->name);
    else
        nh_fault(p, "%s is used while it is held in reset", b->name);
    return -1;
}

/* Where memory lies in the state, or NULL */
static uint8_t *memory(chip *c, uint32_t addr, int bytes) {
    if (addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes))
        return c->ram + (addr - RAM_BASE);
    if (CCM_BYTES > 0 && addr - CCM_BASE <= (uint32_t)(CCM_BYTES - bytes))
        return c->ram + CCM_AT + (addr - CCM_BASE);
    return NULL;
}

/* RM 2.3: each word from 0x42000000 on is a bit of the first MiB of peripherals, and from 0x22000000 on
 * one of the RAM. A Cortex-M0+ has nothing like it. */
static bool is_bit(uint32_t addr) {
    if (CORE != NH_CORTEX_M4F)
        return false;
    return addr >> 25 == 0x21 || addr >> 25 == 0x11;
}
static uint32_t bit_word(uint32_t addr) {
    return (addr & 0xf0000000u) | ((addr & 0x01ffffff) >> 5 & ~3u);
}

static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    chip *c = state;
    const uint8_t *m = memory(c, addr, bytes);
    if (m)
        return assemble(m, bytes);
    if (is_bit(addr))
        return bus_read(p, c, bit_word(addr), 4) >> (addr >> 2 & 31) & 1;
    if (addr >= UNITS_BASE) {
        int n = block_of(p, c, addr, false);
        return n < 0 ? 0 : blocks[n].kind->read(p, c, blocks[n].n, addr - blocks[n].base, bytes);
    }
    uint32_t at = addr < FLASH_BASE ? addr : addr - FLASH_BASE;
    if (at <= (uint32_t)(FLASH_BYTES - bytes)) {
        if (c->flash.busy > c->now && c->dma.moves) /* the core has waited, see nh_flash_waits() */
            refuse(p, "reading the flash by DMA while it is written");
        if (!nh_firmware_of(p))
            return lanes(bytes);
        uint8_t there[4];
        nh_flash_load(p, FLASH_BASE + at, there, (uint32_t)bytes);
        return assemble(there, bytes);
    }
    if (addr >> 16 == 0x1fff)
        return factory_read(p, c, addr, bytes);
    nowhere(p, c, addr, false);
    return 0;
}

static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    chip *c = state;
    uint8_t *m = memory(c, addr, bytes);
    if (m) {
        memcpy(m, &value, (size_t)bytes);
    } else if (is_bit(addr)) {
        uint32_t word = bit_word(addr), bit = BIT(addr >> 2 & 31), old = bus_read(p, c, word, 4);
        bus_write(p, c, word, value & 1 ? old | bit : old & ~bit, 4);
    } else if (addr >= UNITS_BASE) {
        int n = block_of(p, c, addr, true);
        if (n >= 0)
            blocks[n].kind->write(p, c, blocks[n].n, addr - blocks[n].base, value & lanes(bytes), bytes);
    } else if (addr - FLASH_BASE < FLASH_BYTES) {
        flash_store(p, c, addr - FLASH_BASE, value, bytes);
    } else if (addr < FLASH_BYTES || addr >> 16 == 0x1fff) {
        refuse(p, "writing the flash at its second address, its option bytes or its OTP area");
    } else {
        nowhere(p, c, addr, true);
    }
}

/* ---------------------------------------------- the core, see nh_cortex.h */

#define IRQ_NAME(name, n) [n] = #name,
static const char *const irq_names[IRQS] = {IRQ_LIST(IRQ_NAME)};

static void core_resets(nh_part *p, void *state, nh_cortex_reason why) {
    (void)why;
    chip_reset(p, state, RESET_SOFTWARE);
}

/* RM 7.4.23: a block whose bit in RCC_xSMENR is 0 has no clock while the core sleeps. That changes nothing for one
 * that only works when the core asks it to. In a Stop mode none has a clock anyway. */
static void clocks_in_sleep(nh_part *p, const chip *c) {
    uint32_t stopped = 0;
    for (int bus = 0; bus < BUSES; bus++)
        stopped |= c->rcc.on[bus] & ~c->rcc.in_sleep[bus];
    for (int n = 0; stopped && n < REGISTER_BLOCKS; n++)
        if (n != B_PWR && n != B_SYSCFG && n != B_CRC && n != B_FLASH && block_on(c, n) &&
            !(c->rcc.in_sleep[blocks[n].bus] >> blocks[n].bit & 1))
            refuse(p, "a block whose clock is on and stops while the core sleeps (RCC_xSMENR)");
}

static nh_time core_sleeps(nh_part *p, void *state, bool on, bool deep) {
    chip *c = state;
    nh_time late = 0;
    if (on && !deep)
        clocks_in_sleep(p, c);
    if (on && deep)
        stop(p, c);
    else if (!on && c->stopped)
        late = go_on(p, c);
    supply_current(p, c);
    return late;
}

const nh_cortex_chip SOC_(_arm) = {
    .kind = CORE,
    .irqs = IRQS,
    .priority_bits = PRIORITY_BITS,
    .systick_divider = 8, /* RM 7.2, figure 17; RM0444 figure 10 */
    .irq_names = irq_names,
    .read = bus_read,
    .write = bus_write,
    .reset = core_resets,
    .sleep = core_sleeps,
};

static void irq_line(nh_part *p, chip *c, int irq, bool on) {
    nh_cortex_line(p, &arm, c, irq, on);
    c->replan = true;
}

#ifndef CHIP_IS_G0
static void core_nmi(nh_part *p, chip *c) {
    nh_cortex_nmi(p, &arm, c);
    c->replan = true;
}
#endif

static void irq_share(nh_part *p, chip *c, int irq, int who, bool on) {
    uint32_t *asks = &c->shares[irq], old = *asks;
    *asks = on ? old | BIT(who) : old & ~BIT(who);
    if (!old != !*asks)
        irq_line(p, c, irq, *asks);
}

/* ---------------------------------------------- what the runtime calls */

uint32_t SOC_(_read)(nh_part *p, void *state, uint32_t addr, int bytes) {
    chip *c = state;
    begin(p, c);
#ifndef CHIP_IS_G0
    if (addr == 0xe0042000 && bytes == 4) /* DBGMCU_IDCODE, among the registers of the core */
        return DEVICE_ID;
    if (addr > 0xe0042000 && addr <= 0xe0042010 && bytes == 4 && !(addr & 3))
        return c->debug[(addr - 0xe0042004) / 4];
#endif
    if (nh_cortex_owns(addr)) {
        uint32_t value = nh_cortex_read(p, &arm, state, addr, bytes);
        plan(p, c);
        return value;
    }
    uint32_t value = bus_read(p, c, addr, bytes);
    if (c->replan)
        plan(p, c);
    return value;
}

void SOC_(_write)(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    chip *c = state;
    begin(p, c);
#ifndef CHIP_IS_G0
    /* RM 47.16.3 to 47.16.6: nothing halts the core here, so all of it can be read again and does nothing. That a mode
     * for saving takes more current with the lower bits of DBGMCU_CR is not computed. */
    if (addr > 0xe0042000 && addr <= 0xe0042010 && bytes == 4 && !(addr & 3)) {
        if (addr == 0xe0042004 && value & BIT(5))
            refuse(p, "TRACE at pins (DBGMCU_CR)");
        c->debug[(addr - 0xe0042004) / 4] = addr == 0xe0042004 ? value & 0xc7 : value;
        return;
    }
#endif
    if (nh_cortex_owns(addr)) {
        nh_cortex_write(p, &arm, state, addr, value, bytes);
        plan(p, c);
        return;
    }
    bus_write(p, c, addr, value, bytes);
    if (c->replan)
        plan(p, c);
}

uint32_t SOC_(_csr)(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    begin(p, state);
    uint32_t old = nh_cortex_csr(p, &arm, state, csr, op, value, write);
    plan(p, state);
    return old;
}

void SOC_(_event)(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    begin(p, state);
    nh_cortex_event(p, &arm, state, event, arg);
    plan(p, state);
}

uint8_t *SOC_(_ram)(void *state) {
    return ((chip *)state)->ram;
}

/* For the callbacks in which the registers of the core may be changed. */
static void settle(nh_part *p, chip *c) {
    if (c->reset_wanted)
        chip_reset(p, c, c->reset_wanted);
    if (!c->held)
        nh_cortex_look(p, &arm, c);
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
    if (pad == NO_PAD)
        return;
    port *port = &c->port[pad >> 4];
    uint32_t bit = BIT(pad & 15);
    if (port->heard & bit) {
        if (!nh_core_ready(p))
            return;
        begin(p, c);
        pad_level(p, c, pad, high);
        settle(p, c);
        return;
    }
    c->raw[pad >> 4] = (uint16_t)(high ? c->raw[pad >> 4] | bit : c->raw[pad >> 4] & ~bit);
    port->idr = c->raw[pad >> 4] & port->digital;
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    chip *c = state;
    begin(p, c);
    clocks_update(p, c);
    settle(p, c);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    chip *c = state;
    begin(p, c);
    comms_heard(p, c, port - NH_CHIP_PORT, m);
    settle(p, c);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    chip *c = state;
    begin(p, c);
    comms_sent(p, c, port - NH_CHIP_PORT, m, good);
    settle(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on) {
#ifndef CHIP_IS_G0
        dac_power_off(p, c);
        opamp_power_off(p, c);
#endif
        return;
    }
    nh_core_lags(p);
    c->now = nh_now(p);
    c->asked = NEVER;
    power_up(p, c);
    plan(p, c);
}

const nh_model SOC = {
    .name = TEXT(SOC),
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .heard = heard,
    .sent = sent,
};
