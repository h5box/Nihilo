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
#define PLS 0xeu /* PWR_CR2 */
#define PVDE BIT(0)
#define PVDO BIT(11) /* PWR_SR2 */
#define PVDL BIT(2)  /* SYSCFG_CFGR2 */
#define APC BIT(10)  /* PWR_CR3 */
#define VBE BIT(8)   /* PWR_CR4 */
#define PWR_PULLS_END (CHIP_PORTS * 8 + PWR_PUCRA)
#define VOSF BIT(10)
#ifdef CHIP_IS_G0
#define FPD_STOP BIT(3) /* in PWR_CR1 */
#else
#define FPD_STOP 0u
#endif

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
    /* RM 7.1.3: LSE and RTC go on, unless the supply was away. */
    uint32_t bdcr = cause & RESET_BOR ? 0 : c->rcc.bdcr;
    uint64_t crystal_due = c->due[WAIT_LSE];
    nh_core_reset(p);
    memset((char *)c + offsetof(chip, due), 0, sizeof *c - offsetof(chip, due));
    for (int i = 0; i < WAITS; i++)
        c->due[i] = NEVER;
    /* Who asked for an interrupt has just been forgotten in c->shares, so nobody else would take it back. */
    for (int irq = 0; irq < IRQS; irq++)
        irq_line(p, c, irq, false);
    c->replan = true;
    c->reset_wanted = 0;
    c->core.cpu.bitten = (cause & (RESET_IWDG | RESET_WWDG)) != 0;
    c->reset_flags |= cause | RESET_PIN;
    c->held = true;
    c->core.cpu.asleep = 1;
    c->pwr.cr1 = 1 << 9;
    if (cause & RESET_BOR)
        c->pwr_cr5 = BIT(8), memset(c->debug, 0, sizeof c->debug);
    c->pwr.cr5 = c->pwr_cr5;
    if (cause != RESET_PIN)
        wait_time(c, WAIT_RELEASE, c->now + (cause & RESET_BOR ? POWER_ON_DELAY : RESET_PULSE));
    c->rcc.bdcr = bdcr;
    if (cause & RESET_BOR)
        rtc_clear(p, c);
    else
        c->due[WAIT_LSE] = crystal_due;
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
    c->loaded = false;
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
    const nh_firmware *f = nh_firmware_of(p);
    nh_cortex_chip from = arm;
    if (f->loaded_size) {
        if (c->loaded) {
            nh_note(p, "the program that was loaded into the RAM is over with this reset: the chip starts what is in "
                       "its flash, which nobody has told");
            return;
        }
        /* A debugger has stopped the core at the end of the reset, put the program there and let it go, with the
         * stack, the first address and VTOR as the vectors of the program say: `ram-program` of the package. The
         * milliseconds that it takes for that are left out. */
        memcpy(c->ram + (f->loaded_base - RAM_BASE), f->loaded, f->loaded_size);
        from.vectors = f->loaded_base;
        c->loaded = true;
    }
    c->held = false;
    if (c->powered)
        nh_cortex_reset(p, &from, c, 0);
    else
        nh_cortex_power(p, &from, c, 0);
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

/* DS tables 30 and 29 of the STM32G431, 31 and 30 of the STM32G474, 28 and 29 of the STM32G031, at 25 °C and 3 V: in
 * Stop 0 and Stop 1. An STM32G0 may switch its flash off there (FPD_STOP), which its table gives for Stop 1 alone:
 * the difference is taken for both. RTC and LSI add half a microampere. */
static double stop_current(const chip *c) {
    bool low = c->pwr.cr1 & 7;
#ifdef CHIP_IS_G0
    double amps = low ? 7.5e-6 : 97e-6 + 4.2e-6;
    if (c->pwr.cr1 & FPD_STOP)
        amps -= 4.2e-6;
#elif defined CHIP_IS_BIG
    double amps = low ? 80.5e-6 : 190e-6;
#else
    double amps = low ? 59e-6 : 155e-6;
#endif
    return amps + (c->rtc.period ? 0.5e-6 : 0);
}

static void supply_current(nh_part *p, chip *c) {
    const double *line = (c->core.sleeping ? draws.asleep : draws.awake)[c->pwr.range2];
    double amps = c->held ? draws.held : c->stopped ? stop_current(c) : line[0] + line[1] * hclk(c) / 1e6;
#ifndef CHIP_IS_G0
    if (!c->pwr.range2 && !(c->pwr.cr5 & BIT(8)) && !c->held && !c->stopped)
        amps *= 1.07; /* 1.28 V instead of 1.2 V */
#endif
    if (c->flash.busy > c->now)
        amps += draws.writes;
    if (amps == c->amps)
        return;
    c->amps = amps;
    nh_load(p, PIN_VDD, amps);
}

/* ------------------------------------------------------------- Stop modes */

/* DS table 35 of the STM32G431 and 36 of the STM32G474, 34 of the STM32G031: until the first instruction from the
 * flash, with HSI16 */
static nh_time stop_wakes(const chip *c) {
    bool low = c->pwr.cr1 & 7;
#ifdef CHIP_IS_G0
    if (c->pwr.cr1 & FPD_STOP)
        return low ? 9000 * NH_NS : 5600 * NH_NS;
    return low ? 5000 * NH_NS : 2000 * NH_NS;
#else
    if (c->pwr.range2)
        return low ? 21900 * NH_NS : 18400 * NH_NS;
    return low ? 9500 * NH_NS : 5800 * NH_NS;
#endif
}

/* RM 6.3.6 and 6.3.7: all clocks but LSI and LSE stand still. */
static void stop(nh_part *p, chip *c) {
    if ((c->pwr.cr1 & 7) > 1) {
        refuse(p, "a Standby or Shutdown mode (LPMS in PWR_CR1)");
        return;
    }
    if (exti_pending(c)) {
        nh_fault(p, "a line of EXTI is pending, so the chip does not enter the Stop mode and goes on (" CITE(
                        "6.3.6", "4.3.6") ")");
        nh_cortex_wakes(p, &arm, c);
        return;
    }
    if (c->flash.busy > c->now)
        refuse(p, "a Stop mode while the flash is written");
#ifndef CHIP_IS_G0
    if (usb_powered(c))
        refuse(p, "USB in a Stop mode");
    if (c->lptim.runs && (c->rcc.ccipr >> 18 & 1)) /* LSI or LSE */
        refuse(p, "LPTIM1 that counts in a Stop mode");
#endif
    c->stopped = true;
    c->stopped_at = rtc_count(c);
    oscillator_switch(p, c, O_PLL, false); /* RM 7.4.1 */
    oscillator_switch(p, c, O_HSE, false);
    oscillator_switch(p, c, O_HSI, false);
    pads_refresh(p, c);
    blocks_open(p, c);
    clocks_update(p, c);
}

/* It starts with HSI16 (RM 7.4.3). */
static nh_time go_on(nh_part *p, chip *c) {
    c->stopped = false;
    c->rcc.cr |= HSION | HSIRDY;
    c->rcc.cfgr = (c->rcc.cfgr & ~(SW | SW << SWS_AT)) | (CFGR_RESET & (SW | SW << SWS_AT));
    clocks_update(p, c);
    blocks_open(p, c);
    rtc_woken(c, c->stopped_at);
    return stop_wakes(c);
}

/* ------------------------------------------------ the detector of the supply */

#ifndef CHIP_IS_G0
/* RM 6.2.2, thresholds of DS table 19: VDD falling and rising, by PLS; the last compares a pin with VREFINT, for which
 * no document has a hysteresis. PVDO is high while VDD is too low, and is line 16 of EXTI. Nothing calls the model when
 * a voltage moves, so it looks every 10 us, and whenever the firmware asks; how long the detector itself takes no
 * document says. */
#define DETECTOR_LOOKS (10 * NH_US)
enum { EXTI_PVD = 16, PVD_BY_PIN = 7 };

/* DS table 12: PVD_IN */
static int detector_pin(const chip *c) {
#ifdef CHIP_IS_BIG
    return c->pin_of[PA10];
#else
    return c->pin_of[PB7];
#endif
}

static void detector_looks(nh_part *p, chip *c) {
    static const double falls[] = {2.05, 2.20, 2.36, 2.52, 2.64, 2.81, 2.90};
    static const double rises[] = {2.15, 2.31, 2.46, 2.61, 2.74, 2.91, 2.98};
    bool on = c->pwr.cr2 & PVDE, low = false;
    int level = (c->pwr.cr2 & PLS) >> 1;
    wait_time(c, WAIT_PVD, on ? c->now + DETECTOR_LOOKS : NEVER);
    if (on && level == PVD_BY_PIN)
        low = nh_volts(p, detector_pin(c)) < nh_stimulus(p, STIM_REFERENCE);
    else if (on)
        low = nh_volts(p, PIN_VDD) < (c->pwr.low ? rises : falls)[level];
    if (low == c->pwr.low)
        return;
    c->pwr.low = low;
    if (on)
        exti_edge(p, c, EXTI_PVD, low);
    timers_see_supply(p, c);
}

static void detector_due(nh_part *p, chip *c, int n) {
    (void)n;
    detector_looks(p, c);
}
#endif

/* It holds the outputs of the timers off, once SYSCFG has connected it: RM table 271. */
static bool system_break(const chip *c) {
    return (c->syscfg.cfgr2 & PVDL) && c->pwr.low;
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
#ifndef CHIP_IS_G0
    if (word == PWR_SR2 && (c->pwr.cr2 & PVDE))
        detector_looks(p, c);
    else
#endif
        stays(p, c, NEVER);
    if (word == PWR_CR1)
        value = c->pwr.cr1;
    else if (word == PWR_SR1 || word == PWR_SCR)
        value = 0;
    else if (word == PWR_CR2)
        value = c->pwr.cr2;
    else if (word == PWR_CR3)
        value = c->pwr.cr3;
    else if (word == PWR_CR4)
        value = c->pwr.cr4;
    else if (word == PWR_SR2)
        value = BIT(7) | BIT(8) | (c->pwr.changing ? VOSF : 0) |
                (c->pwr.low ? PVDO : 0); /* the flash and the low-power regulator are ready */
    else if (word == PWR_CR5 && HAS_BOOST)
        value = c->pwr.cr5;
    else if (word >= PWR_PUCRA && word < PWR_PULLS_END)
        value = c->pwr.pulls[(word - PWR_PUCRA) / 4];
    else
        no_register(p, "PWR", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void pulls_applied(nh_part *p, const chip *c) {
    bool any = false;
    for (size_t i = 0; i < sizeof c->pwr.pulls / sizeof *c->pwr.pulls; i++)
        any |= c->pwr.pulls[i] != 0;
    if (any && c->pwr.cr3 & APC)
        refuse(p, "the pulls of PWR_PUCRx and PWR_PDCRx (APC in PWR_CR3)");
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
        c->pwr.cr1 = value & (0x707 | FPD_STOP);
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
        c->pwr.cr3 = value & (0xe11f | APC); /* EWUPx and RRS matter in Standby only */
#ifndef CHIP_IS_G0
        dead_battery(p, c);
#endif
        pulls_applied(p, c);
    } else if (word == PWR_CR2) {
#ifdef CHIP_IS_G0
        if (value & ~PLS)
            refuse(p, "the voltage detectors (PWR_CR2)");
        c->pwr.cr2 = value & PLS; /* the threshold of a detector that is off */
#else
        if (value & (BIT(6) | BIT(7)))
            refuse(p, "the detectors of VDDA (PVM1 and PVM2, PVMEx in PWR_CR2)");
        value &= PLS | PVDE;
        if (value != was && (c->syscfg.cfgr2 & PVDL)) {
            nh_fault(p, "PVDL in SYSCFG_CFGR2 has locked the detector of the supply in PWR_CR2 (RM 10.2.8)");
            return;
        }
        c->pwr.cr2 = value;
        detector_looks(p, c);
#endif
    } else if (word == PWR_CR4) {
        if (value & VBE)
            refuse(p, "charging the battery at VBAT (VBE in PWR_CR4)");
        c->pwr.cr4 = value & 0x23f; /* the edges that end Standby, which is refused itself */
    } else if (word == PWR_SR1 || word == PWR_SR2) {
        nh_fault(p, "PWR_SR1 and PWR_SR2 can only be read (" CITE("6.4.5", "4.4.5") ")");
    } else if (word >= PWR_PUCRA && word < PWR_PULLS_END) {
        c->pwr.pulls[(word - PWR_PUCRA) / 4] = value & 0xffff; /* nothing before APC in PWR_CR3 */
        pulls_applied(p, c);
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
