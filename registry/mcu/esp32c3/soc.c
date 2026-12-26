/* soc.c - ESP32-C3: everything around its core. soc/chip.h says what the model is written after;
 * the other files of soc/ hold the peripherals. This one has the time, the buses and the functions
 * the runtime calls. */
#include <math.h>
#include <string.h>

#include "nh_math.h"
#include "soc/chip.h"
#include "soc/rom_names.h"

enum {
    U_GPIO,
    U_SYSTIMER,
    U_UART0,
    U_UART1,
    U_MATRIX,
    U_MUX,
    U_RTC,
    U_TIMG0,
    U_TIMG1,
    U_USB,
    U_LEDC,
    U_SPI,
    U_TWAI,
    U_DMA,
    U_I2S,
    U_RMT,
    U_SPI1,
    U_SPI0,
    U_CACHE,
    U_WATCH,
    U_SENSITIVE,
    U_ADC,
    U_ANALOG,
    U_EFUSE,
    U_SYSCON,
    U_SYSTEM,
    UNITS,
};

static void units_reset(nh_part *p, chip *c);
static void units_of_rom(nh_part *p, chip *c);
static void unit_values(chip *c, int n);
static void watchdogs_silence(chip *c);
static bool resets_rtc(uint32_t cause);
static void bus_write(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes);
static bool rom_called(nh_part *p, chip *c, uint32_t at);
static void rom_left(chip *c);
static void rom_variables(nh_part *p, chip *c);
static void rom_leaves(nh_part *p, chip *c, uint32_t to);
static uint8_t *memory(chip *c, uint32_t addr, int bytes);
static void rom_due(nh_part *p, chip *c);

static uint32_t assemble(const uint8_t *from, int bytes) {
    uint32_t v = 0;
    for (int i = 0; i < bytes; i++)
        v |= (uint32_t)from[i] << (8 * i);
    return v;
}

/* Later parts use the names of register bits that earlier ones define. */
/* clang-format off */
#include "soc/core.c"
#include "soc/usb.c"
#include "soc/pins.c"
#include "soc/uart.c"
#include "soc/time.c"
#include "soc/ledc.c"
#include "soc/spi.c"
#include "soc/twai.c"
#include "soc/dma.c"
#include "soc/i2s.c"
#include "soc/rmt.c"
#include "soc/flash.c"
#include "soc/adc.c"
#include "soc/watch.c"
#include "soc/sleep.c"
#include "soc/loader.c"
#include "soc/power.c"
#include "soc/rom.c"
#include "soc/rom_flash.c"
#include "soc/rom_sums.c"
#include "soc/rom_calls.c"
/* clang-format on */

static void refuse(nh_part *p, const char *what) {
    nh_fault(p, "%s is not modelled", what);
}

/* ------------------------------------------------------------------- time */

static void begin(nh_part *p, chip *c) {
    c->now = nh_now(p);
}

static void wait_for(chip *c, int what, nh_time when) {
    if (c->due[what] == when)
        return;
    c->due[what] = when;
    c->replan = true;
}

static void watchdogs_silence(chip *c) {
    for (int i = WAIT_MWDT; i <= WAIT_SWD; i++)
        wait_for(c, i, NEVER);
}

/* A part has a single wake-up, so the earliest of all is asked for. */
static void finish(nh_part *p, chip *c) {
    if (!c->replan)
        return;
    c->replan = false;
    nh_time when = NEVER;
    for (int i = 0; i < WAITS; i++)
        if (c->due[i] < when)
            when = c->due[i];
    if (when == c->asked)
        return;
    c->asked = when;
    nh_wake_at(p, when);
}

static void happens(nh_part *p, chip *c, int what) {
    switch (what) {
    case WAIT_SYSTIMER:
    case WAIT_SYSTIMER + 1:
    case WAIT_SYSTIMER + 2:
        systimer_due(p, c, what - WAIT_SYSTIMER);
        break;
    case WAIT_SEND:
    case WAIT_SEND + 1:
        send_due(p, c, what - WAIT_SEND);
        break;
    case WAIT_RECEIVE:
    case WAIT_RECEIVE + 1:
        receive_due(c, what - WAIT_RECEIVE);
        break;
    case WAIT_TIMER:
    case WAIT_TIMER + 1:
        general_due(c, what - WAIT_TIMER);
        break;
    case WAIT_MWDT:
    case WAIT_MWDT + 1:
        mwdt_due(c, what - WAIT_MWDT);
        break;
    case WAIT_RWDT:
        rwdt_due(c);
        break;
    case WAIT_SWD:
        ask_reset(c, RESET_SWD);
        break;
    case WAIT_CALIBRATION:
        calibration_due(c);
        break;
    case WAIT_LEDC_TIMER:
    case WAIT_LEDC_TIMER + 1:
    case WAIT_LEDC_TIMER + 2:
    case WAIT_LEDC_TIMER + 3:
        ledc_timer_due(p, c, what - WAIT_LEDC_TIMER);
        break;
    case WAIT_LEDC_CHANNEL:
    case WAIT_LEDC_CHANNEL + 1:
    case WAIT_LEDC_CHANNEL + 2:
    case WAIT_LEDC_CHANNEL + 3:
    case WAIT_LEDC_CHANNEL + 4:
    case WAIT_LEDC_CHANNEL + 5:
        channel_plan(p, c, what - WAIT_LEDC_CHANNEL);
        break;
    case WAIT_ADC:
        adc_due(c);
        break;
    case WAIT_RMT:
        rmt_due(p, c);
        break;
    case WAIT_SPI2:
        spi_due(c);
        break;
    case WAIT_LINES:
        lines_due(p, c);
        break;
    case WAIT_SPI1:
        spi1_due(p, c);
        break;
    case WAIT_SPI0:
        spi0_due(p, c);
        break;
    case WAIT_FLASH:
        flash_due(p, c);
        break;
    case WAIT_TWAI:
        twai_due(p, c);
        break;
    case WAIT_USB:
        usb_due(c);
        break;
    case WAIT_RTC_TIMER:
        rtc_timer_due(c);
        break;
    case WAIT_RISE:
        sleep_ends(p, c);
        break;
    case WAIT_START:
        start_due(p, c);
        break;
    case WAIT_ROM:
        rom_due(p, c);
        break;
    }
}

/* ------------------------------------------------------------------ units */

/* clang-format off */
#define UNIT(address, table, member, enable, text) \
    {address, sizeof ((chip *)0)->member, table, sizeof table / sizeof table[0], offsetof(chip, member), enable, text}
static const unit units[UNITS] = {
    [U_GPIO] = UNIT(0x60004000, gpio_regs, gpio, 0, "GPIO"),
    [U_SYSTIMER] = UNIT(0x60023000, systimer_regs, systimer.r, BIT(29), "the system timer"),
    [U_UART0] = UNIT(0x60000000, uart_regs, uarts[0].r, BIT(2), "UART0"),
    [U_UART1] = UNIT(0x60010000, uart_regs, uarts[1].r, BIT(5), "UART1"),
    [U_MATRIX] = UNIT(0x600c2000, matrix_regs, matrix, 0, "the interrupt matrix"),
    [U_MUX] = UNIT(0x60009000, mux_regs, mux, 0, "IO_MUX"),
    [U_RTC] = UNIT(0x60008000, rtc_regs, rtc, 0, "RTC_CNTL"),
    [U_TIMG0] = UNIT(0x6001f000, timg_regs, timg[0], BIT(13), "timer group 0"),
    [U_TIMG1] = UNIT(0x60020000, timg_regs, timg[1], BIT(15), "timer group 1"),
    [U_USB] = UNIT(0x60043000, usb_regs, usb, BIT(23), "the USB port"),
    [U_LEDC] = UNIT(0x60019000, ledc_regs, ledc.r, BIT(11), "the LEDC"),
    [U_SPI] = UNIT(0x60024000, spi_regs, spi.r, BIT(6), "SPI2"),
    [U_TWAI] = UNIT(0x6002b000, twai_regs, twai.r, BIT(19), "the CAN controller"),
    [U_DMA] = UNIT(0x6003f000, dma_regs, dma.r, SECOND | BIT(6), "GDMA"),
    [U_I2S] = UNIT(0x6002d000, i2s_regs, i2s.r, BIT(21), "I2S"),
    [U_RMT] = UNIT(0x60016000, rmt_regs, rmt.r, BIT(9), "the RMT"),
    [U_CACHE] = UNIT(0x600c4000, cache_regs, extmem, 0, "the cache"),
    [U_SPI0] = UNIT(0x60003000, fill_regs, spi0, 0, "SPI0"),
    [U_SPI1] = UNIT(0x60002000, flash_regs, spi1, 0, "SPI1"),
    [U_ADC] = UNIT(0x60040000, adc_regs, adc, BIT(28), "the ADC"),
    [U_ANALOG] = UNIT(0x6000e000, analog_regs, analog, 0, "the bus to the analog registers"),
    [U_EFUSE] = UNIT(0x60008800, efuse_regs, efuse, 0, "the eFuses"),
    [U_WATCH] = UNIT(0x600ce000, watch_regs, watch, 0, "the watch on the core"),
    [U_SENSITIVE] = UNIT(0x600c1000, guard_regs, sensitive, 0, "SENSITIVE"),
    [U_SYSCON] = UNIT(0x60026000, syscon_regs, syscon, 0, "SYSCON"),
    [U_SYSTEM] = UNIT(0x600c0000, system_regs, system, 0, "SYSTEM"),
};
/* clang-format on */

static uint32_t *unit_words(chip *c, int n) {
    return (uint32_t *)(void *)((char *)c + units[n].at);
}

static const reg *find_reg(const unit *u, uint32_t at) {
    for (uint32_t i = 0; i < u->count; i++)
        if (at - u->regs[i].at < u->regs[i].count)
            return &u->regs[i];
    return NULL;
}

/* The registers of a unit as after a reset. */
static void unit_values(chip *c, int n) {
    const unit *u = &units[n];
    uint32_t *r = unit_words(c, n);
    memset(r, 0, u->size);
    for (uint32_t i = 0; i < u->count; i++)
        for (uint32_t k = 0; k < u->regs[i].count; k++)
            r[u->regs[i].at + k] = u->regs[i].reset;
}

static void unit_reset(nh_part *p, chip *c, int n) {
    unit_values(c, n);
    switch (n) {
    case U_SYSTIMER:
        systimer_reset(c);
        break;
    case U_UART0:
    case U_UART1:
        n -= U_UART0;
        if (c->uarts[n].sending || c->uarts[n].tx_count)
            nh_fault(p, "UART%d is reset while it is sending", n);
        uart_quiet(p, c, n);
        c->uarts[n].rx_count = c->uarts[n].tx_count = 0;
        uart_init(c, n);
        uart_start(p, c, n);
        wait_for(c, WAIT_SEND + n, NEVER);
        break;
    case U_TIMG0:
    case U_TIMG1:
        timg_reset(c, n - U_TIMG0);
        break;
    case U_USB:
        usb_reset(p, c);
        pads_changed(p, c);
        break;
    case U_LEDC:
        ledc_reset(p, c);
        break;
    case U_RMT:
        rmt_reset(p, c);
        break;
    case U_TWAI:
        twai_reset(p, c);
        break;
    case U_DMA:
        dma_reset(c);
        break;
    case U_I2S:
        i2s_reset(p, c);
        break;
    case U_SPI:
        spi_reset(p, c);
        break;
    case U_SPI1:
        c->flash.until = 0;
        break;
    case U_ADC:
        adc_reset(c);
        break;
    case U_ANALOG:
        memset(c->sar, 0, sizeof c->sar);
        memset(c->regulators, 0, sizeof c->regulators);
        memset(c->pll, 0, sizeof c->pll);
        memset(c->reference, 0, sizeof c->reference);
        break;
    case U_EFUSE:
        efuse_init(p, c);
        break;
    }
}

/* All but the RTC. The reset may cut a frame of a UART short, which is no fault. One that comes over USB
 * leaves the USB port as it is, or the computer would lose it, and so did one by software on a real chip. */
static void units_reset(nh_part *p, chip *c) {
    bool all = resets_rtc(c->cause);
    uint32_t stays = BIT(U_RTC) | BIT(U_SYSTEM) | (all ? 0 : BIT(U_USB));
    for (int n = 0; n < 2; n++)
        uart_cut(p, c, n);
    memset(c->uarts, 0, sizeof c->uarts);
    unit_values(c, U_SYSTEM);
    for (int n = 0; n < UNITS; n++)
        if (!(stays & BIT(n)))
            unit_values(c, n);
    for (int n = 0; n < UNITS; n++)
        if (!(stays & BIT(n)))
            unit_reset(p, c, n);
    usb_irqs(c);
}

/* After a reset of the core alone all units go on. Those that the ROM needs it sets up anew, and that it lets go of all
 * interrupts is an assumption: it would be caught by one before it has a handler. That the protection of the memory is
 * gone after it follows from ESP-IDF, which restarts so and would not go on if it found that still locked. */
static void units_of_rom(nh_part *p, chip *c) {
    static const int taken[] = {U_UART0, U_MATRIX, U_CACHE, U_SPI0, U_SPI1, U_SENSITIVE};
    uart_cut(p, c, 0);
    memset(&c->uarts[0], 0, sizeof c->uarts[0]);
    for (size_t i = 0; i < sizeof taken / sizeof taken[0]; i++)
        unit_reset(p, c, taken[i]);
}

static void system_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    if (at == SYS_RST_EN0 || at == SYS_RST_EN1)
        for (int n = 0; n < UNITS; n++)
            if (!(units[n].enable & SECOND) == (at == SYS_RST_EN0) && units[n].enable & ~SECOND & value & ~old)
                unit_reset(p, c, n);
    if (at - SYS_FROM_CPU < 4)
        source(c, 50 + (int)(at - SYS_FROM_CPU), value);
    if (at == SYS_CPU_PER_CONF || at == SYS_SYSCLK_CONF)
        clocks_changed(p, c);
}

static uint32_t unit_shows(nh_part *p, chip *c, int n, uint32_t at) {
    switch (n) {
    case U_GPIO:
        return gpio_reads(c, at);
    case U_SYSTIMER:
        return systimer_reads(c, at);
    case U_UART0:
    case U_UART1:
        return uart_reads(p, c, n - U_UART0, at);
    case U_MATRIX:
        return matrix_reads(c, at);
    case U_RTC:
        return rtc_reads(c, at);
    case U_LEDC:
        return ledc_reads(c, at);
    case U_TWAI:
        return twai_reads(c, at);
    case U_DMA:
        return dma_reads(c, at);
    case U_I2S:
        return i2s_reads(c);
    case U_SPI:
        return c->spi.r[SPI_RAW] & c->spi.r[SPI_ENA];
    case U_RMT:
        return c->rmt.r[RMT_RAW] & c->rmt.r[RMT_ENA];
    case U_ADC:
        return adc_reads(c);
    case U_SYSCON:
        return random_word(p, c);
    case U_USB:
        return usb_reads(p, c, at);
    default: /* the timer groups; the others have none of this kind */
        return timg_reads(c, n - U_TIMG0, at);
    }
}

static void unit_wrote(nh_part *p, chip *c, int n, uint32_t at, uint32_t old, uint32_t value) {
    switch (n) {
    case U_GPIO:
        gpio_wrote(p, c, at, old, value);
        break;
    case U_SYSTIMER:
        systimer_wrote(c, at, old, value);
        break;
    case U_UART0:
    case U_UART1:
        uart_wrote(p, c, n - U_UART0, at, value);
        break;
    case U_MATRIX:
        matrix_wrote(c, at, value);
        break;
    case U_MUX:
        mux_wrote(p, c, at, value);
        break;
    case U_RTC:
        rtc_wrote(p, c, at, old, value);
        break;
    case U_TIMG0:
    case U_TIMG1:
        timg_wrote(p, c, n - U_TIMG0, at, old, value);
        break;
    case U_USB:
        usb_wrote(p, c, at, value);
        if (at == USB_CONF0)
            pads_changed(p, c);
        break;
    case U_LEDC:
        ledc_wrote(p, c, at, old, value);
        break;
    case U_RMT:
        rmt_wrote(p, c, at, value);
        break;
    case U_TWAI:
        twai_wrote(p, c, at, old, value);
        break;
    case U_DMA:
        dma_wrote(p, c, at, value);
        break;
    case U_I2S:
        i2s_wrote(p, c, at, old, value);
        break;
    case U_SPI:
        spi_wrote(p, c, at, old, value);
        break;
    case U_SPI1:
        flash_wrote(p, c, at, value);
        break;
    case U_SPI0:
        if (at != MEM_CLOCK_GATE)
            spi0_wrote(p, c);
        break;
    case U_CACHE:
        cache_wrote(p, c, at);
        break;
    case U_SENSITIVE:
        nh_note_once(p,
                     "the program protects memory and units (SENSITIVE_..._PMS_...): an access that a real chip would "
                     "stop goes on here");
        break;
    case U_WATCH:
        watch_wrote(p, at, value);
        break;
    case U_ADC:
        adc_wrote(p, c, at, old, value);
        break;
    case U_ANALOG:
        analog_wrote(p, c, at, value);
        break;
    case U_SYSTEM:
        system_wrote(p, c, at, old, value);
        break;
    }
}

/* Registers of units that are not modelled else: what programs of esp-hal set at their start so that the parts behind
 * them go off in a sleep. Here those do nothing. The places are in Espressif's own files for the chip, soc/syscon_reg.h
 * and soc/extmem_reg.h, or in no document but the source of ESP-IDF, rtc_sleep_pu(). */
static const struct {
    uint32_t addr, reset, can;
    const char *name;
} lone_regs[] = {
    {0x60004f20, 0, 0, "GPIOSD_SIGMADELTA_CG_REG"},
    {0x600c4008, 5, 5, "EXTMEM_ICACHE_TAG_POWER_CTRL_REG"},
    {0x600c40ac, 5, 5, "EXTMEM_CACHE_MMU_POWER_CTRL_REG"},
    {0x6001d054, 0, 0x0a, "BBPD_CTRL of the radio"},
    {0x6001ccd4, 0, 0xaa, "NRXPD_CTRL of the radio"},
    {0x60006090, 0, 0x20, "FE_GEN_CTRL of the radio"},
    {0x600050f0, 0, 0x400, "FE2_TX_INTERP_CTRL of the radio"},
};
_Static_assert(sizeof lone_regs / sizeof lone_regs[0] == LONE_REGS, "a place for each");

static void lone_reset(chip *c) {
    for (int i = 0; i < LONE_REGS; i++)
        c->lone[i] = lone_regs[i].reset;
}
static int lone_of(uint32_t addr) {
    for (int i = 0; i < LONE_REGS; i++)
        if (addr == lone_regs[i].addr)
            return i;
    return -1;
}

static void refuse_bits(nh_part *p, uint32_t bits, const char *name) {
    nh_fault(p, "the change of the bits 0x%08x in %s is not modelled or has no effect", (unsigned)bits, name);
}

/* The register at an address, if it holds what was written, or NULL */
static const reg *setting_of(const unit *u, uint32_t addr) {
    const reg *r = find_reg(u, (addr & 0x7ff) / 4);
    return r && r->kind == PLAIN ? r : NULL;
}

/* The unit that takes this access, or -1 after a complaint. TRM 6.2.4: a unit without its clock
 * or in reset does not answer. What answers here in reset is a register that holds a setting, to a program that reads
 * it, since the driver of ESP-IDF for a UART begins so: with the value after a reset. */
static int unit_of(nh_part *p, chip *c, uint32_t addr, int bytes, bool read) {
    for (int n = 0; n < UNITS; n++) {
        const unit *u = &units[n];
        if (addr >> 11 != u->base >> 11) /* no unit here has more than 2 KiB of registers */
            continue;
        int second = u->enable & SECOND ? 1 : 0;
        uint32_t bit = u->enable & ~SECOND;
        if (bit & ~c->system[SYS_CLK_EN0 + second])
            nh_fault(p, "%s is used while its clock is off (SYSTEM_PERIP_CLK_EN%d_REG)", u->name, second);
        else if (bit & c->system[SYS_RST_EN0 + second] && read && bytes == 4 && setting_of(u, addr)) {
            nh_note_once(p, "%s of %s is read while that is held in reset: it is taken to be as after it",
                         setting_of(u, addr)->name, u->name);
            return n;
        } else if (bit & c->system[SYS_RST_EN0 + second])
            nh_fault(p, "%s is used while it is held in reset (SYSTEM_PERIP_RST_EN%d_REG)", u->name, second);
        else if (bytes != 4)
            nh_fault(p, "%s is modelled for accesses of whole words only", u->name);
        else
            return n;
        return -1;
    }
    nh_fault(p, "there is nothing modelled at the address 0x%08x", (unsigned)addr);
    return -1;
}

static const reg *reg_of(nh_part *p, int n, uint32_t at) {
    const reg *r = find_reg(&units[n], at);
    if (!r)
        nh_fault(p, "the register of %s at offset 0x%03x is not modelled", units[n].name, (unsigned)at * 4);
    return r;
}

static uint32_t unit_read(nh_part *p, chip *c, uint32_t addr, int bytes) {
    if (lone_of(addr) >= 0) /* esp-hal takes some of them by their lowest byte */
        return c->lone[lone_of(addr)] & ~0u >> (32 - 8 * bytes);
    int n = unit_of(p, c, addr, bytes, true);
    uint32_t at = (addr & 0x7ff) / 4;
    const reg *r = n < 0 ? NULL : reg_of(p, n, at);
    if (!r || r->kind == ACTS)
        return 0;
    if (r->kind == SHOWN)
        return unit_shows(p, c, n, at);
    uint32_t *word = &unit_words(c, n)[at];
    nh_core_shows(p, word, 4);
    return *word;
}

static void unit_write(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes) {
    int lone = lone_of(addr);
    if (lone >= 0) {
        value |= c->lone[lone] & ~(~0u >> (32 - 8 * bytes));
        uint32_t wrong = (c->lone[lone] ^ value) & ~lone_regs[lone].can;
        if (wrong)
            refuse_bits(p, wrong, lone_regs[lone].name);
        c->lone[lone] = value ^ wrong;
        return;
    }
    int n = unit_of(p, c, addr, bytes, false);
    uint32_t at = (addr & 0x7ff) / 4;
    const reg *r = n < 0 ? NULL : reg_of(p, n, at);
    if (!r)
        return;
    if ((n == U_TIMG0 || n == U_TIMG1) && !timg_open(c, n - U_TIMG0, at)) {
        nh_fault(p, "%s is written while TIMG_WDTWPROTECT_REG does not hold the key (TRM 12.2.2.3)", r->name);
        return;
    }
    if (n == U_RTC && !rtc_open(c, at) && c->rtc[at] != value) {
        nh_fault(p, "%s is written while its write protection does not hold the key (TRM chapter 12)", r->name);
        return;
    }
    if (n == U_SYSTEM && at == SYS_RST_EN1)
        value &= r->can; /* ESP-IDF sets what it does not switch on, the bits of nobody among it */
    uint32_t *word = &unit_words(c, n)[at], old = r->kind == PLAIN ? *word : 0;
    uint32_t can = r->can | (n == U_MUX && !(BONDED & BIT(at - MUX_PAD)) ? FUN_DRV : 0);
    if ((old ^ value) & ~can) {
        refuse_bits(p, (old ^ value) & ~can, r->name);
        value = (value & can) | (old & ~can);
    }
    if (r->kind == PLAIN)
        *word = value;
    unit_wrote(p, c, n, at, old, value);
}

/* ------------------------------------------------------------------ buses */

/* The memory at an address, or NULL. */
static uint8_t *memory(chip *c, uint32_t addr, int bytes) {
    if (addr - RAM_DATA <= (uint32_t)(RAM_BYTES - bytes))
        return c->ram + (addr - RAM_DATA);
    if (addr - RAM_CODE <= (uint32_t)(RAM_BYTES - bytes))
        return c->ram + (addr - RAM_CODE);
    if (addr - FAST_BASE <= (uint32_t)(FAST_BYTES - bytes))
        return c->fast + (addr - FAST_BASE);
    return NULL;
}

/* TRM 3.3.1: through the instruction bus only whole words can be read and written. */
static void check_bus(nh_part *p, uint32_t addr, int bytes) {
    if (addr >> 24 != 0x3c && addr >> 24 != 0x3f && addr >> 28 == 4 && bytes != 4)
        nh_fault(p, "the instruction bus reads whole words only, not %d byte%s at 0x%08x (TRM 3.3.1)", bytes,
                 bytes > 1 ? "s" : "", (unsigned)addr);
}

/* It is a mistake of the program. The chip goes on without a word: a real one raised no exception, read 0 and lost what
 * was written (examples/truth/records/crash-revision-0.4.txt). */
static void nowhere(nh_part *p, const chip *c, uint32_t addr) {
    if (in_windows(addr) && flash_place(c, addr) == ~0u)
        nh_fault(p, "nothing of the flash is seen at the address 0x%08x: %s", (unsigned)addr, unseen(c));
    else
        nh_fault(p, "there is nothing at the address 0x%08x", (unsigned)addr);
}

static uint32_t bus_read(nh_part *p, chip *c, uint32_t addr, int bytes) {
    if (addr - PAGE_TABLE < 4 * TABLE_PAGES)
        return c->table[(addr - PAGE_TABLE) / 4];
    if (addr >> 28 == 6)
        return unit_read(p, c, addr, bytes);
    if (addr - ROM_DATA < ROM_DATA_BYTES)
        return rom_constant(p, addr);
    check_bus(p, addr, bytes);
    const uint8_t *from = memory(c, addr, bytes);
    if (from)
        return assemble(from, bytes);
    uint32_t at = flash_place(c, addr);
    if (at <= (uint32_t)(FLASH_BYTES - bytes)) {
        uint8_t there[4] = {0xff, 0xff, 0xff, 0xff};
        if (nh_firmware_of(p))
            nh_flash_load(p, FLASH_CODE + at, there, (uint32_t)bytes);
        return assemble(there, bytes);
    }
    nowhere(p, c, addr);
    return 0;
}

static void bus_write(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes) {
    if (addr - PAGE_TABLE < 4 * TABLE_PAGES) {
        table_wrote(p, c, addr, value, bytes);
        return;
    }
    if (addr >> 28 == 6) {
        unit_write(p, c, addr, value, bytes);
        return;
    }
    check_bus(p, addr, bytes);
    uint8_t *to = memory(c, addr, bytes);
    if (!to)
        nowhere(p, c, addr);
    for (int i = 0; to && i < bytes; i++)
        to[i] = value >> (8 * i) & 0xff;
}

/* ---------------------------------------------- what the runtime calls */

uint32_t esp32c3_read(nh_part *p, void *state, uint32_t addr, int bytes) {
    chip *c = state;
    begin(p, c);
    uint32_t value = bus_read(p, c, addr, bytes);
    finish(p, c);
    return value;
}

void esp32c3_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes) {
    chip *c = state;
    begin(p, c);
    bus_write(p, c, addr, value, bytes);
    finish(p, c);
}

uint8_t *esp32c3_ram(void *state) {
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
        if (c->due[i] > c->now) {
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
    if (pin != PIN_EN && !(c->heard & BIT(pad_of_pin[pin]))) {
        pad_level(p, c, pad_of_pin[pin], high);
        return;
    }
    if (!nh_core_ready(p))
        return;
    begin(p, c);
    if (pin == PIN_EN)
        enable_pin(p, c, high);
    else
        pad_level(p, c, pad_of_pin[pin], high);
    settle(p, c);
}

/* The slow oscillator has another speed. The stage of a watchdog that runs is taken anew. */
static void stimulus(nh_part *p, void *state, int index, double value) {
    chip *c = state;
    if (index != STIM_SLOW_CLOCK)
        return;
    begin(p, c);
    rtc_clock(c, (nh_time)((double)NH_S / value + 0.5));
    watchdogs_plan(c);
    rtc_alarm_plan(c);
    settle(p, c);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    chip *c = state;
    begin(p, c);
    if (port == USB_PORT)
        usb_heard(p, c, m);
    else if (port == CAN_PORT)
        twai_heard(p, c, m);
    else if (port == I2S_PORT)
        i2s_heard(p, c, m);
    else if (port >= UART_PORT)
        uart_heard(c, port - UART_PORT, m);
    else
        spi_heard(c, m);
    settle(p, c);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    chip *c = state;
    if (port == USB_PORT)
        return;
    begin(p, c);
    if (port == CAN_PORT)
        twai_sent(p, c, m, good);
    else if (port == I2S_PORT)
        i2s_sent(p, c);
    else if (port >= UART_PORT)
        uart_sent(p, c, port - UART_PORT, m);
    else
        spi_sent(p, c);
    settle(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    nh_core_lags(p);
    begin(p, c);
    c->asked = NEVER;
    for (int i = 0; i < WAITS; i++)
        c->due[i] = NEVER;
    power_up(p, c);
    settle(p, c);
}

const nh_model esp32c3 = {
    .name = "esp32c3",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .heard = heard,
    .sent = sent,
};
