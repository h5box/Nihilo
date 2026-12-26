/* power.c - clocks (TRM chapters 6 and 16), resets, the program in the ROM up to the first
 * instruction in the flash (chapter 7), and the current drawn. */

/* ----------------------------------------------------------------- clocks */

/* Offsets / 4 */
enum {
    SYS_CPU_PERI_CLK_EN,
    SYS_CPU_PERI_RST_EN,
    SYS_CPU_PER_CONF = 0x08 / 4,
    SYS_MEM_PD_MASK,
    SYS_CLK_EN0 = 0x10 / 4,
    SYS_CLK_EN1,
    SYS_RST_EN0,
    SYS_RST_EN1,
    SYS_BT_LPCK_INT = 0x20 / 4,
    SYS_BT_LPCK_FRAC,
    SYS_FROM_CPU,
    SYS_SYSCLK_CONF = 0x58 / 4,
};

static const reg system_regs[] = {
    /* Bit 6 is for the watch on the core, see watch.c. */
    {SYS_CPU_PERI_CLK_EN, 1, PLAIN, 0, BIT(6), "SYSTEM_CPU_PERI_CLK_EN_REG"},
    {SYS_CPU_PERI_RST_EN, 1, PLAIN, 0xc0, BIT(6), "SYSTEM_CPU_PERI_RST_EN_REG"},
    {SYS_CPU_PER_CONF, 1, PLAIN, 0x0c, BIT(3) | 3, "SYSTEM_CPU_PER_CONF_REG"},
    {SYS_MEM_PD_MASK, 1, PLAIN, 1, 1, "SYSTEM_MEM_PD_MASK_REG"}, /* for a sleep that is not modelled */
    {SYS_BT_LPCK_INT, 1, PLAIN, 0xff, 0xfff, "SYSTEM_BT_LPCK_DIV_INT_REG"},
    {SYS_BT_LPCK_FRAC, 1, PLAIN, 0x02001001, 0x1fffffff, "SYSTEM_BT_LPCK_DIV_FRAC_REG"}, /* a clock of the radio */
    {SYS_CLK_EN0, 1, PLAIN, 0xf9c1e06f, ~0u, "SYSTEM_PERIP_CLK_EN0_REG"},
    {SYS_CLK_EN1, 1, PLAIN, 0x200, 0x7fe, "SYSTEM_PERIP_CLK_EN1_REG"},
    {SYS_RST_EN0, 1, PLAIN, 0, ~0u, "SYSTEM_PERIP_RST_EN0_REG"},
    {SYS_RST_EN1, 1, PLAIN, 0x1fe, 0x7fe, "SYSTEM_PERIP_RST_EN1_REG"},
    {SYS_FROM_CPU, 4, PLAIN, 0, 1, "SYSTEM_CPU_INTR_FROM_CPU_n_REG"},
    {SYS_SYSCLK_CONF, 1, PLAIN, 1, 0xfff, "SYSTEM_SYSCLK_CONF_REG"},
};

static bool from_pll(const chip *c) {
    return (c->system[SYS_SYSCLK_CONF] >> 10 & 3) == 1;
}

/* TRM tables 6.2-2 and 6.2-4 */
static nh_time cpu_period(const chip *c) {
    if (from_pll(c))
        return c->system[SYS_CPU_PER_CONF] & 3 ? 6250 : 12500;
    return XTAL_PS * ((c->system[SYS_SYSCLK_CONF] & 0x3ff) + 1);
}

/* APB_CLK is 80 MHz with the PLL and else what the core has. */
static nh_time apb_period(const chip *c) {
    return from_pll(c) ? 12500 : cpu_period(c);
}

static void clocks_changed(nh_part *p, chip *c) {
    if (from_pll(c) && (!c->pll_set || c->rtc[RTC_OPTIONS0] & PLL_FORCE_PD))
        nh_fault(p, "the core is to run from the PLL, which is off or has forgotten its settings");
    if (c->system[SYS_SYSCLK_CONF] >> 11 & 1)
        refuse(p, "RC_FAST_CLK as the clock of the core (SYSTEM_SOC_CLK_SEL = 2)");
    uint32_t fast = c->system[SYS_CPU_PER_CONF] & 3;
    if (fast > 1)
        refuse(p, "a clock of the core that the manual reserves (SYSTEM_CPUPERIOD_SEL above 1)");
    /* rtc_init.c of ESP-IDF looks for the voltage with which each chip can do it. */
    if (from_pll(c) && fast && !(c->regulators[CORE_VOLTAGE] & 31))
        nh_fault(p, "the core is to run at 160 MHz and the program has not set its voltage before, as rtc_init() of "
                    "ESP-IDF does (I2C_DIG_REG_EXT_DIG_DREG)");
    set_clock(p, c, cpu_period(c));
    uart_clock(p, c, 0);
    uart_clock(p, c, 1);
    ledc_clock(p, c);
    watchdogs_plan(c);
    general_clocks(c, 0);
    general_clocks(c, 1);
}

/* What a line of 32 bytes takes from the flash into the cache, besides what the core draws: LINE_CHARGE is measured
 * with one chip of revision 0.4 in one board at room temperature (docs/TRUTH.md). It is spread over the millisecond
 * after the one in which the lines came. */
#define LINE_CHARGE 17.5e-9 /* As: 444 lines in a millisecond made 7.8 mA */
#define LINES_SPREAD NH_MS

/* DS table 5-8, all clocks of the peripherals on. What it takes from the crystal is an estimate.
 * Of the pins and of the radio, which stays off, nothing is in it. */
static void supply_current(nh_part *p, chip *c) {
    if (c->enabled && c->dozes == DOZING) {
        nh_load(p, PIN_3V3, sleep_amps(p, c));
        return;
    }
    double amps = !c->enabled ? 1e-6 : c->sleep == IN_WFI ? 18e-3 : 22e-3;
    if (c->enabled && from_pll(c) && c->system[SYS_CPU_PER_CONF] & 3)
        amps = c->sleep == IN_WFI ? 21e-3 : 28e-3;
    if (c->enabled && !from_pll(c))
        amps = c->sleep == IN_WFI ? 9e-3 : 12e-3;
    if (c->enabled)
        amps += c->line_amps;
    if (c->sleep != IN_WFI && !c->dozes && c->due[WAIT_LINES] == NEVER)
        wait_for(c, WAIT_LINES, c->now + LINES_SPREAD);
    nh_load(p, PIN_3V3, amps);
}

static void lines_due(nh_part *p, chip *c) {
    /* The cache gives up the line that came first, so its count goes on with each line that comes and not otherwise. */
    double amps = (double)(c->cache.turn - c->lines_before) * LINE_CHARGE / (LINES_SPREAD / 1e12);
    c->lines_before = c->cache.turn;
    bool stands = amps == c->line_amps;
    c->line_amps = amps;
    if (!stands)
        supply_current(p, c);
    if (c->enabled && (c->sleep != IN_WFI || amps > 0))
        wait_for(c, WAIT_LINES, c->now + LINES_SPREAD);
}

/* ----------------------------------------------------------------- resets */

/* How long the ROM takes before it says something, and afterwards until it jumps into the flash.
 * Espressif does not say. The first is an estimate. As for the second, a real chip of revision 0.4 had sent 32 to 69
 * characters of its greeting by then, which take 2.8 to 6 ms, and did not wait for the others
 * (examples/truth/records/boot-revision-0.4.txt). */
#define ROM_BEFORE (3 * NH_MS)
#define ROM_AFTER (4 * NH_MS)
#define ROM_USES 0x3fcde400u
/* DS table 2-11: after the supply is there, EN has to stay low so long. */
#define EN_LOW (50 * NH_US)

static void ask_reset(chip *c, uint32_t cause) {
    c->reset_wanted = cause;
    wait_for(c, WAIT_CORE, c->now);
}

/* Registers and RAM hold anything at power-on; the same anything each time. */
static uint32_t rubbish(uint32_t n) {
    n = (n + 0x9e3779b9u) * 0x85ebca6bu;
    n = (n ^ n >> 13) * 0xc2b2ae35u;
    return n ^ n >> 16;
}

/* TRM 6.1: these reset the core, and all that is around it goes on. */
static bool resets_core(uint32_t cause) {
    return cause == RESET_MWDT0_CPU || cause == RESET_MWDT1_CPU || cause == RESET_RWDT_CPU ||
           cause == RESET_SOFTWARE_CPU;
}

/* A reset of the whole digital part but for the RTC, which keeps its STORE registers, or of the core */
static void digital_reset(nh_part *p, chip *c, bool core) {
    static const int of_core[] = {WAIT_ROM, WAIT_CORE, WAIT_START, WAIT_SPI0, WAIT_SPI1, WAIT_SEND, WAIT_RECEIVE};
    for (size_t i = 0; i < sizeof of_core / sizeof of_core[0]; i++)
        wait_for(c, of_core[i], NEVER);
    for (int i = 0; i < WAITS && !core; i++)
        wait_for(c, i, NEVER);
    c->mstatus = MPP;
    c->mtvec = 1;
    c->mpcer = c->mpcmr = c->mpccr = 0;
    guards_reset(c);
    c->latched = c->lines = 0;
    if (core) {
        units_of_rom(p, c);
        matrix_changed(c);
    } else {
        lone_reset(c);
        c->sources = 0;
        units_reset(p, c);
    }
    if (c->period)
        nh_core_cache(p, &c->cache, sizeof c->cache, line_cycles(c)); /* SPI0 is slow again */
    for (int n = 0; n < TABLE_PAGES; n++)
        c->table[n] = PAGE_NONE;
    pages_changed(p, c);
    if (core)
        return;
    pads_init(c);
    c->gpio_was = pads_seen(c);
    pads_changed(p, c);
    clocks_changed(p, c);
    rtc_alarm_plan(c);
}

/* TRM 6.1: these reset the whole chip, all others leave the RTC as it is, with its watchdog, and the pins that say how
 * to start are not read again. */
static bool resets_rtc(uint32_t cause) {
    return cause == RESET_CHIP || cause == RESET_RWDT || cause == RESET_SWD;
}

static void rtc_reset(chip *c) {
    unit_values(c, U_RTC);
    c->rwdt = (watchdog){.since = c->now};
    c->swd_fed = c->now;
}

static void chip_reset(nh_part *p, chip *c, uint32_t cause) {
    c->saved_pc = c->cpu.pc;
    nh_core_reset(p);
    c->reset_wanted = 0;
    c->dozes = NO_DOZE;
    c->rom = ROM_NOTHING;
    c->rom_alone = false;
    wait_for(c, WAIT_ROM, NEVER);
    c->dozing = false;
    if (!resets_core(cause)) {
        c->pll_set = true; /* the ROM needs it for the USB port */
        c->rtc[RTC_OPTIONS0] &= ~PLL_FORCE_PD;
    }
    flash_reset(p, c);
    for (uint32_t i = 1; i < 32; i++)
        c->cpu.x[i] = rubbish(i);
    c->cpu.asleep = 1;
    c->sleep = HALTED;
    c->cause = cause;
    c->cpu.bitten = cause == RESET_MWDT0 || cause == RESET_MWDT1 || cause == RESET_RWDT_CORE || cause == RESET_RWDT ||
                    cause == RESET_SWD;
    if (resets_rtc(cause))
        rtc_reset(c);
    if (cause == RESET_SWD)
        c->rtc[RTC_SWD_CONF] |= SWD_FLAG;
    /* TRM 12.2.2.4: both watchdogs run while it starts from the flash. One of the RTC that the program had started goes
     * on: on a real chip it bit 0.56 s after a reset by the computer. */
    bool goes_on = c->rtc[RTC_WDTCONFIG0] & WDT_EN || resets_core(cause);
    if (!goes_on) {
        c->rtc[RTC_WDTCONFIG0] = 0x13214;
        c->rtc[RTC_WDTCONFIG1] = 200000;
        c->rtc[RTC_WDTWPROTECT] = 0;
    }
    digital_reset(p, c, resets_core(cause));
    if (!goes_on)
        watchdog_feed(c, &c->rwdt);
    memset(&c->cache, 0, sizeof c->cache);
    c->lines_before = 0;
    c->boot = ROM_BEGINS;
    if (!c->enabled)
        for (int i = 0; i < WAITS; i++)
            wait_for(c, i, NEVER);
    else
        wait_for(c, WAIT_START, c->now + ROM_BEFORE);
    supply_current(p, c);
}

/* ------------------------------------------------------------------- boot */

static const char *cause_name(uint32_t cause) {
    /* As Espressif's emulator prints them, which runs the true ROM */
    static const char *const names[] = {
        [RESET_CHIP] = "POWERON",
        [RESET_SOFTWARE] = "RTC_SW_SYS_RST",
        [RESET_MWDT0] = "TG0WDT_SYS_RST",
        [RESET_MWDT1] = "TG1WDT_SYS_RST",
        [RESET_RWDT_CORE] = "RTCWDT_SYS_RST",
        [RESET_MWDT0_CPU] = "TG0WDT_CPU_RST",
        [RESET_SOFTWARE_CPU] = "RTC_SW_CPU_RST",
        [RESET_RWDT_CPU] = "RTCWDT_CPU_RST",
        [RESET_RWDT] = "RTCWDT_RTC_RST",
        [RESET_MWDT1_CPU] = "TG1WDT_CPU_RST",
        [RESET_SWD] = "SUPER_WDT_RST",
        [RESET_USB_UART] = "USB_UART_CHIP_RESET",
    };
    return names[cause];
}

static void rom_puts(nh_part *p, chip *c, const char *text) {
    for (; *text; text++)
        uart_puts(p, c, 0, (uint8_t)*text);
}

static void rom_hex(nh_part *p, chip *c, uint32_t value) {
    char text[11];
    hex_text(text, value);
    rom_puts(p, c, text);
}

/* 115200 baud from the crystal: 347 and 3 or 4 sixteenths */
static void rom_speaks(nh_part *p, chip *c) {
    c->counted_at = c->now;
    uart *u = &c->uarts[0];
    u->r[UART_CLKDIV] = u->clkdiv = 4u << 20 | 347;
    u->r[UART_CLK] &= ~(0xffu << 12);
    u->r[UART_IDLE] = 0x100;
    uart_start(p, c, 0);
    rom_puts(p, c, "ESP-ROM:esp32c3-api1-20210207\r\nBuild:Feb  7 2021\r\nrst:");
    rom_hex(p, c, c->cause);
    rom_puts(p, c, " (");
    rom_puts(p, c, cause_name(c->cause));
    rom_puts(p, c, "),boot:");
    rom_hex(p, c, c->strapping);
    /* As the true ROM says it in Espressif's emulator */
    rom_puts(p, c, c->strapping & BIT(3) ? " (SPI_FAST_FLASH_BOOT)\r\n" : " (DOWNLOAD(USB/UART0/1))\r\n");
    uart_irqs(c, 0);
}

/* A real chip says so after a reset over USB, by software and by the watchdog of a timer group. All of it is more than
 * the FIFO holds, so this comes later. */
static void rom_adds(nh_part *p, chip *c) {
    if (resets_rtc(c->cause))
        return;
    rom_puts(p, c, "Saved PC:");
    rom_hex(p, c, c->saved_pc);
    rom_puts(p, c, "\r\n");
    uart_irqs(c, 0);
}

/* The program in the ROM is done and goes to another. */
static void rom_leaves(nh_part *p, chip *c, uint32_t to) {
    rom_variables(p, c);
    /* As a real chip has them at the first instruction of the program (examples/truth/handover): interrupts on, those
     * of priority 0 kept out, and UART0 at interrupt 5, which is not enabled. */
    c->mstatus |= MIE;
    c->mtvec = 0x40001d01;
    c->matrix[MATRIX_THRESHOLD] = 1;
    c->matrix[MATRIX_PRIORITY + 5] = 1;
    c->matrix[SOURCE_UART0] = 5;
    c->system[SYS_CPU_PERI_CLK_EN] = 0x40;
    c->system[SYS_CPU_PERI_RST_EN] = 0x80;
    c->mpcer = c->mpcmr = 1; /* it counts cycles; here since the ROM began to speak */
    c->mpccr = (uint32_t)((c->now - c->counted_at) / c->period);
    c->cpu.pc = to;
    c->sleep = AWAKE;
    c->counted_at = c->now;
    supply_current(p, c);
    nh_core_resume(p, 0);
}

/* TRM 7.2: with the magic number twice at its beginning the program in the flash runs where it lies. An image of
 * Espressif's tools is copied to the RAM. */
static void enter_flash(nh_part *p, chip *c) {
    if (!nh_firmware_of(p))
        return;
    /* The program in the ROM needs some RAM itself. What lies below a reset leaves alone, on the same chip. */
    for (uint32_t at = ROM_USES - RAM_DATA; at < RAM_BYTES; at++)
        c->ram[at] = (uint8_t)rubbish(at);
    if (flash_has_image(p)) {
        c->boot = ROM_COPIES;
        c->said = 0;
        image_speaks(p, c);
        return;
    }
    if (image_word(p, 0) != 0xaedb041d || image_word(p, 4) != 0xaedb041d) {
        nh_fault(p, "the flash begins neither with an image for the loader in the ROM (0xe9) nor with the two words "
                    "0xaedb041d of direct boot, so the ROM finds no program. A program of ESP-IDF comes as the one "
                    "file that `idf.py merge-bin` writes");
        return;
    }
    pages_reset(p, c, true);
    rom_leaves(p, c, FLASH_CODE + 8);
}

/* The ROM stops the watchdogs of the start, but not one of the RTC that a program had started: a real chip was thrown
 * out of its loader by it. */
static void loader_waits(chip *c) {
    c->boot = ROM_LOADS;
    wait_for(c, WAIT_START, c->now + ROM_AFTER / 2);
    watchdogs_silence(c);
    if (c->rtc[RTC_WDTCONFIG0] & WDT_EN)
        wait_for(c, WAIT_RWDT, rwdt_end(c));
}

static void start_due(nh_part *p, chip *c) {
    if (c->boot == ROM_BEGINS) {
        /* TRM 7.1: only a reset of the whole chip reads the strapping pins. DS table 3-2 wants them to hold
         * their level for 3 ms after EN has risen, so they are read at the end of that. */
        if (resets_rtc(c->cause))
            c->strapping = (c->raw >> 2 & 1) | (c->raw >> 8 & 1) << 2 | (c->raw >> 9 & 1) << 3;
        if (c->cause == RESET_USB_UART && c->loads) {
            nh_note(p, "the computer holds it in its loader, so it runs no program");
            c->strapping &= ~BIT(3);
            rom_speaks(p, c);
            c->strapping |= BIT(3);
            loader_waits(c);
            return;
        }
        if (!(c->strapping & BIT(3))) {
            /* Somebody holds a key, or the board is wrong; the chip cannot tell. No program runs in either case. */
            if (c->strapping & BIT(2)) {
                nh_note(p, "IO9 is low when the chip starts, so it waits for a download and runs no program");
                rom_speaks(p, c);
            } else {
                nh_fault(p, "IO8 and IO9 are low when the chip starts, which is not allowed");
            }
            loader_waits(c);
            return;
        }
        rom_speaks(p, c);
        c->boot = ROM_SPOKE;
        wait_for(c, WAIT_START, c->now + ROM_AFTER / 2);
        return;
    }
    if (c->boot == ROM_LOADS) {
        rom_puts(p, c, "waiting for download\r\n"); /* with the rest it is more than the FIFO holds */
        uart_irqs(c, 0);
        return;
    }
    if (c->boot == ROM_SPOKE) {
        rom_adds(p, c);
        c->boot = ROM_ADDED;
        wait_for(c, WAIT_START, c->now + ROM_AFTER / 2);
        return;
    }
    if (c->boot == ROM_COPIES) {
        image_speaks(p, c);
        return;
    }
    c->boot = RUNNING;
    enter_flash(p, c);
}

/* TRM 6.1.3: a chip reset. */
static void enable_pin(nh_part *p, chip *c, bool high) {
    if (high == c->enabled)
        return;
    c->enabled = high;
    if (high && c->now < c->supplied + EN_LOW)
        nh_fault(p, "EN rises less than 50 us after the supply; it needs a resistor and a capacitor (DS table 2-11)");
    chip_reset(p, c, RESET_CHIP);
}

static void power_up(nh_part *p, chip *c) {
    c->slow_tick = (nh_time)(NH_S / nh_stimulus(p, STIM_SLOW_CLOCK) + 0.5);
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
    for (uint32_t i = 0; i < FAST_BYTES; i++)
        c->fast[i] = (uint8_t)rubbish(i + RAM_BYTES);
    for (int pad = 0; pad < PADS; pad++)
        if ((BONDED & BIT(pad)) && nh_level(p, pin_of_pad[pad]))
            c->raw |= BIT(pad);
    c->supplied = c->rtc_since = c->now;
    chip_reset(p, c, RESET_CHIP);
    if (nh_level(p, PIN_EN))
        enable_pin(p, c, true);
}
