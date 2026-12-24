/* power.c - resets (RM 7.1), the supply and its registers (PWR, RM chapter 6), the current drawn, and
 * the words written in the factory (DS table 5 and section 3.18). */

enum {
    PWR_CR1 = 0x00,
    PWR_CR2 = 0x04,
    PWR_CR3 = 0x08,
    PWR_CR4 = 0x0c,
    PWR_SR1 = 0x10,
    PWR_SR2 = 0x14,
    PWR_SCR = 0x18,
    PWR_PUCRA = 0x20,
    PWR_CR5 = 0x80, /* not in an STM32G0 */
};
/* The last of the registers PWR_PDCRx */
#define PWR_PULLS_END (CHIP_PORTS * 8 + PWR_PUCRA)
#define VOSF BIT(10)

#define POWER_ON_DELAY (250 * NH_US) /* DS table 18, tRSTTEMPO */
#define RESET_PULSE (20 * NH_US)     /* RM 7.1.2 */
/* From the end of a reset to the first instruction. DS table 28 has no number; an estimate. */
#define RESET_DELAY (10 * NH_US)
/* DS table 36, and 35 of the STM32G0: typically, and 40 us at the most, waking on HSI16 with AHB / 8. The changes to
 * and from the boost of range 1 have no number; taken for the same, an estimate. */
#define VOLTAGE_DELAY (20 * NH_US)

/* ----------------------------------------------------------------- resets */

static void ask_reset(nh_part *p, chip *c, uint32_t cause) {
    (void)p;
    c->reset_wanted |= cause;
    wait_time(c, WAIT_RESET, c->now);
}

static void reset_due(nh_part *p, chip *c, int n) {
    (void)p;
    (void)c;
    (void)n; /* settle() in soc.c does it */
}

/* RAM holds anything at power-on; the same anything each time. */
static uint32_t rubbish(uint32_t n) {
    n = (n + 0x9e3779b9u) * 0x85ebca6bu;
    n = (n ^ n >> 13) * 0xc2b2ae35u;
    return n ^ n >> 16;
}

/* Everything returns to its initial value, the pin NRST goes low for a moment (RM 7.1.2), and the
 * core starts once it is high again. */
static void chip_reset(nh_part *p, chip *c, uint32_t cause) {
    nh_core_reset(p);
    memset((char *)c + offsetof(chip, due), 0, sizeof *c - offsetof(chip, due));
    for (int i = 0; i < WAITS; i++)
        c->due[i] = NEVER;
    c->replan = true;
    c->reset_wanted = 0;
    c->core.cpu.bitten = (cause & (RESET_IWDG | RESET_WWDG)) != 0;
    c->reset_flags |= cause | RESET_PIN;
    c->held = true;
    c->core.cpu.asleep = 1;
    c->pwr.cr1 = 1 << 9;
    if (cause & RESET_BOR)
        c->pwr_cr5 = BIT(8);
    c->pwr.cr5 = c->pwr_cr5;
    if (cause != RESET_PIN)
        wait_time(c, WAIT_RELEASE, c->now + (cause & RESET_BOR ? POWER_ON_DELAY : RESET_PULSE));
    rcc_reset(p, c, 0);
    blocks_open(p, c);
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->reset && n != B_RCC)
            blocks[n].kind->reset(p, c, blocks[n].n);
    clocks_update(p, c);
}

#ifdef CHIP_IS_G0
/* RM0444 2.5.4: an STM32G0 looks at its flash when the supply comes, and at BOOT0 only if its option
 * bytes say so, which they do not as it is shipped. */
static bool flash_empty(nh_part *p) {
    const nh_firmware *f = nh_firmware_of(p);
    for (int i = 0; f && i < 8; i++)
        if (f->flash[i] != 0xff)
            return false;
    return f;
}
#endif

static void power_up(nh_part *p, chip *c) {
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
    pads_find(p, c);
#ifdef CHIP_IS_G0
    c->empty = flash_empty(p);
#endif
    chip_reset(p, c, RESET_BOR);
}

/* The pulse on NRST is over. If the pin is high at once, no edge comes. */
static void release_due(nh_part *p, chip *c, int n) {
    (void)n;
    pad_refresh(p, c, NRST);
    if (c->raw[NRST >> 4] >> (NRST & 15) & 1)
        wait_time(c, WAIT_START, c->now + RESET_DELAY);
}

static void nrst_edge(nh_part *p, chip *c, bool high) {
    if (c->due[WAIT_RELEASE] != NEVER)
        return;
    if (high && c->held)
        wait_time(c, WAIT_START, c->now + RESET_DELAY);
    else if (!high)
        ask_reset(p, c, RESET_PIN);
}

/* The end of a reset. RM 2.6: a high level at PB8 selects the boot loader in the system memory, and so
 * does an empty flash. */
static void start_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (!nh_firmware_of(p))
        return;
#ifdef BOOT0
    if (nh_level(p, c->pin_of[BOOT0])) {
        nh_fault(p, "PB8 (BOOT0) is high at the end of a reset: the chip starts its boot loader instead of the "
                    "firmware (RM 2.6)");
        return;
    }
#endif
    if (c->empty) {
        nh_fault(p, "the flash was empty when the supply came: the chip starts its boot loader instead of the "
                    "firmware until the supply comes anew (RM 2.5.4)");
        return;
    }
    c->held = false;
    if (c->powered)
        nh_cortex_reset(p, &arm, c, 0);
    else
        nh_cortex_power(p, &arm, c, 0);
    c->powered = true;
    supply_current(p, c);
}

/* -------------------------------------------------------- the current drawn */

/* Typical at 25 °C with all peripherals off, in A and A/MHz: held in reset, asleep and awake, each in
 * range 1 and range 2, and more while the flash is written or erased. Both follow a line. */
typedef struct consumption {
    double held, asleep[2][2], awake[2][2], writes;
} consumption;
#ifdef CHIP_IS_G0
/* DS12992 tables 26 (reduced code), 27 and 44. The first has one frequency for each range, and nothing
 * has a number for the reset: both begin where the sleeping core does, an assumption. */
static const consumption draws = {
    0.2e-3, {{0.2e-3, 0.0175e-3}, {0.1e-3, 0.0125e-3}}, {{0.2e-3, 0.0813e-3}, {0.1e-3, 0.094e-3}}, 3e-3};
#else
/* DS tables 21, 27 and 46 */
static const consumption draws = {
    0.24e-3, {{0.22e-3, 0.0394e-3}, {0.13e-3, 0.035e-3}}, {{0.24e-3, 0.139e-3}, {0.15e-3, 0.118e-3}}, 3.5e-3};
#endif

static void supply_current(nh_part *p, chip *c) {
    const double *line = (c->core.sleeping ? draws.asleep : draws.awake)[c->pwr.range2];
    double amps = c->held ? draws.held : line[0] + line[1] * hclk(c) / 1e6;
#ifndef CHIP_IS_G0
    if (!c->pwr.range2 && !(c->pwr.cr5 & BIT(8)) && !c->held)
        amps *= 1.07; /* 1.28 V instead of 1.2 V */
#endif
    if (c->flash.busy > c->now)
        amps += draws.writes;
    if (amps == c->amps)
        return;
    c->amps = amps;
    nh_load(p, PIN_VDD, amps);
}

/* --------------------------------------------------------- registers of PWR */

static void voltage_due(nh_part *p, chip *c, int n) {
    (void)n;
    c->pwr.changing = false;
    c->pwr.range2 = (c->pwr.cr1 >> 9 & 3) == 2;
    clocks_update(p, c);
}

static uint32_t pwr_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    stays(p, c, NEVER);
    if (word == PWR_CR1)
        value = c->pwr.cr1;
    else if (word == PWR_CR2 || word == PWR_CR4 || word == PWR_SR1 || word == PWR_SCR)
        value = 0;
    else if (word == PWR_CR3)
        value = c->pwr.cr3;
    else if (word == PWR_SR2)
        value = BIT(7) | BIT(8) | (c->pwr.changing ? VOSF : 0); /* the flash and the low-power regulator are ready */
    else if (word == PWR_CR5 && HAS_BOOST)
        value = c->pwr.cr5;
    else if (word < PWR_PUCRA || word >= PWR_PULLS_END)
        no_register(p, "PWR", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void pwr_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u, was = pwr_read(p, c, n, word, 4);
    value = merged(was, value, reg & 3, bytes);
    if (word == PWR_CR1) {
        uint32_t scale = value >> 9 & 3;
        if (scale != 1 && scale != 2) {
            nh_fault(p, "VOS in PWR_CR1 is set to the reserved value %u (" CITE("6.4.1", "4.4.1") ")", (unsigned)scale);
            return;
        }
        if (value & BIT(14))
            refuse(p, "the low-power run mode (LPR in PWR_CR1)");
        c->pwr.cr1 = value & 0x707;
        if (scale != (was >> 9 & 3)) {
            c->pwr.changing = true;
            if (scale == 2)
                c->pwr.range2 = true;
            wait_time(c, WAIT_VOLTAGE, c->now + VOLTAGE_DELAY);
            clocks_update(p, c);
        }
    } else if (word == PWR_CR5 && HAS_BOOST) {
        c->pwr.cr5 = c->pwr_cr5 = value & BIT(8);
        clocks_update(p, c);
    } else if (word == PWR_CR3) {
        if (value & BIT(10))
            refuse(p, "the pulls of PWR_PUCRx and PWR_PDCRx (APC in PWR_CR3)");
        c->pwr.cr3 = value & 0xe000;
#ifndef CHIP_IS_G0
        dead_battery(p, c);
#endif
    } else if (word == PWR_CR2) {
        if (value)
            refuse(p, "the voltage detectors (PWR_CR2)");
    } else if (word == PWR_CR4) {
        if (value)
            refuse(p, "waking up from Standby by a pin (PWR_CR4)");
    } else if (word == PWR_SR1 || word == PWR_SR2) {
        nh_fault(p, "PWR_SR1 and PWR_SR2 can only be read (" CITE("6.4.5", "4.4.5") ")");
    } else if (word >= PWR_PUCRA && word < PWR_PULLS_END) {
        if (value)
            refuse(p, "the pulls of PWR_PUCRx and PWR_PDCRx");
    } else if (word != PWR_SCR) {
        no_register(p, "PWR", reg);
    }
}

static const block_kind pwr_kind = {.read = pwr_read, .write = pwr_write};

/* ------------------------------------------------- what the factory wrote */

#define FACTORY_VDDA 3.0 /* DS tables 5 and 6 */

static uint32_t factory_word(nh_part *p, uint32_t addr) {
    double step = FACTORY_VDDA / 4095;
    switch (addr) {
    case 0x1fff7590: /* RM 48.1: the unique number; that of a chain differs from device to device */
        return 0x00300020u + (uint32_t)nh_node(p);
    case 0x1fff7594:
        return 0x5642500b;
    case 0x1fff7598:
        return 0x20363253;
    case 0x1fff75e0: /* RM 48.2, in KiB */
        return 0xffff0000u | FLASH_KIB;
    case 0x1fff75a8: /* the sensor at 30 °C: 0.76 V, DS table 81; the reference */
        return (uint32_t)(0.76 / step + 0.5) | (uint32_t)(nh_stimulus(p, STIM_REFERENCE) / step + 0.5) << 16;
    case 0x1fff75c8: /* the sensor at 130 °C, 2.5 mV/K more */
        return (uint32_t)(1.01 / step + 0.5) << 16 | 0xffff;
    }
    return ~0u;
}

static uint32_t factory_read(nh_part *p, const chip *c, uint32_t addr, int bytes) {
    (void)c;
    if (addr < 0x1fff7000)
        refuse(p, "the boot loader in the system memory");
    return factory_word(p, addr & ~3u) >> 8 * (addr & 3) & lanes(bytes);
}
