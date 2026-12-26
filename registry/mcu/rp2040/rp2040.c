/* rp2040.c - an RP2040 with a flash of 2 MB: everything around one of its two Cortex-M0+. soc/chip.h says what the
 * model is written after; the files of soc/ and those of the RP2350 hold the blocks. This one has the lists of what
 * there is, the buses and what the core has to know. */
#include <math.h>
#include <stdlib.h>
#include <string.h>

/* clang-format would find another layout for such a list each time. */
/* clang-format off */
/* DS table 80 */
#define IRQ_LIST(I)                                                                                                    \
    I(TIMER_0, 0)                                                                                                      \
    I(TIMER_1, 1)                                                                                                      \
    I(TIMER_2, 2)                                                                                                      \
    I(TIMER_3, 3)                                                                                                      \
    I(PWM_WRAP, 4)                                                                                                     \
    I(USBCTRL, 5)                                                                                                      \
    I(XIP, 6)                                                                                                          \
    I(PIO0_0, 7)                                                                                                       \
    I(PIO0_1, 8)                                                                                                       \
    I(PIO1_0, 9)                                                                                                       \
    I(PIO1_1, 10)                                                                                                      \
    I(DMA_0, 11)                                                                                                       \
    I(DMA_1, 12)                                                                                                       \
    I(IO_BANK0, 13)                                                                                                    \
    I(IO_QSPI, 14)                                                                                                     \
    I(SIO_PROC0, 15)                                                                                                   \
    I(SIO_PROC1, 16)                                                                                                   \
    I(CLOCKS, 17)                                                                                                      \
    I(SPI0, 18)                                                                                                        \
    I(SPI1, 19)                                                                                                        \
    I(UART0, 20)                                                                                                       \
    I(UART1, 21)                                                                                                       \
    I(ADC_FIFO, 22)                                                                                                    \
    I(I2C0, 23)                                                                                                        \
    I(I2C1, 24)                                                                                                        \
    I(RTC, 25)
/* The six behind the last one are tied to zero, but a program can raise them itself (DS 2.3.2). */
enum { IRQS = 32 };

/* name, address (DS 2.2.4 and 2.2.5), bit in RESETS_RESET, kind, number among its kind. In this order they
 * are reset. */
#define BLOCK_LIST(B)                                                                                                  \
    B(SYSINFO, 0x40000000, R_SYSINFO, sysinfo_kind, 0)                                                                 \
    B(SYSCFG, 0x40004000, R_SYSCFG, syscfg_kind, 0)                                                                    \
    B(CLOCKS, 0x40008000, FREE, clocks_kind, 0)                                                                        \
    B(RESETS, 0x4000c000, FREE, resets_kind, 0)                                                                        \
    B(PSM, 0x40010000, FREE, psm_kind, 0)                                                                              \
    B(IO_BANK0, 0x40014000, R_IO_BANK0, io_kind, 0)                                                                    \
    B(XIP_SSI, 0x18000000, FREE, ssi_kind, 0)                                                                          \
    B(XIP_CTRL, 0x14000000, FREE, xip_kind, 0)                                                                         \
    B(IO_QSPI, 0x40018000, R_IO_QSPI, io_qspi_kind, 0)                                                                 \
    B(PADS_BANK0, 0x4001c000, R_PADS_BANK0, pads_kind, 0)                                                              \
    B(PADS_QSPI, 0x40020000, R_PADS_QSPI, pads_qspi_kind, 0)                                                           \
    B(XOSC, 0x40024000, FREE, xosc_kind, 0)                                                                            \
    B(PLL_SYS, 0x40028000, R_PLL_SYS, pll_kind, 0)                                                                     \
    B(PLL_USB, 0x4002c000, R_PLL_USB, pll_kind, 1)                                                                     \
    B(BUSCTRL, 0x40030000, R_BUSCTRL, absent, 0)                                                                       \
    B(UART0, 0x40034000, R_UART0, uart_kind, 0)                                                                        \
    B(UART1, 0x40038000, R_UART1, uart_kind, 1)                                                                        \
    B(SPI0, 0x4003c000, R_SPI0, spi_kind, 0)                                                                           \
    B(SPI1, 0x40040000, R_SPI1, spi_kind, 1)                                                                           \
    B(I2C0, 0x40044000, R_I2C0, i2c_kind, 0)                                                                           \
    B(I2C1, 0x40048000, R_I2C1, i2c_kind, 1)                                                                           \
    B(ADC, 0x4004c000, R_ADC, adc_kind, 0)                                                                             \
    B(PWM, 0x40050000, R_PWM, pwm_kind, 0)                                                                             \
    B(TIMER, 0x40054000, R_TIMER, timer_kind, 0)                                                                       \
    B(WATCHDOG, 0x40058000, FREE, watch_kind, 0)                                                                       \
    B(RTC, 0x4005c000, R_RTC, absent, 0)                                                                               \
    B(ROSC, 0x40060000, FREE, rosc_kind, 0)                                                                            \
    B(VREG_AND_CHIP_RESET, 0x40064000, FREE, vreg_kind, 0)                                                             \
    B(TBMAN, 0x4006c000, R_TBMAN, absent, 0)                                                                           \
    B(DMA, 0x50000000, R_DMA, dma_kind, 0)                                                                             \
    B(USBCTRL_DPRAM, 0x50100000, R_USBCTRL, usb_memory_kind, 0)                                                        \
    B(USBCTRL, 0x50110000, R_USBCTRL, usb_kind, 0)                                                                     \
    B(PIO0, 0x50200000, R_PIO0, pio_kind, 0)                                                                           \
    B(PIO1, 0x50300000, R_PIO1, pio_kind, 1)                                                                           \
    B(XIP_AUX, 0x50400000, FREE, absent, 0)                                                                            \
    B(SIO, SIO_BASE, FREE, sio_kind, 0)

#define TEXT_(x) #x
#define TEXT(x) TEXT_(x)

#define SOC_NAME(x) rp2040_##x
#define SOC_ARM rp2040_arm

#include "soc/chip.h"

/* Later parts use the names of register bits that earlier ones define. */
#include "mcu/rp2350/soc/oscillators.c"
#include "soc/clock.c"
#include "mcu/rp2350/soc/generators.c"
#include "mcu/rp2350/soc/time.c"
#include "soc/ticks.c"
#include "soc/functions.c"
#include "mcu/rp2350/soc/pins.c"
#include "soc/sio.c"
#include "mcu/rp2350/soc/talk.c"
#include "mcu/rp2350/soc/uart.c"
#include "mcu/rp2350/soc/spi.c"
#include "mcu/rp2350/soc/i2c.c"
#include "mcu/rp2350/soc/pwm.c"
#include "mcu/rp2350/soc/adc.c"
#include "mcu/rp2350/soc/dma.c"
#include "soc/dma_time.c"
#include "mcu/rp2350/soc/pio.c"
#include "mcu/rp2350/soc/resets.c"
#include "mcu/rp2350/soc/usb.c"
#include "soc/flash.c"
#include "mcu/rp2350/soc/nor.c"
#include "soc/rom.c"
#include "mcu/rp2350/soc/calls.c"
#include "soc/power.c"
#include "mcu/rp2350/soc/frame.c"
/* clang-format on */

/* ------------------------------------------------------------------ buses */

/* The block at an address, or -1. On APB they lie at multiples of 16 KiB (DS 2.2.4), a quarter for each of the ways to
 * write a register; on AHB at such of 1 MiB, and in the one of USB the registers behind its memory. */
static int block_at(uint32_t addr) {
    uint32_t base = addr >> 28 == 4 || addr >> 28 == 1 ? addr & ~0x3fffu
                    : addr >> 20 == 0x501              ? addr & ~0xffffu
                    : addr >> 28 == 5                  ? addr & ~0xfffffu
                                                       : addr & ~0xfffu;
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].base == base)
            return n;
    return -1;
}

/* DS 2.6.3: the flash is seen four times, with its cache and without */
static bool in_flash(uint32_t addr, int bytes) {
    return addr >> 26 == FLASH_BASE >> 26 && (addr & 0xffffff) <= (uint32_t)(FLASH_BYTES - bytes);
}

static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    chip *c = state;
    if (addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes))
        return assemble(c->ram + (addr - RAM_BASE), bytes);
    if (in_flash(addr, bytes)) {
        uint32_t word = ~0u;
        if (!c->ssi.reads)
            nh_fault(p,
                     "the flash is read at 0x%08x, not by an instruction, while SSI is not set to read it: a wrong "
                     "number on the chip",
                     (unsigned)addr);
        else if (nh_firmware_of(p))
            nh_flash_load(p, FLASH_BASE | (addr & 0xffffff), &word, (uint32_t)bytes);
        return word & lanes(bytes);
    }
    if (addr < ROM_BYTES)
        return rom_read(p, c, addr, bytes);
    int n = block_of(p, c, addr, false);
    if (n < 0)
        return 0;
    if (n == B_USBCTRL_DPRAM)
        return usb_load(p, c, addr, bytes);
    /* DS 2.1.4: a narrow read takes its part of the word. */
    return blocks[n].kind->read(p, c, blocks[n].n, addr & 0xffc) >> 8 * (addr & 3) & lanes(bytes);
}

static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    chip *c = state;
    if (addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes)) {
        memcpy(c->ram + (addr - RAM_BASE), &value, (size_t)bytes);
        return;
    }
    if (addr >> 26 == FLASH_BASE >> 26) {
        nh_fault(p, "the flash is written like a memory, at 0x%08x: that works only through the functions of the ROM",
                 (unsigned)addr);
        nh_cortex_refuses(p, c, addr, true);
        c->replan = true;
        return;
    }
    int n = block_of(p, c, addr, true);
    if (n < 0)
        return;
    if (n == B_USBCTRL_DPRAM) {
        usb_store(p, c, addr, value, bytes);
        return;
    }
    /* DS 2.1.4: the bus repeats a narrow value over the word, and the register takes all of it. */
    value = bytes == 1 ? (value & 0xff) * 0x01010101u : bytes == 2 ? (value & 0xffff) * 0x00010001u : value;
    blocks[n].kind->write(p, c, blocks[n].n, addr & 0xffc, value,
                          n == B_SIO || n == B_XIP_CTRL ? PUT : (how)(addr >> 12 & 3));
}

/* ---------------------------------------------- the core, see nh_cortex.h */

#define IRQ_NAME(name, n) [n] = #name,
static const char *const irq_names[IRQS] = {IRQ_LIST(IRQ_NAME)};

/* DS 2.4.2.6: SYSRESETREQ only resets the core that asks for it; the ROM starts it again, and all the rest stays as
 * it is. */
static void core_resets(nh_part *p, void *state, nh_cortex_reason why) {
    (void)why;
    chip *c = state;
    nh_core_reset(p);
    flash_breaks(p, c, false);
    memset(&c->rom, 0, sizeof c->rom);
    core_waits(p, c);
}

/* Measured on a real one (wakes_after and the first pio_ in examples/truth/records/rp2040-exact-silicon-b2.txt): cycles
 * until the core goes on after WFI, woken by its own SysTick and by a unit of the chip, which takes some to tell it.
 * That of the pads is in pads_ask(). */
enum { WOKEN_BY_TICK = 4, WOKEN_BY_UNIT = 9 };

static nh_time core_sleeps(nh_part *p, void *state, bool on, bool deep) {
    const chip *c = state;
    if (on && deep)
        refuse(p, "the state SLEEP of the chip (SLEEPDEEP)");
    supply_current(p, state);
    bool ticked = c->core.pending[0] & (BIT(NH_CORTEX_SYSTICK) | BIT(16 + IRQ_IO_BANK0));
    return on ? 0 : (nh_time)((ticked ? WOKEN_BY_TICK : WOKEN_BY_UNIT) * c->clk.period[CLK_SYS] / 1000);
}

const nh_cortex_chip rp2040_arm = {
    .kind = NH_CORTEX_M0PLUS,
    .irqs = IRQS,
    .priority_bits = 2, /* DS 2.4.5.4 */
    .systick_divider = 0,
    .vectors = 0,
    .irq_names = irq_names,
    .read = bus_read,
    .write = bus_write,
    .reset = core_resets,
    .sleep = core_sleeps,
};

static bool core_calls(nh_part *p, chip *c, nh_cpu_event event, uint32_t arg) {
    return event == NH_CPU_BAD_FETCH && arg < ROM_BYTES && rom_called(p, c, arg);
}

const nh_model rp2040 = {
    .name = "rp2040",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .heard = heard,
    .sent = sent,
};
