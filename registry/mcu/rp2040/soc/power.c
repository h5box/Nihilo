/* power.c - the regulator of the core voltage (DS 2.10), what resets the chip and what each of these leaves alone
 * (DS 2.12 and 2.13), the start through the ROM (DS 2.8), and the current drawn (DS 5.7.2). */

/* ------------------------------------------------------------- regulator */

/* While it moves, and once it stands */
#define REGULATOR_STEP (5 * NH_US)
#define REGULATOR_REST (100 * NH_US)
/* DS table 192 and 2.10.4: how long it takes to rise, and its limit, both typical */
#define REGULATOR_RISES 275e-6
#define REGULATOR_AMPS 0.35
/* ESTIMATE: what it gives less by with each ampere. DS says that it holds its voltage within 3 % up to 100 mA. */
#define REGULATOR_OHMS 0.1
/* V, a change that is worth telling the circuit */
#define REGULATOR_CONTENT 1e-4
/* DS 2.12.2 and 2.12.3, typical: what the core needs to start, and where the detector finds it gone, table 195 */
#define CORE_UP 0.957
static double core_down(const chip *c) {
    return c->regulator.bod & 1 ? 0.473 + 0.043 * (c->regulator.bod >> 4 & 15) : 0;
}

/* VSEL, DS table 193 */
static double regulator_volts(const chip *c) {
    uint32_t vsel = c->regulator.ctrl >> 4 & 15;
    return vsel < 6 ? 0.80 : 0.85 + 0.05 * (vsel - 6);
}

static void core_supply(nh_part *p, chip *c, double volts);

static void regulator_due(nh_part *p, chip *c, int n) {
    (void)n;
    double step = (double)(c->now - c->regulator.looked) / NH_S, supply = nh_volts(p, PIN_VREG_VIN);
    double node = nh_volts(p, PIN_VREG_VOUT), wanted = regulator_volts(c), was = c->regulator.volts;
    bool on = (c->regulator.ctrl & 3) == 1;
    c->regulator.looked = c->now;
    wanted = !on ? 0 : wanted < supply ? wanted : supply;
    double most = was + 1.1 * step / REGULATOR_RISES, limit = node + REGULATOR_AMPS * REGULATOR_OHMS;
    double volts = wanted < most ? wanted : most;
    volts = volts < limit ? volts : limit;
    double amps = (was - node) / REGULATOR_OHMS;
    if (fabs(volts - was) > REGULATOR_CONTENT || !on) {
        c->regulator.volts = volts;
        nh_tune(p, ELEM_LDO_VOLTS, volts);
        nh_tune(p, ELEM_LDO_OHMS, on ? REGULATOR_OHMS : 1e6); /* without HIZ its output is pulled to 0 */
        if ((c->regulator.ctrl & 3) == 0)
            nh_tune(p, ELEM_LDO_OHMS, REGULATOR_OHMS);
    }
    nh_tune(p, ELEM_LDO_IN_AMPS, on && supply > 1 && amps > 0 ? amps : 0);
    /* DS 2.10.3 */
    c->regulator.good = on && node > regulator_volts(c) * (c->regulator.good ? 0.87 : 0.9);
    core_supply(p, c, nh_volts(p, PIN_DVDD_23));
    wait_time(c, WAIT_REGULATOR, c->now + (c->regulator.volts == wanted ? REGULATOR_REST : REGULATOR_STEP));
}

/* --------------------------------------------------------- the current drawn */

/* From DVDD. A real chip was measured at the plug of its board (examples/truth/records/rp2040-current-silicon-b2.txt),
 * without its light and with one core in the ROM: at rest it took 20.10 mA more at 125 MHz than at 12 MHz, and a core
 * that works 3.0 mA more at 125 MHz than one that rests, the mean over idling, products, RAM and flash. ESTIMATE: 0.18
 * mA at 0 Hz as in DORMANT, DS table 658; the other 0.7 mA of the board belong to its regulator and its light. With two
 * working cores that makes the 28.4 mA of DS figure 173 at 125 MHz. What DMA, PIO and the other units take is left out.
 */
static void supply_current(nh_part *p, chip *c) {
    static const double STILL = 0.18e-3, AT_REST = 20.10e-3 / 113e6, WORKING = 3.0e-3 / 125e6;
    double hertz = hertz_of(c->clk.period[CLK_SYS]);
    double amps = STILL + hertz * (AT_REST + (c->core.sleeping || c->held ? 0 : WORKING));
    if (!c->supplied || !c->run)
        amps = STILL;
    if (amps == c->amps)
        return;
    c->amps = amps;
    nh_load(p, PIN_DVDD_23, amps);
}

/* DS table 658. What the ADC takes DS does not say; that of the RP2350 is an ESTIMATE for it. */
static void quiet_current(nh_part *p, const chip *c) {
    nh_load(p, PIN_IOVDD_1, 1.2e-3);
    nh_load(p, PIN_USB_VDD, c->usb.attached ? 1.4e-3 : 0.2e-3);
    nh_load(p, PIN_ADC_AVDD, c->adc.cs & CS_EN ? 142e-6 : 1e-6);
}

/* ---------------------------------------------------------------- resets */

/* From the end of a reset to the first instruction of the program: DS 2.8.1 gives a start from flash no time. By its
 * source the ROM waits 400 cycles for the pull-up of the select line, sends the flash what ends its XIP, and reads
 * 256 bytes, which its comment says takes 4 ms with this clock. */
#define ROM_TIME (6 * NH_MS)

static void core_waits(nh_part *p, chip *c) {
    c->held = true;
    c->core.cpu.asleep = 1;
    wait_time(c, WAIT_START, c->supplied && c->run ? c->now + ROM_TIME : NH_NEVER);
    supply_current(p, c);
}

/* The ROM has nothing to start, or was asked to: it shows a drive to the computer at USB. */
static void waits_for_program(nh_part *p, chip *c) {
    nh_note(p,
            "the ROM waits for a program as the USB drive RPI-RP2, which is not modelled: nothing more happens here");
    c->held = true;
    c->core.cpu.asleep = 1;
    supply_current(p, c);
}

static void chip_reset(nh_part *p, chip *c) {
    nh_core_reset(p);
    flash_breaks(p, c, c->cause & HAD_POR);
    uint32_t cause = c->cause, spares = cause & (HAD_POR | HAD_RUN) ? 0 : ~c->psm_wdsel;
    nh_time regulator = c->due[WAIT_REGULATOR], crystal_ = c->due[WAIT_XOSC];
    /* What a watchdog does it does not do to itself: examples/truth/records/rp2040-dog-silicon-b2.txt */
    uint32_t wdsel = cause & HAD_WATCHDOG ? c->psm_wdsel : 0, pauses = c->dog.ctrl & 7u << 24;
    memset((char *)c + offsetof(chip, due), 0, sizeof *c - offsetof(chip, due));
    for (int i = 0; i < WAITS; i++)
        c->due[i] = NEVER;
    c->due[WAIT_REGULATOR] = regulator;
    c->replan = true;
    c->cause = 0;
    if (cause & (HAD_POR | HAD_RUN)) { /* DS 2.12.2 and 4.7.4 */
        memset(&c->kept, 0, sizeof c->kept);
        c->reason = cause;
        c->regulator.ctrl = 0xb1;
        c->regulator.bod = 0x91;
    }
    if (cause & HAD_POR) {
        memset(&c->memory, 0, sizeof c->memory);
        c->loaded = false;
    }
    pads_unlatch(p, c);
    if (!(spares & 1))
        rosc_power(c);
    if (!(spares >> 1 & 1))
        xosc_power(c);
    else if (xosc_on(c) && !c->xosc.stable)
        c->due[WAIT_XOSC] = crystal_;
    for (int irq = 0; irq < IRQS; irq++) /* the blocks ask for nothing any more */
        irq_line(p, c, irq, false);
    c->held_blocks = ALL_RESETS;
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->reset)
            blocks[n].kind->reset(p, c, blocks[n].n);
    if (cause & HAD_WATCHDOG) {
        c->psm_wdsel = wdsel;
        c->dog.ctrl = pauses;
    }
    clocks_update(p, c);
    xip_starts(p, c);
    core_waits(p, c);
}

/* DS 2.12: the core voltage has come or gone. */
static void core_supply(nh_part *p, chip *c, double volts) {
    c->core_volts = volts;
    if (volts < (c->supplied ? core_down(c) : CORE_UP)) {
        if (!c->supplied)
            return;
        nh_note(p, "DVDD has fallen to %.2f V: the brown-out detector resets the chip", volts);
        c->supplied = false;
        ask_reset(c, HAD_POR);
    } else if (!c->supplied) {
        c->supplied = true;
        core_waits(p, c);
    }
}

static void run_edge(nh_part *p, chip *c, bool high) {
    c->run = high;
    if (high)
        core_waits(p, c);
    else
        ask_reset(c, HAD_RUN);
}

static void power_up(nh_part *p, chip *c) {
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
    pads_find(p, c);
    memset(c->drive, NH_Z, sizeof c->drive);
    memset(c->pull, NH_Z, sizeof c->pull);
    c->run = nh_level(p, PIN_RUN);
    c->regulator.looked = c->now;
    c->cause = HAD_POR;
    chip_reset(p, c);
    quiet_current(p, c);
    regulator_due(p, c, 0);
}

/* DS 4.7.4: what a watchdog resets is chosen by PSM_WDSEL and RESETS_WDSEL. */
static void watchdog_bites(nh_part *p, chip *c, uint32_t reason) {
    c->kept.reason = reason;
    if (c->psm_wdsel) {
        /* The SDK's choice, everything but the two oscillators, and all of it are looked after. */
        uint32_t spared = PSM_ALL & ~c->psm_wdsel;
        if (spared & ~3u)
            refuse(p, "a watchdog that spares more than ROSC and XOSC (PSM_WDSEL)");
        c->core.cpu.bitten = reason == REASON_TIMER;
        ask_reset(c, HAD_WATCHDOG);
    } else if (c->resets_wdsel) {
        uint32_t held = c->held_blocks;
        blocks_hold(p, c, held | c->resets_wdsel);
        blocks_hold(p, c, held);
    } else {
        nh_fault(p, "the watchdog bites, but neither PSM_WDSEL nor RESETS_WDSEL says what it resets (DS 4.7.4)");
    }
}

/* ----------------------------------------------------------------- start */

/* The core executes the first instruction of a program. */
static void begins(nh_part *p, chip *c, uint32_t stack, uint32_t at) {
    c->start[0] = stack;
    c->start[1] = at | 1;
    nh_cortex_chip arm = rp2040_arm;
    if (c->powered)
        nh_cortex_reset(p, &arm, c, 0);
    else
        nh_cortex_power(p, &arm, c, 0);
    c->held = false;
    c->powered = true;
    supply_current(p, c);
}

/* DS 2.8.1.3.1: CRC-32 with the polynomial 0x04c11db7, bit 7 of each byte first, from ~0 on, and nothing done to it
 * at the end */
static uint32_t boot_sum(const uint8_t *from, uint32_t bytes) {
    uint32_t sum = ~0u;
    for (uint32_t i = 0; i < bytes; i++) {
        sum ^= (uint32_t)from[i] << 24;
        for (int k = 0; k < 8; k++)
            sum = sum << 1 ^ (sum >> 31 ? 0x04c11db7u : 0);
    }
    return sum;
}

#define WATCHDOG_BOOT 0xb007c0d3u /* DS 2.8.1.1 */
enum { BOOT_BYTES = 256 };        /* of the second stage, and its place at the end of the RAM: DS 2.8.1.3 */

static void start_due(nh_part *p, chip *c, int n) {
    (void)n;
    const nh_firmware *f = nh_firmware_of(p);
    if (!f)
        return;
    if (c->to_drive) {
        c->to_drive = false;
        waits_for_program(p, c);
        return;
    }
    /* bootrom_rt0.S: all of this the ROM does before it looks for a program. */
    blocks_hold(p, c, c->held_blocks & ~BIT(R_PADS_BANK0));
    for (uint32_t pad = 26; pad < 30; pad++)
        bus_write(p, c, 0x4001f004 + 4 * pad, BIT(6), 4);
    /* DS 2.8.1.1, for a reset that was none of the supply: whoever has written these says where it goes on. */
    uint32_t *upper = &c->kept.scratch[4];
    if (upper[0] == WATCHDOG_BOOT && upper[1] == (upper[3] ^ (0u - WATCHDOG_BOOT))) {
        upper[0] = 0;
        begins(p, c, upper[2], upper[3] & ~1u);
        return;
    }
    if (f->loaded_size) {
        /* A program for the RAM, which somebody has copied to the drive that the ROM shows: when all of it has come
         * the ROM starts it with the help of the watchdog (DS 2.8.4.2 and 2.8.1.1). It is not in the flash, so it
         * does not come back. */
        if (c->loaded) {
            nh_note(p,
                    "the program that was loaded into the RAM is over with this reset: the chip would now start what "
                    "its flash holds, and nothing of that is known");
            return;
        }
        c->loaded = true;
        memcpy(c->ram + (f->loaded_base - RAM_BASE), f->loaded, f->loaded_size);
        c->kept.reason = REASON_TIMER;
        c->psm_wdsel = PSM_WITHOUT_OSCILLATORS; /* so a real one says after that start, */
        c->dog.ctrl = 0;                        /* and that nothing makes the watchdog pause */
        c->kept.scratch[5] = (f->loaded_base | 1) ^ (0u - WATCHDOG_BOOT);
        c->kept.scratch[6] = RAM_BASE + RAM_BYTES;
        c->kept.scratch[7] = f->loaded_base | 1;
        begins(p, c, RAM_BASE + RAM_BYTES, f->loaded_base);
        return;
    }
    uint8_t *stage = c->ram + RAM_BYTES - BOOT_BYTES;
    uint32_t sum;
    memcpy(stage, f->flash, BOOT_BYTES);
    memcpy(&sum, stage + BOOT_BYTES - 4, 4);
    if (sum != boot_sum(stage, BOOT_BYTES - 4)) {
        nh_fault(p,
                 "the ROM finds no second stage at the beginning of the flash: the last four of its 256 bytes are "
                 "0x%08x, and 0x%08x is the checksum of the others (DS 2.8.1.3.1)",
                 (unsigned)sum, (unsigned)boot_sum(stage, BOOT_BYTES - 4));
        waits_for_program(p, c);
        return;
    }
    blocks_hold(p, c, c->held_blocks & ~(BIT(R_IO_QSPI) | BIT(R_PADS_QSPI) | BIT(R_TIMER)));
    connects(p, c);
    exit_xip(p, c);
    xip_flush(p, c);
    begins(p, c, RAM_BASE + RAM_BYTES - BOOT_BYTES, RAM_BASE + RAM_BYTES - BOOT_BYTES);
    c->core.cpu.x[14] = 0; /* so the second stage knows that it is not a function of a program */
}

/* ------------------------------------------- registers of VREG_AND_CHIP_RESET */

enum { VREG = 0, BOD = 4, CHIP_RESET = 8 };

static uint32_t vreg_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    switch (reg) {
    case VREG:
        return c->regulator.ctrl | (c->regulator.good ? BIT(12) : 0);
    case BOD:
        return c->regulator.bod;
    case CHIP_RESET:
        return c->reason;
    }
    return no_register(p, "VREG_AND_CHIP_RESET", reg);
}

static void vreg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    value = put(vreg_read(p, c, n, reg), value, how);
    if (reg == VREG) {
        c->regulator.ctrl = value & 0xf3;
        if ((value >> 4 & 15) > 12)
            nh_fault(p, "the core gets more than the 1.16 V that DVDD may have (VSEL in VREG, DS table 624)");
        wait_time(c, WAIT_REGULATOR, c->now + REGULATOR_STEP);
        clocks_update(p, c);
    } else if (reg == BOD) {
        c->regulator.bod = value & 0xf1;
    }
}

static const block_kind vreg_kind = {.read = vreg_read, .write = vreg_write};

/* ------------------------------------------------------- SYSINFO, SYSCFG */

static uint32_t sysinfo_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case 0x00:
        return 0x20002927; /* stepping B2, DS 2.20.2 */
    case 0x04:
        return BIT(1); /* a chip, not an FPGA */
    }
    if (reg == 0x40)
        refuse(p, "SYSINFO_GITREF_RP2040");
    else
        no_register(p, "SYSINFO", reg);
    return 0;
}

static void sysinfo_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)value, (void)how;
    sysinfo_read(p, c, n, reg);
}

static const block_kind sysinfo_kind = {.read = sysinfo_read, .write = sysinfo_write};

static void syscfg_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    memset(&c->syscfg, 0, sizeof c->syscfg);
    c->syscfg.config = 0x10000000;
    c->syscfg.debug = 6;
}

static uint32_t syscfg_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    const uint32_t registers[] = {c->syscfg.nmi[0],
                                  c->syscfg.nmi[1],
                                  c->syscfg.config,
                                  c->syscfg.bypass[0],
                                  c->syscfg.bypass[1],
                                  c->syscfg.debug,
                                  0};
    if (reg < sizeof registers)
        return registers[reg / 4];
    return no_register(p, "SYSCFG", reg);
}

static void syscfg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    value = put(syscfg_read(p, c, n, reg), value, how);
    if (reg <= 0x04 && value)
        refuse(p, "an interrupt as NMI (SYSCFG_PROC0_NMI_MASK)");
    else if (reg == 0x0c || reg == 0x10) /* two cycles less of delay, which is left out here in any case */
        c->syscfg.bypass[reg == 0x10] = value;
    else if (reg == 0x14)
        c->syscfg.debug = value & 0xff;
    else if (reg == 0x18 && value)
        refuse(p, "switching memories off (SYSCFG_MEMPOWERDOWN)");
}

static const block_kind syscfg_kind = {.read = syscfg_read, .write = syscfg_write, .reset = syscfg_reset};
