/* power.c - resets (RM 7.1), the supply and its registers (PWR, RM chapter 5), the current drawn, and
 * the words written in the factory (RM chapter 39, DS tables 70 and 73). */

enum { PWR_CR = 0x00, PWR_CSR = 0x04 };
#define LPDS BIT(0)
#define PDDS BIT(1)
#define FPDS BIT(9)
#define DBP BIT(8)
#define VOS BIT(14) /* and VOSRDY in PWR_CSR */
#define BRE BIT(9)
#define BRR BIT(3)

#define POWER_ON_DELAY (1500 * NH_US) /* DS table 19, TRSTTEMPO */
#define RESET_PULSE (20 * NH_US)      /* RM 7.1.2 */
/* From the end of a reset to the first instruction, and until another voltage of the regulator is ready.
 * Nothing at hand has numbers for them; estimates. The one for the backup SRAM is taken to be as quick. */
#define RESET_DELAY (10 * NH_US)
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
    uint32_t bdcr = cause & RESET_POWER ? 0 : c->rcc.bdcr; /* RM 7.1.3: RTC goes on, unless the supply was away. */
    nh_time slow_crystal = c->due[WAIT_LSE];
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
    c->pwr.cr = VOS;
    if (cause != RESET_PIN) {
        nh_drive(p, PIN_NRST, NH_LOW);
        wait_time(c, WAIT_RELEASE, c->now + (cause & RESET_POWER ? POWER_ON_DELAY : RESET_PULSE));
    }
    c->rcc.bdcr = bdcr;
    if (oscillator_wanted(c, O_LSE)) /* also while it starts */
        wait_time(c, WAIT_LSE, slow_crystal);
    if (cause & RESET_POWER) {
        rtc_clear(p, c);
        c->regulates = false;
    }
    rcc_reset(p, c, 0);
    blocks_open(p, c);
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->reset && n != B_RCC)
            blocks[n].kind->reset(p, c, blocks[n].n);
    clocks_update(p, c);
}

static void power_up(nh_part *p, chip *c) {
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
    for (uint32_t i = 0; i < CCM_BYTES; i++)
        c->ccm[i] = (uint8_t)rubbish(RAM_BYTES + i);
    for (uint32_t i = 0; i < BACKUP_BYTES; i++)
        c->backup[i] = (uint8_t)rubbish(RAM_BYTES + CCM_BYTES + i);
    pads_find(p, c);
    nh_pull(p, PIN_NRST, NH_HIGH);
    c->nrst = nh_level(p, PIN_NRST);
    chip_reset(p, c, RESET_POWER | RESET_BOR);
}

/* The pulse on NRST is over. If the pin is high at once, no edge comes. */
static void release_due(nh_part *p, chip *c, int n) {
    (void)n;
    nh_drive(p, PIN_NRST, NH_Z);
    if (c->nrst)
        wait_time(c, WAIT_START, c->now + RESET_DELAY);
}

static void nrst_edge(nh_part *p, chip *c, bool high) {
    c->nrst = high;
    if (c->due[WAIT_RELEASE] != NEVER)
        return;
    if (high && c->held)
        wait_time(c, WAIT_START, c->now + RESET_DELAY);
    else if (!high)
        ask_reset(p, c, RESET_PIN);
}

/* The end of a reset. RM 2.4: a high level at BOOT0 selects another memory than the flash. */
static void start_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (!nh_firmware_of(p))
        return;
    if (nh_level(p, PIN_BOOT0)) {
        nh_fault(p, "BOOT0 is high at the end of a reset: the chip starts its boot loader instead of the "
                    "firmware (RM 2.4)");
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

/* DS table 23: in the Stop mode, by LPDS and FPDS, at 25 °C. LSI and RTC add nothing to its two digits. */
static double stop_current(const chip *c) {
    static const double amps[2][2] = {{0.45e-3, 0.40e-3}, {0.31e-3, 0.28e-3}};
    return amps[!!(c->pwr.cr & LPDS)][!!(c->pwr.cr & FPDS)];
}

/* DS tables 20 and 22: megahertz, and milliamperes while the core runs and while it sleeps, typical at
 * 25 °C with all peripherals off. Between two rows it is taken to follow a line. In reset the clock
 * is that of the internal oscillator, and the current of a core that sleeps is assumed. */
static void supply_current(nh_part *p, chip *c) {
    static const double rows[][3] = {{0, 2, 1},   {4, 2, 1},   {8, 3, 1},    {16, 5, 2},   {25, 6, 2},   {30, 8, 3},
                                     {60, 14, 5}, {90, 20, 7}, {120, 26, 8}, {144, 31, 9}, {168, 40, 12}};
    enum { ROWS = sizeof rows / sizeof *rows };
    double mega = hertz_of(c->rcc.hclk) / 1e6;
    int column = c->held || c->core.sleeping ? 2 : 1, i = 1;
    while (i < ROWS - 1 && mega > rows[i][0])
        i++;
    double part = (mega - rows[i - 1][0]) / (rows[i][0] - rows[i - 1][0]);
    double amps = (rows[i - 1][column] + part * (rows[i][column] - rows[i - 1][column])) * 1e-3;
    if (c->stopped)
        amps = stop_current(c);
    if (amps == c->amps)
        return;
    c->amps = amps;
    nh_load(p, PIN_VDD, amps);
}

/* --------------------------------------------------------------- Stop mode */

/* RM 5.3.4: all clocks but LSI and LSE stand still. */
static void stop(nh_part *p, chip *c) {
    if (c->pwr.cr & PDDS) {
        refuse(p, "the Standby mode (PDDS in PWR_CR)");
        return;
    }
    if (c->exti.pr) {
        nh_fault(p, "a line of EXTI is pending, so the chip does not enter the Stop mode and goes on (RM 5.3.4)");
        nh_cortex_wakes(p, &arm, c);
        return;
    }
    if (c->flash.busy > c->now)
        refuse(p, "a Stop mode while the flash is written");
    if (c->usb.attached)
        refuse(p, "USB in a Stop mode");
    c->stopped = true;
    c->stopped_at = rtc_count(c);
    oscillator_switch(p, c, O_PLL, false);
    oscillator_switch(p, c, O_HSE, false);
    oscillator_switch(p, c, O_HSI, false);
    pads_refresh(p, c);
    blocks_open(p, c);
    clocks_update(p, c);
}

/* It starts with HSI. DS table 29, until the first instruction, by LPDS and FPDS */
static nh_time go_on(nh_part *p, chip *c) {
    static const nh_time late[2][2] = {{13 * NH_US, 105 * NH_US}, {17 * NH_US, 110 * NH_US}};
    c->stopped = false;
    c->rcc.cr |= HSION | HSIRDY;
    c->rcc.cfgr &= ~(SW | SWS);
    clocks_update(p, c);
    blocks_open(p, c);
    rtc_woken(c, c->stopped_at);
    return late[!!(c->pwr.cr & LPDS)][!!(c->pwr.cr & FPDS)];
}

/* --------------------------------------------------------- registers of PWR */

static void voltage_due(nh_part *p, chip *c, int n) {
    (void)n;
    c->pwr.changing = false;
    c->pwr.scale2 = !(c->pwr.cr & VOS);
    clocks_update(p, c);
}

static uint32_t pwr_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    bool ready = c->now >= c->regulated;
    if (word != PWR_CSR || !c->regulates || ready)
        stays(p, c, NEVER);
    if (word == PWR_CR)
        value = c->pwr.cr;
    else if (word == PWR_CSR)
        value = (c->pwr.changing ? 0 : VOS) | (c->regulates ? BRE | (ready ? BRR : 0) : 0);
    else
        no_register(p, "PWR", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void pwr_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u, was = pwr_read(p, c, n, word, 4);
    value = merged(was, value, reg & 3, bytes);
    if (word == PWR_CR) {
        if (value & BIT(4))
            refuse(p, "the detector of the supply voltage (PVDE in PWR_CR)");
        c->pwr.cr = value & 0x43f3; /* CWUF and CSBF clear flags that are never set here */
        if ((value ^ was) & VOS) {
            c->pwr.changing = true;
            c->pwr.scale2 = true;
            wait_time(c, WAIT_VOLTAGE, c->now + VOLTAGE_DELAY);
            clocks_update(p, c);
        }
    } else if (word == PWR_CSR) {
        if (value & BIT(8))
            refuse(p, "the pin WKUP (EWUP in PWR_CSR)");
        if ((value ^ was) & BRE && !(c->pwr.cr & DBP)) {
            nh_fault(p, "BRE in PWR_CSR is written while DBP in PWR_CR protects it (RM 5.4.2)");
        } else if ((value ^ was) & BRE) {
            c->regulates = value & BRE;
            c->regulated = c->now + VOLTAGE_DELAY;
        }
    }
}

static const block_kind pwr_kind = {.read = pwr_read, .write = pwr_write};

/* The backup SRAM, RM 5.1.2. A battery at VBAT holds nothing up here, so its regulator changes nothing. */
static uint32_t backup_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)p, (void)n;
    return assemble(c->backup + reg, bytes);
}

static void backup_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (!(c->pwr.cr & DBP)) {
        nh_fault(p, "the backup SRAM is written while DBP in PWR_CR protects it (RM 5.1.2)");
        return;
    }
    memcpy(c->backup + reg, &value, (size_t)bytes);
}

static const block_kind backup_kind = {.read = backup_read, .write = backup_write};

/* ----------------------------------------------------------------- DBGMCU */

/* RM 38.16: what goes on while a debugger halts the core. There is none, so all of it can be read again and
 * does nothing; but that sleep takes more current with DBG_SLEEP is not computed. Only the supply resets it. */
static uint32_t debug_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n, (void)bytes;
    if (!(reg & ~3u))
        return 0x100f0413; /* revision Y or 4 of this type, RM 38.6.1 */
    if (reg < 0x10)
        return c->debug[(reg >> 2) - 1];
    no_register(p, "DBGMCU", reg);
    return 0;
}

static void debug_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    static const uint32_t all[3] = {0xe7, 0x06e01dff, 0x00070003};
    if (reg < 4 || reg >= 0x10 || bytes != 4) {
        no_register(p, "DBGMCU", reg);
        return;
    }
    if (reg == 4 && value & BIT(5))
        refuse(p, "TRACE at pins (DBGMCU_CR)");
    c->debug[(reg >> 2) - 1] = value & all[(reg >> 2) - 1];
}

static const block_kind debug_kind = {.read = debug_read, .write = debug_write};

/* ------------------------------------------------- what the factory wrote */

/* A measurement at 3.3 V, as the converter gives it */
static uint32_t factory_sample(double volts) {
    return (uint32_t)(volts / 3.3 * 4095 + 0.5);
}

static uint32_t factory_word(nh_part *p, uint32_t addr) {
    switch (addr) {
    case 0x1fff7a10: /* RM 39.1: the unique number; that of a chain differs from device to device */
        return 0x00300020u + (uint32_t)nh_node(p);
    case 0x1fff7a14:
        return 0x5642500b;
    case 0x1fff7a18:
        return 0x20363253;
    case 0x1fff7a20: /* RM 39.2, in KiB */
        return (uint32_t)(FLASH_BYTES / 1024) << 16 | 0xffff;
    case 0x1fff7a28: /* DS table 73: the reference, 1.21 V */
        return factory_sample(1.21) << 16 | 0xffff;
    case 0x1fff7a2c: /* DS tables 69 and 70: the sensor at 30 and 110 °C, 0.76 V at 25 °C and 2.5 mV/K more */
        return factory_sample(0.76 + 5 * 2.5e-3) | factory_sample(0.76 + 85 * 2.5e-3) << 16;
    }
    return ~0u;
}

static uint32_t factory_read(nh_part *p, uint32_t addr, int bytes) {
    if (addr < 0x1fff7800)
        refuse(p, "the boot loader in the system memory");
    return factory_word(p, addr & ~3u) >> 8 * (addr & 3) & lanes(bytes);
}
