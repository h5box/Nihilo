/* soc.c - CH32V003: everything around its core. soc/chip.h says what the model
 * is written after; the other files of soc/ hold the peripherals. This one
 * has the time, the buses and the functions the runtime calls. */
#include <string.h>

#include "soc/chip.h"

/* Later parts use the names of register bits that earlier ones define. */
/* clang-format off */
#include "soc/core.c"
#include "soc/pins.c"
#include "soc/timer.c"
#include "soc/usart.c"
#include "soc/i2c.c"
#include "soc/adc.c"
#include "soc/dma.c"
#include "soc/watchdog.c"
#include "soc/clock.c"
#include "soc/power.c"
/* clang-format on */

static void refuse(nh_part *p, const char *what) {
    nh_fault(p, "%s is not modelled", what);
}

static void no_register(nh_part *p, const char *unit, uint32_t reg) {
    nh_fault(p, "%s has no such register at offset 0x%02x", unit, (unsigned)reg);
}

/* ------------------------------------------------------------------- time */

/* Finds out when and in which cycle of HCLK a callback takes place. 1000 cycles
 * take exactly period_fs picoseconds, so the base can move by whole
 * thousands. The runtime rounds the times of instructions down to
 * picoseconds, as time_of() does; the 2000 fs make up for both. */
static void begin(nh_part *p, chip *c) {
    c->now = nh_now(p);
    if (!c->period_fs)
        return;
    nh_time gone = c->now - c->clock_time;
    if (gone >= c->period_fs) {
        uint64_t thousands = gone / c->period_fs;
        c->clock_time += thousands * c->period_fs;
        c->clock_cycle += thousands * 1000;
        gone -= thousands * c->period_fs;
    }
    c->cycle = c->clock_cycle + (gone * 1000 + 2000) / c->period_fs;
}

static nh_time time_of(const chip *c, uint64_t cycle) {
    if (cycle <= c->clock_cycle)
        return c->clock_time;
    uint64_t n = cycle - c->clock_cycle;
    return c->clock_time + n / 1000 * c->period_fs + n % 1000 * c->period_fs / 1000;
}

/* The cycle under way keeps its start and takes the new length. */
static void set_clock(nh_part *p, chip *c, uint64_t period_fs, uint32_t wait) {
    if (period_fs == c->period_fs && wait == c->wait)
        return;
    c->clock_time = c->period_fs ? time_of(c, c->cycle) : c->now;
    c->clock_cycle = c->cycle;
    c->period_fs = period_fs;
    c->wait = wait;
    c->replan = true;
    if (period_fs)
        nh_core_clock(p, period_fs, wait);
}

static void wait_for(chip *c, int what, uint64_t when) {
    if (c->due[what] == when)
        return;
    c->due[what] = when;
    c->replan = true;
}

/* A part has a single wake-up, so the earliest of all is asked for. */
static void finish(nh_part *p, chip *c) {
    if (!c->replan)
        return;
    c->replan = false;
    uint64_t cycle = NEVER;
    for (int i = 0; i < CLOCKED; i++)
        if (c->due[i] < cycle)
            cycle = c->due[i];
    nh_time when = cycle == NEVER || !c->period_fs ? NH_NEVER : time_of(c, cycle);
    for (int i = CLOCKED; i < WAITS; i++)
        if (c->due[i] < when)
            when = c->due[i];
    if (when == c->asked)
        return;
    c->asked = when;
    nh_wake_at(p, when);
}

static void happens(nh_part *p, chip *c, int what) {
    switch (what) {
    case WAIT_SYSTICK:
        systick_due(p, c);
        break;
    case WAIT_TIM1:
    case WAIT_TIM2:
        timer_due(p, c, what - WAIT_TIM1);
        break;
    case WAIT_SEND:
        send_due(p, c);
        break;
    case WAIT_RECEIVE:
        receive_due(p, c);
        break;
    case WAIT_I2C:
        i2c_due(p, c);
        break;
    case WAIT_ADC:
        adc_due(p, c);
        break;
    case WAIT_ADC_DELAY:
        adc_delay_due(p, c);
        break;
    case WAIT_DMA:
        dma_due(p, c);
        break;
    case WAIT_WWDG:
        wwdg_due(p, c);
        break;
    case WAIT_SWITCH:
        switch_due(p, c);
        break;
    case WAIT_START:
        start_due(p, c);
        break;
    case WAIT_PLL:
        pll_due(p, c);
        break;
    case WAIT_LSI:
        lsi_due(p, c);
        break;
    case WAIT_IWDG:
        iwdg_due(p, c);
        break;
    case WAIT_AWU:
        awu_due(p, c);
        break;
    case WAIT_PVD:
        pvd_due(p, c);
        break;
    }
}

/* ------------------------------------------------------------------ buses */

typedef struct unit {
    uint32_t base, size;
    enum { ALWAYS, AHB, APB2, APB1 } bus;
    uint32_t enable; /* its bit in the clock enables of the bus */
    int width;       /* bytes of the narrowest access */
    const char *name;
} unit;

enum {
    U_GPIOA,
    U_GPIOC,
    U_GPIOD,
    U_SYSTICK,
    U_USART,
    U_I2C,
    U_TIM1,
    U_TIM2,
    U_ADC,
    U_DMA,
    U_EXTI,
    U_IWDG,
    U_WWDG,
    U_RCC,
    U_AFIO,
    U_PWR,
    U_FLASH,
    U_EXTEN,
    U_SPI,
    U_PFIC,
    UNITS,
};

static const unit units[UNITS] = {
    [U_GPIOA] = {0x40010800, 0x1c, APB2, APB2_GPIOA, 4, "GPIOA"},
    [U_GPIOC] = {0x40011000, 0x1c, APB2, APB2_GPIOC, 4, "GPIOC"},
    [U_GPIOD] = {0x40011400, 0x1c, APB2, APB2_GPIOD, 4, "GPIOD"},
    [U_SYSTICK] = {0xe000f000, 0x14, ALWAYS, 0, 4, "SysTick"},
    [U_USART] = {0x40013800, 0x1c, APB2, APB2_USART, 2, "USART1"},
    [U_I2C] = {0x40005400, 0x20, APB1, APB1_I2C, 2, "I2C1"},
    [U_TIM1] = {0x40012c00, 0x50, APB2, APB2_TIM1, 2, "TIM1"},
    [U_TIM2] = {0x40000000, 0x50, APB1, APB1_TIM2, 2, "TIM2"},
    [U_ADC] = {0x40012400, 0x54, APB2, APB2_ADC, 4, "the ADC"},
    [U_DMA] = {0x40020000, 0x94, AHB, AHB_DMA, 4, "the DMA controller"},
    [U_EXTI] = {0x40010400, 0x18, ALWAYS, 0, 4, "EXTI"},
    [U_IWDG] = {0x40003000, 0x10, ALWAYS, 0, 2, "IWDG"},
    [U_WWDG] = {0x40002c00, 0x0c, APB1, APB1_WWDG, 2, "WWDG"},
    [U_RCC] = {0x40021000, 0x28, ALWAYS, 0, 1, "RCC"},
    [U_AFIO] = {0x40010000, 0x0c, APB2, APB2_AFIO, 4, "AFIO"},
    [U_PWR] = {0x40007000, 0x14, APB1, APB1_PWR, 4, "PWR"},
    [U_FLASH] = {0x40022000, 0x2c, ALWAYS, 0, 4, "the flash interface"},
    [U_EXTEN] = {0x40023800, 0x04, ALWAYS, 0, 4, "EXTEN"},
    [U_SPI] = {0x40013000, 0x28, APB2, APB2_SPI, 2, "SPI1"},
    [U_PFIC] = {0xe000e000, 0xd14, ALWAYS, 0, 1, "the interrupt controller"},
};

/* The unit that takes this access, or -1 after a complaint. RM 3.3.5.2: "When
 * using a peripheral, you first need to turn on its clock enable bit in order
 * to access its registers." What the chip does otherwise is not published;
 * here the access has no effect. */
static int unit_of(nh_part *p, chip *c, uint32_t addr, int bytes) {
    int n = 0;
    while (n < UNITS && addr - units[n].base >= units[n].size)
        n++;
    if (n == UNITS) {
        nh_fault(p, "there is nothing at the address 0x%08x", (unsigned)addr);
        c->bad_access = true;
        return -1;
    }
    const unit *u = &units[n];
    uint32_t on[] = {0, c->ahb_on, c->apb2_on, c->apb1_on}, reset[] = {0, 0, c->apb2_reset, c->apb1_reset};
    if (u->enable & ~on[u->bus])
        nh_fault(p, "%s is used while its clock is off (RM 3.3.5.2)", u->name);
    else if (u->enable & reset[u->bus])
        nh_fault(p, "%s is used while it is held in reset", u->name);
    else if (bytes < u->width)
        nh_fault(p, "%s does not take accesses of %d byte%s", u->name, bytes, bytes > 1 ? "s" : "");
    else
        return n;
    return -1;
}

static uint32_t unit_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    switch (n) {
    case U_GPIOA:
    case U_GPIOC:
    case U_GPIOD:
        return gpio_read(p, c, n - U_GPIOA, reg);
    case U_SYSTICK:
        return systick_read(p, c, reg);
    case U_USART:
        return usart_read(p, c, reg);
    case U_I2C:
        return i2c_read(p, c, reg);
    case U_TIM1:
    case U_TIM2:
        return timer_read(p, c, n - U_TIM1, reg);
    case U_ADC:
        return adc_read(p, c, reg);
    case U_DMA:
        return dma_read(p, c, reg);
    case U_EXTI:
        return exti_read(p, c, reg);
    case U_IWDG:
        return iwdg_read(p, c, reg);
    case U_WWDG:
        return wwdg_read(p, c, reg);
    case U_RCC:
        return rcc_read(p, c, reg & ~3u) >> 8 * (reg & 3) & lanes(bytes);
    case U_AFIO:
        return afio_read(p, c, reg);
    case U_PWR:
        return pwr_read(p, c, reg);
    case U_FLASH:
        return flash_read(p, c, reg);
    case U_EXTEN:
        return 0x400; /* RM 17.2.1 */
    case U_SPI:
        refuse(p, "SPI1");
        return 0;
    default:
        return pfic_read(p, c, reg, bytes);
    }
}

static void unit_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    switch (n) {
    case U_GPIOA:
    case U_GPIOC:
    case U_GPIOD:
        gpio_write(p, c, n - U_GPIOA, reg, value);
        break;
    case U_SYSTICK:
        systick_write(p, c, reg, value);
        break;
    case U_USART:
        usart_write(p, c, reg, value);
        break;
    case U_I2C:
        i2c_write(p, c, reg, value & 0xffff);
        break;
    case U_TIM1:
    case U_TIM2:
        timer_write(p, c, n - U_TIM1, reg, value & 0xffff);
        break;
    case U_ADC:
        adc_write(p, c, reg, value);
        break;
    case U_DMA:
        dma_write(p, c, reg, value);
        break;
    case U_EXTI:
        exti_write(p, c, reg, value);
        break;
    case U_IWDG:
        iwdg_write(p, c, reg, value);
        break;
    case U_WWDG:
        wwdg_write(p, c, reg, value);
        break;
    case U_RCC: /* WCH's library writes single bytes of it. */
        rcc_write(p, c, word, merged(rcc_read(p, c, word), value, reg & 3, bytes));
        break;
    case U_AFIO:
        afio_write(p, c, reg, value);
        break;
    case U_PWR:
        pwr_write(p, c, reg, value);
        break;
    case U_FLASH:
        flash_write(p, c, reg, value);
        break;
    case U_EXTEN:
        refuse(p, "EXTEN_CTR with the operational amplifier and the core voltage");
        break;
    case U_SPI:
        refuse(p, "SPI1");
        break;
    default:
        pfic_write(p, c, reg, value, bytes);
    }
}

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
    for (int i = 0; i < bytes; i++)
        v |= (uint32_t)from[i] << (8 * i);
    return v;
}

static uint32_t bus_read(nh_part *p, chip *c, uint32_t addr, int bytes) {
    c->bad_access = false;
    if (addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes))
        return assemble(c->ram + (addr - RAM_BASE), bytes);
    uint32_t at = addr < FLASH_BASE ? addr : addr - FLASH_BASE;
    if (at <= (uint32_t)(FLASH_BYTES - bytes)) {
        const nh_firmware *f = nh_firmware_of(p);
        return f ? assemble(f->flash + at, bytes) : lanes(bytes);
    }
    if (addr >> 12 == 0x1ffff)
        return factory_read(p, c, addr, bytes);
    int n = unit_of(p, c, addr, bytes);
    return n < 0 ? 0 : unit_read(p, c, n, addr - units[n].base, bytes);
}

static void bus_write(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes) {
    c->bad_access = false;
    if (addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes)) {
        for (int i = 0; i < bytes; i++)
            c->ram[addr - RAM_BASE + (uint32_t)i] = value >> (8 * i) & 0xff;
        return;
    }
    if (addr < FLASH_BYTES || addr - FLASH_BASE < FLASH_BYTES || addr >> 12 == 0x1ffff) {
        refuse(p, "writing flash");
        return;
    }
    int n = unit_of(p, c, addr, bytes);
    if (n >= 0)
        unit_write(p, c, n, addr - units[n].base, value, bytes);
}

/* ---------------------------------------------- what the runtime calls */

uint32_t ch32v003_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    chip *c = state;
    begin(p, c);
    uint32_t value = bus_read(p, c, addr, bytes);
    core_access(c, 5);
    finish(p, c);
    return value;
}

void ch32v003_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    chip *c = state;
    begin(p, c);
    bus_write(p, c, addr, value, bytes);
    core_access(c, 7);
    finish(p, c);
}

uint8_t *ch32v003_ram(void *state) {
    return ((chip *)state)->ram;
}

/* For the callbacks in which the registers of the core may be changed. */
static void settle(nh_part *p, chip *c) {
    if (c->due[WAIT_CORE] <= c->now) {
        wait_for(c, WAIT_CORE, NEVER);
        core_look(p, c);
    }
    finish(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    begin(p, c);
    c->asked = NEVER;
    c->replan = true;
    for (int i = 0; i < WAIT_CORE;) {
        if (c->due[i] > (i < CLOCKED ? c->cycle : c->now)) {
            i++;
            continue;
        }
        c->due[i] = NEVER;
        happens(p, c, i);
        i = 0; /* it may have made something else due */
    }
    settle(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    begin(p, c);
    for (int pad = 0; pad < PADS; pad++)
        if ((BONDED & BIT(pad)) && pin_of_pad[pad] == pin)
            pad_level(p, c, pad, high);
    settle(p, c);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    chip *c = state;
    begin(p, c);
    clock_update(p, c);
    lsi_tune(p, c);
    settle(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    begin(p, c);
    c->asked = NEVER;
    power_up(p, c);
    settle(p, c);
}

const nh_model ch32v003 = {
    .name = "ch32v003",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
