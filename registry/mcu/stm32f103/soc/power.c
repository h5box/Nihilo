/* power.c - how long resets take (RM 6.1), the supply and its registers (PWR, RM chapter 4), the current drawn, and the
 * words written in the factory (RM chapter 28). The Stop and Standby modes are refused, and with them RTC and BKP. */

enum { PWR_CR = 0x00, PWR_CSR = 0x04 };
#define PVDE BIT(4)
#define PVDO BIT(2)

#define POWER_ON_DELAY (2500 * NH_US) /* DS table 11, TRSTTEMPO */
#define RESET_PULSE (20 * NH_US)      /* RM 6.1.2 */
/* From the end of a reset to the first instruction. Nothing at hand has a number for it; an estimate. */
#define RESET_DELAY (10 * NH_US)

static uint32_t rubbish(uint32_t n);

static void ram_starts(chip *c) {
    c->loaded = false;
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
}

static void backup_clears(chip *c) {
    (void)c;
}

static void rtc_clear(nh_part *p, chip *c) {
    (void)p, (void)c;
}

/* After a reset; `supply`: it had been away. */
static void pwr_reset(chip *c, bool supply) {
    (void)c, (void)supply;
}

static void core_starts(nh_part *p, chip *c, const nh_cortex_chip *from);

/* BOOT0 is high. RM 2.4: BOOT1, which is PB2, says whether the boot loader begins or what is in the RAM. A program for
 * the RAM has come through the boot loader (AN3155): its command Go takes the stack and the first address from
 * where the program lies, and only that is modelled of it. Where VTOR points then no document says; a program that does
 * not set it is lost here. */
static void boots_otherwise(nh_part *p, chip *c) {
    const nh_firmware *f = nh_firmware_of(p);
    if (nh_level(p, PIN_PB2)) {
        nh_fault(p,
                 "BOOT0 and BOOT1 (PB2) are high at the end of a reset: the chip starts what is in its RAM (RM 2.4)");
    } else if (!f->loaded_size) {
        nh_fault(
            p, "BOOT0 is high at the end of a reset: the chip starts its boot loader instead of the firmware (RM 2.4)");
    } else if (c->loaded) {
        nh_note(p,
                "the program that was loaded into the RAM is over with this reset: the chip is in its boot loader and "
                "waits for another one");
    } else {
        nh_cortex_chip there = arm;
        there.vectors = f->loaded_base;
        c->loaded = true;
        memcpy(c->ram + (f->loaded_base - RAM_BASE), f->loaded, f->loaded_size);
        core_starts(p, c, &there);
        c->core.vtor = 0;
    }
}

#include "mcu/stm32f4/soc/reset.c"

/* -------------------------------------------------------- the current drawn */

/* DS tables 17 and 18: megahertz, and milliamperes while the core runs from the flash and while it sleeps, typical at
 * 25 °C with a crystal and all peripherals off. Between two rows it is taken to follow a line. In reset the clock is
 * that of the internal oscillator, and the current of a core that sleeps is assumed. */
static void supply_current(nh_part *p, chip *c) {
    static const double rows[][3] = {{0.125, 1.06, 0.95}, {0.5, 1.25, 0.96}, {1, 1.45, 0.98}, {2, 1.9, 1.0},
                                     {4, 2.8, 1.1},       {8, 4.6, 1.2},     {16, 7.4, 1.8},  {24, 10.1, 2.3},
                                     {36, 14.8, 3.1},     {48, 18.6, 3.9},   {72, 27, 5.5}};
    enum { ROWS = sizeof rows / sizeof *rows };
    double mega = hertz_of(c->rcc.hclk) / 1e6;
    int column = c->held || c->core.sleeping ? 2 : 1, i = 1;
    while (i < ROWS - 1 && mega > rows[i][0])
        i++;
    double part = (mega - rows[i - 1][0]) / (rows[i][0] - rows[i - 1][0]);
    double amps = (rows[i - 1][column] + part * (rows[i][column] - rows[i - 1][column])) * 1e-3;
    if (amps == c->amps)
        return;
    c->amps = amps;
    nh_load(p, PIN_VDD, amps);
}

/* The core has fallen asleep with SLEEPDEEP. */
static void stop(nh_part *p, chip *c) {
    (void)c;
    refuse(p, "the Stop or Standby mode of this chip");
}

static nh_time go_on(nh_part *p, chip *c) {
    (void)p, (void)c;
    return 0;
}

/* --------------------------------------------------------- registers of PWR */

/* RM 4.2.3, thresholds of DS table 11: VDD falling and rising, by PLS. PVDO is high while VDD is too low, and is line
 * 16 of EXTI. Nothing calls the model when a voltage moves, so it looks every 10 us, and whenever the firmware asks;
 * how long the detector itself takes no document says. */
#define DETECTOR_LOOKS (10 * NH_US)
enum { EXTI_PVD = 16 };

static void detector_looks(nh_part *p, chip *c) {
    static const double falls[] = {2.08, 2.18, 2.28, 2.38, 2.48, 2.58, 2.68, 2.78};
    static const double rises[] = {2.18, 2.28, 2.38, 2.48, 2.58, 2.68, 2.78, 2.88};
    if (!(c->pwr.cr & PVDE)) {
        c->pwr.low = false;
        wait_time(c, WAIT_PVD, NEVER);
        return;
    }
    double volts = nh_volts(p, PIN_VDD);
    int level = c->pwr.cr >> 5 & 7;
    bool low = volts < (c->pwr.low ? rises : falls)[level];
    wait_time(c, WAIT_PVD, c->now + DETECTOR_LOOKS);
    if (low != c->pwr.low) {
        c->pwr.low = low;
        exti_edge(p, c, EXTI_PVD, low);
    }
}

static void detector_due(nh_part *p, chip *c, int n) {
    (void)n;
    detector_looks(p, c);
}

static uint32_t pwr_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word == PWR_CSR && c->pwr.cr & PVDE)
        detector_looks(p, c);
    else
        stays(p, c, NEVER);
    if (word == PWR_CR)
        value = c->pwr.cr;
    else if (word == PWR_CSR)
        value = c->pwr.low ? PVDO : 0;
    else
        no_register(p, "PWR", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void pwr_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    value = merged(pwr_read(p, c, n, word, 4), value, reg & 3, bytes);
    if (word == PWR_CR) {
        c->pwr.cr = value & 0x1f3; /* CWUF and CSBF clear flags that are never set here */
        detector_looks(p, c);
    } else if (word == PWR_CSR && value & BIT(8)) {
        refuse(p, "the pin WKUP (EWUP in PWR_CSR)");
    }
}

static const block_kind pwr_kind = {.read = pwr_read, .write = pwr_write};

/* ----------------------------------------------------------------- DBGMCU */

/* RM 29.16.3: what goes on while a debugger halts the core. There is none, so all of it can be read again and does
 * nothing. Only the supply resets it. */
static uint32_t debug_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n, (void)bytes;
    if (!(reg & ~3u))
        return 0x20036410; /* revision Y of a chip of medium density, RM 29.6.1 */
    if (reg < 8)
        return c->debug;
    no_register(p, "DBGMCU", reg);
    return 0;
}

static void debug_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (reg != 4 || bytes != 4) {
        no_register(p, "DBGMCU", reg);
        return;
    }
    if (value & BIT(5))
        refuse(p, "TRACE at pins (DBGMCU_CR)");
    c->debug = value & 0x0003ffe7;
}

static const block_kind debug_kind = {.read = debug_read, .write = debug_write};

/* ------------------------------------------------- what the factory wrote */

static uint32_t factory_word(nh_part *p, uint32_t addr) {
    switch (addr) {
    case 0x1ffff7e0: /* RM 28.1, in KiB */
        return 0xffff0000u | FLASH_BYTES / 1024;
    case 0x1ffff7e8: /* RM 28.2: the unique number; that of a chain differs from device to device */
        return 0x00300020u + (uint32_t)nh_node(p);
    case 0x1ffff7ec:
        return 0x5642500b;
    case 0x1ffff7f0:
        return 0x20363253;
    }
    return ~0u;
}

static uint32_t factory_read(nh_part *p, uint32_t addr, int bytes) {
    if (addr < 0x1ffff7e0)
        refuse(p, "the boot loader in the system memory");
    else if (addr >= 0x1ffff800)
        refuse(p, "the option bytes");
    return factory_word(p, addr & ~3u) >> 8 * (addr & 3) & lanes(bytes);
}
