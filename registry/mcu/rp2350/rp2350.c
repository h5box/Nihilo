/* rp2350.c - an RP2354A or RP2350A: everything around one of its two Cortex-M33. soc/chip.h says what the model is
 * written after; the other files of soc/ hold the blocks. This one has the lists of what there is, the time,
 * the buses and the functions the runtime calls. */
#include <math.h>
#include <stdlib.h>
#include <string.h>

/* DS table 95 */
/* clang-format would find another layout for such a list each time. */
/* clang-format off */
#define IRQ_LIST(I)                                                                                                    \
    I(TIMER0_0, 0)                                                                                                     \
    I(TIMER0_1, 1)                                                                                                     \
    I(TIMER0_2, 2)                                                                                                     \
    I(TIMER0_3, 3)                                                                                                     \
    I(TIMER1_0, 4)                                                                                                     \
    I(TIMER1_1, 5) I(TIMER1_2, 6) I(TIMER1_3, 7) I(PWM_WRAP_0, 8) I(PWM_WRAP_1, 9) I(DMA_0, 10) I(DMA_1, 11)           \
        I(DMA_2, 12) I(DMA_3, 13) I(USBCTRL, 14) I(PIO0_0, 15) I(PIO0_1, 16) I(PIO1_0, 17) I(PIO1_1, 18) I(PIO2_0, 19) \
            I(PIO2_1, 20) I(IO_BANK0, 21) I(IO_BANK0_NS, 22) I(IO_QSPI, 23) I(IO_QSPI_NS, 24) I(SIO_FIFO, 25)          \
                I(SIO_BELL, 26) I(SIO_FIFO_NS, 27) I(SIO_BELL_NS, 28) I(MTIMECMP, 29) I(CLOCKS, 30) I(SPI0, 31)        \
                    I(SPI1, 32) I(UART0, 33) I(UART1, 34) I(ADC_FIFO, 35) I(I2C0, 36) I(I2C1, 37) I(OTP, 38)           \
                        I(TRNG, 39) I(PROC0_CTI, 40) I(PROC1_CTI, 41) I(PLL_SYS, 42) I(PLL_USB, 43) I(POWMAN_POW, 44)  \
                            I(POWMAN_TIMER, 45) I(SPARE_0, 46) I(SPARE_1, 47) I(SPARE_2, 48) I(SPARE_3, 49)            \
                                I(SPARE_4, 50) I(SPARE_5, 51)
enum { IRQS = 52 };

/* name, address (DS 2.2.4 and 2.2.5), bit in RESETS_RESET, kind, number among its kind. In this order they
 * are reset. */
#define BLOCK_LIST(B)                                                                                                  \
    B(SYSINFO, 0x40000000, R_SYSINFO, sysinfo_kind, 0)                                                                 \
    B(SYSCFG, 0x40008000, R_SYSCFG, syscfg_kind, 0)                                                                    \
    B(CLOCKS, 0x40010000, FREE, clocks_kind, 0)                                                                        \
    B(PSM, 0x40018000, FREE, psm_kind, 0)                                                                              \
    B(RESETS, 0x40020000, FREE, resets_kind, 0)                                                                        \
    B(IO_BANK0, 0x40028000, R_IO_BANK0, io_kind, 0)                                                                    \
    B(IO_QSPI, 0x40030000, R_IO_QSPI, absent, 0)                                                                       \
    B(PADS_BANK0, 0x40038000, R_PADS_BANK0, pads_kind, 0)                                                              \
    B(PADS_QSPI, 0x40040000, R_PADS_QSPI, qspi_pads_kind, 0)                                                           \
    B(XOSC, 0x40048000, FREE, xosc_kind, 0)                                                                            \
    B(PLL_SYS, 0x40050000, R_PLL_SYS, pll_kind, 0)                                                                     \
    B(PLL_USB, 0x40058000, R_PLL_USB, pll_kind, 1)                                                                     \
    B(ACCESSCTRL, 0x40060000, FREE, absent, 0)                                                                         \
    B(BUSCTRL, 0x40068000, R_BUSCTRL, absent, 0)                                                                       \
    B(UART0, 0x40070000, R_UART0, uart_kind, 0)                                                                        \
    B(UART1, 0x40078000, R_UART1, uart_kind, 1)                                                                        \
    B(SPI0, 0x40080000, R_SPI0, spi_kind, 0)                                                                           \
    B(SPI1, 0x40088000, R_SPI1, spi_kind, 1)                                                                           \
    B(I2C0, 0x40090000, R_I2C0, i2c_kind, 0)                                                                           \
    B(I2C1, 0x40098000, R_I2C1, i2c_kind, 1)                                                                           \
    B(ADC, 0x400a0000, R_ADC, adc_kind, 0)                                                                             \
    B(PWM, 0x400a8000, R_PWM, pwm_kind, 0)                                                                             \
    B(TIMER0, 0x400b0000, R_TIMER0, timer_kind, 0)                                                                     \
    B(TIMER1, 0x400b8000, R_TIMER1, timer_kind, 1)                                                                     \
    B(HSTX_CTRL, 0x400c0000, R_HSTX, absent, 0)                                                                        \
    B(XIP_CTRL, 0x400c8000, FREE, absent, 0)                                                                           \
    B(XIP_QMI, 0x400d0000, FREE, qmi_kind, 0)                                                                          \
    B(WATCHDOG, 0x400d8000, FREE, dog_kind, 0)                                                                         \
    B(BOOTRAM, 0x400e0000, FREE, bootram_kind, 0)                                                                      \
    B(ROSC, 0x400e8000, FREE, rosc_kind, 0)                                                                            \
    B(TRNG, 0x400f0000, R_TRNG, absent, 0)                                                                             \
    B(SHA256, 0x400f8000, R_SHA256, absent, 0)                                                                         \
    B(POWMAN, 0x40100000, FREE, powman_kind, 0)                                                                        \
    B(TICKS, 0x40108000, FREE, ticks_kind, 0)                                                                          \
    B(OTP, 0x40120000, FREE, absent, 0)                                                                                \
    B(OTP_DATA, 0x40130000, FREE, absent, 0)                                                                           \
    B(OTP_DATA_GUARDED, 0x40138000, FREE, absent, 0)                                                                   \
    B(CORESIGHT, 0x40140000, FREE, absent, 0)                                                                          \
    B(GLITCH_DETECTOR, 0x40158000, FREE, absent, 0)                                                                    \
    B(TBMAN, 0x40160000, R_TBMAN, absent, 0)                                                                           \
    B(DMA, 0x50000000, R_DMA, dma_kind, 0)                                                                             \
    B(USBCTRL_DPRAM, 0x50100000, R_USBCTRL, usb_memory_kind, 0)                                                                 \
    B(USBCTRL, 0x50110000, R_USBCTRL, usb_kind, 0)                                                                     \
    B(PIO0, 0x50200000, R_PIO0, pio_kind, 0)                                                                           \
    B(PIO1, 0x50300000, R_PIO1, pio_kind, 1)                                                                           \
    B(PIO2, 0x50400000, R_PIO2, pio_kind, 2)                                                                           \
    B(XIP_AUX, 0x50500000, FREE, absent, 0)                                                                            \
    B(HSTX_FIFO, 0x50600000, R_HSTX, absent, 0)                                                                        \
    B(CORESIGHT_TRACE, 0x50700000, FREE, absent, 0)                                                                    \
    B(SIO, SIO_BASE, FREE, sio_kind, 0)
/* clang-format on */

#define TEXT_(x) #x
#define TEXT(x) TEXT_(x)

#define SOC_NAME(x) rp2350_##x
#define SOC_ARM rp2350_arm

#include "soc/chip.h"

/* Later parts use the names of register bits that earlier ones define. */
/* clang-format off */
#include "soc/oscillators.c"
#include "soc/clock.c"
#include "soc/generators.c"
#include "soc/ticks.c"
#include "soc/time.c"
#include "soc/functions.c"
#include "soc/pins.c"
#include "soc/sio.c"
#include "soc/talk.c"
#include "soc/uart.c"
#include "soc/spi.c"
#include "soc/i2c.c"
#include "soc/pwm.c"
#include "soc/adc.c"
#include "soc/dma.c"
#include "soc/dma_time.c"
#include "soc/pio.c"
#include "soc/resets.c"
#include "soc/power.c"
#include "soc/flash.c"
#include "soc/nor.c"
#include "soc/coprocessor.c"
#include "soc/redundancy.c"
#include "soc/usb.c"
#include "soc/rom.c"
#include "soc/calls.c"
#include "soc/frame.c"
/* clang-format on */

/* ------------------------------------------------------------------ buses */

/* The block at an address, or -1. On APB they lie at multiples of 32 KiB (DS 2.2.4), on AHB at such of
 * 1 MiB, and in the one of USB the registers behind its memory. Each fills 16 KiB there, a quarter for each of the ways
 * to write it. */
static int block_at(uint32_t addr) {
    uint32_t base = addr >> 28 == 4       ? addr & ~0x7fffu
                    : addr >> 20 == 0x501 ? addr & ~0xffffu
                    : addr >> 28 == 5     ? addr & ~0xfffffu
                                          : addr & ~0xfffu;
    if (addr >> 28 == 4 && (addr & 0x4000) && base != 0x40130000)
        return -1;
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].base == base)
            return n;
    return -1;
}

static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    chip *c = state;
    if (addr - RAM_BASE <= (uint32_t)(RAM_BYTES - bytes))
        return assemble(c->ram + (addr - RAM_BASE), bytes);
    if (addr - FLASH_BASE <= (uint32_t)(FLASH_BYTES - bytes)) {
        uint32_t word = ~0u;
        if (c->flash.now)
            nh_fault(p,
                     "the flash is read at 0x%08x, not by an instruction, while it erases or programs: a bus error "
                     "on the chip",
                     (unsigned)addr);
        if (nh_firmware_of(p))
            nh_flash_load(p, addr, &word, (uint32_t)bytes);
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
    if (addr >> 26 == 6) {
        flash_maintains(p, c, addr);
        return;
    }
    if (addr - FLASH_BASE < FLASH_BYTES) {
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
    /* DS 2.1.5: the bus repeats a narrow value over the word, and the register takes all of it. */
    value = bytes == 1 ? (value & 0xff) * 0x01010101u : bytes == 2 ? (value & 0xffff) * 0x00010001u : value;
    blocks[n].kind->write(p, c, blocks[n].n, addr & 0xffc, value, n == B_SIO ? PUT : (how)(addr >> 12 & 3));
}

/* ---------------------------------------------- the core, see nh_cortex.h */

#define IRQ_NAME(name, n) [n] = #name,
static const char *const irq_names[IRQS] = {IRQ_LIST(IRQ_NAME)};

/* DS 3.7.2 and 7.4: SYSRESETREQ only resets the core that asks for it; the ROM starts it again, and all
 * the rest stays as it is. */
static void core_resets(nh_part *p, void *state, nh_cortex_reason why) {
    (void)why;
    chip *c = state;
    nh_core_reset(p);
    flash_breaks(p, c, false);
    memset(&c->rom, 0, sizeof c->rom);
    c->kept.reason = 0; /* DS 12.9.7 */
    core_waits(p, c);
}

static nh_time core_sleeps(nh_part *p, void *state, bool on, bool deep) {
    if (on && deep)
        refuse(p, "the state SLEEP of the chip (SLEEPDEEP)");
    supply_current(p, state);
    return 0;
}

const nh_cortex_chip rp2350_arm = {
    .kind = NH_CORTEX_M33,
    .irqs = IRQS,
    .priority_bits = 4, /* DS 3.7.4.2 */
    .systick_divider = 0,
    .vectors = FLASH_BASE,
    .cpuid = 0x411fd210, /* r1p0, DS 3.7.5 */
    .secure = true,
    .irq_names = irq_names,
    .read = bus_read,
    .write = bus_write,
    .reset = core_resets,
    .sleep = core_sleeps,
    .coprocessors = BIT(PINS_PORT) | BIT(DOUBLES_PORT) | BIT(OTHER_DOUBLES_PORT) | BIT(REDUNDANCY_PORT),
    .coprocessor = coprocessor_does,
};

static bool core_calls(nh_part *p, chip *c, nh_cpu_event event, uint32_t arg) {
    return (event == NH_CPU_BAD_FETCH && arg < ROM_BYTES && rom_called(p, c, arg)) ||
           (event == NH_CPU_ILLEGAL && flash_setup_called(p, c));
}

const nh_model rp2350 = {
    .name = "rp2350",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .heard = heard,
    .sent = sent,
};
