/* power.c - the regulator of the core voltage (DS 6.3), what resets the chip and what each of these leaves alone
 * (DS chapter 7), the start through the ROM (DS chapter 5), and the current drawn (DS 14.9.7).
 *
 * The switching regulator is a source of the mean of what its node VREG_LX gives, set every few
 * microseconds: enough for its coil, its load and its start, but without ripple. */

/* ------------------------------------------------------------- regulator */

/* While it moves, and once it stands */
#define REGULATOR_STEP (5 * NH_US)
#define REGULATOR_REST (50 * NH_US)
/* So long another load has to last before the source follows it. An interrupt that wakes the core for some microseconds
 * is a matter for the capacitors: 10 mA in 20 us change 14 uF by 14 mV. */
#define REGULATOR_HEARS (20 * NH_US)
/* V, a ten-thousandth of what it gives; DS table 1688 allows it 3 % */
#define REGULATOR_CONTENT 1e-4
/* DS table 1689: its limits while it starts, in the middle of 240 and 300 mA, and later, typical */
#define REGULATOR_STARTS_AMPS 0.27
#define REGULATOR_AMPS 0.5
/* DS table 1689: so much of the power arrives at 3.3 V and 10 to 100 mA. */
#define REGULATOR_GIVES 0.71
/* Nothing at hand tells how it regulates, so this is an estimate that suits the capacitors of DS 6.3.7, 5 to 20 uF:
 * a loop for the current of the coil, which looks like a resistor from outside, and around it one for the voltage. */
#define REGULATOR_OHMS 2.5
#define REGULATOR_AMPS_PER_VOLT 0.4
#define REGULATOR_INTEGRATES 100e-6
/* The time in which the voltage rises, an estimate as well */
#define REGULATOR_RISES 500e-6
/* DS 7.6.1 and 7.6.2, typical: the core is held in reset until its supply is there, and again when it is gone. */
#define CORE_UP 0.957
#define CORE_DOWN 0.946

/* VSEL in POWMAN_VREG, DS table 502 */
static double regulator_volts(const chip *c) {
    static const double volts[32] = {0.55, 0.60, 0.65, 0.70, 0.75, 0.80, 0.85, 0.90, 0.95, 1.00, 1.05,
                                     1.10, 1.15, 1.20, 1.25, 1.30, 1.35, 1.40, 1.50, 1.60, 1.65, 1.70,
                                     1.80, 1.90, 2.00, 2.35, 2.50, 2.65, 2.80, 3.00, 3.15, 3.30};
    return volts[c->regulator.vsel >> 4 & 31];
}

static void core_supply(nh_part *p, chip *c, double volts);

/* What the source has to give behind its resistor so that the coil gets `amps` */
static void regulator_sets(nh_part *p, chip *c) {
    double amps = c->regulator.asked + c->regulator.held,
           most = c->regulator.good ? REGULATOR_AMPS : REGULATOR_STARTS_AMPS;
    amps = amps > most ? most : amps < 0 ? 0 : amps;
    double volts = c->regulator.back + REGULATOR_OHMS * amps, supply = nh_volts(p, PIN_VREG_VIN);
    c->regulator.volts = volts > supply ? supply : volts;
    nh_tune(p, ELEM_BUCK_VOLTS, c->regulator.on ? c->regulator.volts : 0);
    nh_tune(p, ELEM_BUCK_OHMS, c->regulator.on ? REGULATOR_OHMS : 1e6);
}

static void regulator_looks(chip *c, nh_time after) {
    nh_time when = c->now + after, hears = c->regulator.changed + REGULATOR_HEARS;
    wait_time(c, WAIT_REGULATOR, c->regulator.told != c->amps && hears > c->now && hears < when ? hears : when);
}

static void regulator_due(nh_part *p, chip *c, int n) {
    (void)n;
    double step = (double)(c->now - c->regulator.looked) / NH_S, supply = nh_volts(p, PIN_VREG_VIN);
    double back = nh_volts(p, PIN_VREG_FB), node = nh_volts(p, PIN_VREG_LX), wanted = regulator_volts(c);
    bool was = c->regulator.on;
    c->regulator.looked = c->now;
    double amps = was ? (c->regulator.volts - node) / REGULATOR_OHMS : 0;
    /* DS table 1688: both of its supplies */
    c->regulator.on = supply > 2.5 && nh_volts(p, PIN_VREG_AVDD) > 2.9 && !(c->regulator.vsel & 2);
    if (!c->regulator.on)
        c->regulator.wanted = c->regulator.held = 0;
    if (!was)
        step = 0;
    double rise = wanted * step / REGULATOR_RISES;
    c->regulator.wanted = c->regulator.wanted + rise < wanted ? c->regulator.wanted + rise : wanted;
    core_supply(p, c, nh_volts(p, PIN_DVDD_6));
    bool heard = c->regulator.told != c->amps && c->now - c->regulator.changed >= REGULATOR_HEARS;
    if (heard) {
        c->regulator.held += c->amps - c->regulator.told;
        c->regulator.told = c->amps;
    }
    /* Whoever changes something at each look keeps the whole circuit from its rest. */
    if (!heard && was && c->regulator.on && c->regulator.good && c->regulator.wanted == wanted &&
        fabs(wanted - back) < REGULATOR_CONTENT && fabs(back - c->regulator.back) < REGULATOR_CONTENT) {
        regulator_looks(c, REGULATOR_REST);
        return;
    }
    c->regulator.back = back;
    c->regulator.asked = (c->regulator.wanted - back) * REGULATOR_AMPS_PER_VOLT;
    if (c->regulator.asked + c->regulator.held < REGULATOR_STARTS_AMPS) /* or it would go on while it is limited */
        c->regulator.held += c->regulator.asked * step / REGULATOR_INTEGRATES;
    c->regulator.held = c->regulator.held < 0 ? 0 : c->regulator.held;
    /* DS table 1689 */
    c->regulator.good = back > wanted * (c->regulator.good ? 0.87 : 0.9);
    regulator_sets(p, c);
    nh_tune(p, ELEM_BUCK_IN_AMPS, amps > 0 && supply > 1 ? amps * node / REGULATOR_GIVES / supply : 0);
    bool stands = !c->regulator.on || (c->regulator.wanted == wanted && fabs(wanted - back) < 2e-3);
    regulator_looks(c, stands ? REGULATOR_REST : REGULATOR_STEP);
}

/* --------------------------------------------------------- the current drawn */

/* DS figure 156: megahertz, and milliamperes that one core takes from DVDD while it computes, all clocks on.
 * There is no number for a core that sleeps while the clocks go on; an estimate. */
static void supply_current(nh_part *p, chip *c) {
    static const double rows[][2] = {{0, 1.5},  {25, 6},     {50, 10.5}, {75, 14},   {100, 17.5},
                                     {125, 21}, {150, 24.7}, {175, 28},  {200, 31.5}};
    enum { ROWS = sizeof rows / sizeof *rows };
    double mega = hertz_of(c->clk.period[CLK_SYS]) / 1e6;
    int i = 1;
    while (i < ROWS - 1 && mega > rows[i][0])
        i++;
    double part = (mega - rows[i - 1][0]) / (rows[i][0] - rows[i - 1][0]);
    double amps = (rows[i - 1][1] + part * (rows[i][1] - rows[i - 1][1])) * 1e-3;
    if (c->core.sleeping)
        amps *= 0.6;
    if (!c->supplied || !c->run)
        amps = 50e-6;
    if (amps == c->amps)
        return;
    c->amps = amps;
    nh_load(p, PIN_DVDD_6, amps);
    /* A regulator that switches three million times a second follows sooner than this one is looked at. */
    c->regulator.changed = c->now;
    if (c->due[WAIT_REGULATOR] != NEVER && c->due[WAIT_REGULATOR] > c->now + REGULATOR_HEARS)
        regulator_looks(c, c->due[WAIT_REGULATOR] - c->now);
}

/* DS table 1693, which hardly changes with what the chip does */
static void quiet_current(nh_part *p, const chip *c) {
    nh_load(p, PIN_IOVDD_1, 506e-6);
    nh_load(p, PIN_VREG_AVDD, 216e-6);
    nh_load(p, PIN_QSPI_IOVDD, 22e-6);
    /* With USB 570 uA, of which the resistors at D+ take the difference */
    nh_load(p, PIN_USB_OTP_VDD, c->usb.attached ? 366e-6 : 62e-6);
    nh_load(p, PIN_ADC_AVDD, c->adc.cs & CS_EN ? 142e-6 : 1e-6);
}

/* ---------------------------------------------------------------- resets */

/* From the end of a reset to the first instruction of the firmware. The datasheet has no number for
 * the ROM. Its source collects a hundred blocks of the random number generator, clears the RAM of USB
 * and reads the first 4 KiB of the flash; an estimate after that. */
#define ROM_TIME (3 * NH_MS)

/* RAM holds anything at power-on; the same anything each time. */
static uint32_t rubbish(uint32_t n) {
    n = (n + 0x9e3779b9u) * 0x85ebca6bu;
    n = (n ^ n >> 13) * 0xc2b2ae35u;
    return n ^ n >> 16;
}

static void ask_reset(chip *c, uint32_t cause) {
    c->cause |= cause;
    wait_time(c, WAIT_RESET, c->now);
}

static void reset_due(nh_part *p, chip *c, int n) {
    (void)p, (void)c, (void)n; /* settle() in soc.c does it */
}

static void core_waits(nh_part *p, chip *c) {
    c->held = true;
    c->core.cpu.asleep = 1;
    wait_time(c, WAIT_START, c->supplied && c->run ? c->now + ROM_TIME : NH_NEVER);
    supply_current(p, c);
}

/* What the ROM of stepping A3 and A4 leaves behind, by its published source: it lets go of these blocks and
 * makes the ring oscillator four times as fast, unless somebody has changed it before. */
#define ROM_FREES                                                                                                      \
    (BIT(R_TRNG) | BIT(R_SHA256) | BIT(R_SYSINFO) | BIT(R_TIMER0) | BIT(R_IO_QSPI) | BIT(R_PADS_QSPI) |                \
     BIT(R_IO_BANK0) | BIT(R_PADS_BANK0) | BIT(R_USBCTRL))

static void rom_leaves(nh_part *p, chip *c) {
    if (c->rosc.ctrl == 0xaa0) {
        c->rosc.div = 0xaa02;
        c->clk.div[CLK_REF] = 4u << 16;
    }
    blocks_hold(p, c, c->held_blocks & ~ROM_FREES);
    clocks_update(p, c);
    flash_boots(p, c);
    redundancy_reset(c);
}

/* The causes that restart the whole chip, not only what follows the machine PSM: DS table 560 */
#define CHIP_CAUSES (HAD_POR | HAD_BOR | HAD_RUN_LOW)
#define POWMAN_CAUSES (CHIP_CAUSES | HAD_WATCHDOG_POWMAN | HAD_WATCHDOG_POWMAN_ASYNC)
#define SWCORE_CAUSES (POWMAN_CAUSES | HAD_WATCHDOG_SWCORE)

static void powman_reset(chip *c) {
    memset(&c->powman, 0, sizeof c->powman);
    c->regulator.ctrl = 0x8050;
    c->regulator.vsel = 0xb0;
}

static void chip_reset(nh_part *p, chip *c) {
    nh_core_reset(p);
    flash_breaks(p, c, c->cause & (HAD_POR | HAD_BOR));
    uint32_t cause = c->cause, spares = cause & SWCORE_CAUSES ? 0 : ~c->psm_wdsel;
    uint32_t scratch[sizeof c->powman.scratch / 4], reason = c->kept.reason;
    memcpy(scratch, c->powman.scratch, sizeof scratch);
    nh_time regulator = c->due[WAIT_REGULATOR], crystal_ = c->due[WAIT_XOSC];
    memset((char *)c + offsetof(chip, due), 0, sizeof *c - offsetof(chip, due));
    for (int i = 0; i < WAITS; i++)
        c->due[i] = NEVER;
    c->due[WAIT_REGULATOR] = regulator;
    c->replan = true;
    c->cause = 0;
    if (cause & POWMAN_CAUSES) {
        powman_reset(c);
        if (!(cause & CHIP_CAUSES)) /* DS table 560: a watchdog leaves these. */
            memcpy(c->powman.scratch, scratch, sizeof scratch);
    }
    c->powman.reset = cause;
    if (cause & (SWCORE_CAUSES | HAD_WATCHDOG_PSM_POWMAN))
        memset(&c->kept, 0, sizeof c->kept);
    if (!(cause & CHIP_CAUSES))
        c->kept.reason = reason;
    if (cause & SWCORE_CAUSES)
        pads_unlatch(p, c);
    if (!(spares >> 2 & 1))
        rosc_power(c);
    if (!(spares >> 3 & 1))
        xosc_power(c);
    else if (xosc_on(c) && !c->xosc.stable)
        c->due[WAIT_XOSC] = crystal_;
    c->held_blocks = ALL_RESETS;
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->reset)
            blocks[n].kind->reset(p, c, blocks[n].n);
    clocks_update(p, c);
    core_waits(p, c);
}

/* DS 7.6: the core voltage has come or gone. */
static void core_supply(nh_part *p, chip *c, double volts) {
    c->core_volts = volts;
    if (volts < (c->supplied ? CORE_DOWN : CORE_UP)) {
        if (!c->supplied)
            return;
        nh_note(p, "DVDD has fallen to %.2f V: the brown-out detector resets the chip", volts);
        c->supplied = false;
        ask_reset(c, HAD_BOR);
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
        ask_reset(c, HAD_RUN_LOW);
}

static void power_up(nh_part *p, chip *c) {
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
    pads_find(p, c);
    memset(c->drive, NH_Z, sizeof c->drive);
    memset(c->pull, NH_Z, sizeof c->pull);
    c->run = nh_level(p, PIN_RUN);
    c->cause = HAD_POR;
    chip_reset(p, c);
    quiet_current(p, c);
    regulator_due(p, c, 0);
}

/* DS 12.9: what a watchdog resets is chosen by three registers. With several of them the farthest-reaching one
 * counts, and that is what POWMAN_CHIP_RESET shows. */
static void watchdog_bites(nh_part *p, chip *c, uint32_t reason) {
    uint32_t select = c->powman.wdsel, core = BIT(23);
    c->kept.reason |= reason;
    uint32_t cause = select & BIT(0)    ? HAD_WATCHDOG_POWMAN_ASYNC
                     : select & BIT(4)  ? HAD_WATCHDOG_POWMAN
                     : select & BIT(8)  ? HAD_WATCHDOG_SWCORE
                     : select & BIT(12) ? HAD_WATCHDOG_PSM | HAD_WATCHDOG_PSM_POWMAN
                     : c->psm_wdsel     ? HAD_WATCHDOG_PSM
                                        : 0;
    if (cause & HAD_WATCHDOG_PSM && c->psm_wdsel && !(select & BIT(12))) {
        /* The SDK's choice, everything but the two oscillators, and all of it are looked after. */
        uint32_t all = BIT(25) - 1, spared = all & ~c->psm_wdsel;
        if (spared & ~12u) {
            refuse(p, spared & core ? "a watchdog that resets less than the core (PSM_WDSEL)"
                                    : "a watchdog that spares more than ROSC and XOSC (PSM_WDSEL)");
        }
    }
    if (cause) {
        c->core.cpu.bitten = reason == REASON_TIMER;
        ask_reset(c, cause);
    } else if (c->resets_wdsel) {
        uint32_t held = c->held_blocks;
        blocks_hold(p, c, held | c->resets_wdsel);
        blocks_hold(p, c, held);
    } else {
        nh_fault(p, "the watchdog bites, but neither PSM_WDSEL, RESETS_WDSEL nor POWMAN_WDSEL says what it resets "
                    "(DS 12.9.2)");
    }
}

/* ----------------------------------------------------------------- start */

enum { BLOCK_START = 0xffffded3, BLOCK_END = 0xab123579, ITEM_IMAGE = 0x42, ITEM_VECTORS = 0x03, ITEM_ENTRY = 0x44 };
enum { ITEM_LOAD_MAP = 0x06, ITEM_WINDOW = 0x05, ITEM_LAST = 0x7f, SCANNED = 0x1000 };
/* DS 5.9.1 */
enum { BLOCK_MOST = 640 };

static uint32_t flash_word(const nh_firmware *f, uint32_t at) {
    uint32_t word = ~0u;
    if (at <= f->flash_size - 4)
        memcpy(&word, f->flash + at, 4);
    return word;
}

/* A load map of which something has to be copied, or a piece of RAM cleared: DS 5.9.3.2 */
static bool copies(const nh_firmware *f, uint32_t at, uint32_t head) {
    uint32_t entries = head >> 24 & 0x7f;
    bool absolute = head >> 31;
    for (uint32_t i = 0; i < entries; i++) {
        uint32_t from = flash_word(f, at + 4 + 12 * i), to = flash_word(f, at + 8 + 12 * i);
        if (!from || (absolute ? from : FLASH_BASE + at + from) != to)
            return true;
    }
    return false;
}

/* One block, DS 5.9.1. Returns the word that leads to the next one, or false if it is none. */
static bool block_read(nh_part *p, const nh_firmware *f, uint32_t at, uint32_t *next, int *image, uint32_t *vectors) {
    uint32_t item = at + 4, first = flash_word(f, item);
    if (flash_word(f, at) != BLOCK_START)
        return false;
    bool runs = false, other = false;
    uint32_t vec = FLASH_BASE;
    for (uint32_t head = first; (head & 0x7f) != ITEM_LAST; head = flash_word(f, item)) {
        uint32_t type = head & 0x7f, words = head & 0x80 ? head >> 8 & 0xffff : head >> 8 & 0xff;
        if (!words || item + 4 * words > at + BLOCK_MOST)
            return false;
        if (type == ITEM_IMAGE) { /* an executable for the Arm cores of an RP2350, not one for the state NS */
            uint32_t flags = head >> 16;
            runs = item == at + 4 && (flags & 15) == 1 && (flags >> 4 & 3) != 1 && !(flags >> 8 & 7) &&
                   (flags >> 12 & 7) == 1;
        }
        if (type == ITEM_VECTORS) {
            uint32_t addr = flash_word(f, item + 4);
            /* DS 5.9.3.1: XIP flash vector table (e.g. Zephyr places IMAGE_DEF at 0x10000000 and
             * vectors at 0x10000200). Vector tables outside flash (copied to RAM) stay refused. */
            if (f->flash_size >= 8 && addr >= FLASH_BASE && addr - FLASH_BASE <= f->flash_size - 8 && !(addr & 0x7f))
                vec = addr;
            else
                other = true;
        }
        other |= type == ITEM_ENTRY || (type == ITEM_WINDOW && flash_word(f, item + 4)) ||
                 (type == ITEM_LOAD_MAP && copies(f, item, head));
        item += 4 * words;
    }
    if (flash_word(f, item + 8) != BLOCK_END)
        return false;
    *next = at + flash_word(f, item + 4);
    if (runs && other) {
        refuse(p, "an image whose vector table lies outside the flash, or that the ROM copies to RAM");
        *image = -1;
    } else if (runs) {
        *vectors = vec;
        *image = 1;
    }
    return true;
}

/* DS 5.1.13: the ROM looks through the first 4 KiB of the flash for a loop of blocks that names an image.
 * Returns 1 with *vectors set if runnable, -1 if found and refused, 0 if no image block loop exists. */
static int rom_finds(nh_part *p, const nh_firmware *f, uint32_t *vectors) {
    for (uint32_t at = 0; at < SCANNED; at += 4) {
        uint32_t next = 0, here = at, vec = FLASH_BASE;
        int image = 0;
        if (flash_word(f, at) != BLOCK_START)
            continue;
        for (int blocks_ = 0; blocks_ < 32; blocks_++) {
            if (!block_read(p, f, here, &next, &image, &vec))
                break;
            if (next == at) {
                if (image) {
                    *vectors = vec;
                    return image;
                }
                break;
            }
            here = next;
        }
    }
    return 0;
}

static void start_due(nh_part *p, chip *c, int n) {
    (void)n;
    const nh_firmware *f = nh_firmware_of(p);
    if (!f)
        return;
    uint32_t vectors = FLASH_BASE;
    int found = rom_finds(p, f, &vectors);
    if (found < 0)
        return;
    if (!found) {
        nh_fault(p, "the ROM finds no image in the first 4 KiB of the flash: there is no loop of blocks with an "
                    "IMAGE_DEF for the Arm cores of an RP2350 (DS 5.9), so it waits as a USB drive");
        return;
    }
    rom_leaves(p, c);
    c->held = false;
    nh_cortex_chip arm = rp2350_arm;
    arm.vectors = vectors;
    if (c->powered)
        nh_cortex_reset(p, &arm, c, 0);
    else
        nh_cortex_power(p, &arm, c, 0);
    c->core.cpacr = 3u << 2 * REDUNDANCY_PORT; /* the ROM uses it, and leaves it on */
    c->powered = true;
    supply_current(p, c);
}

/* -------------------------------------------------------- registers of RESETS */

enum { RESETS_RESET = 0, RESETS_WDSEL = 4, RESETS_DONE = 8 };

static void blocks_hold(nh_part *p, chip *c, uint32_t held) {
    uint32_t changed = c->held_blocks ^ held;
    c->held_blocks = held;
    for (int n = 0; n < BLOCKS; n++) {
        const block *b = &blocks[n];
        if (b->reset == FREE || !(changed >> b->reset & 1))
            continue;
        if ((held >> b->reset & 1) && b->kind->reset)
            b->kind->reset(p, c, b->n);
        if (b->kind->clock)
            b->kind->clock(p, c, b->n);
    }
    if (changed & (BIT(R_PLL_SYS) | BIT(R_PLL_USB)))
        clocks_update(p, c);
}

static uint32_t resets_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case RESETS_RESET:
        return c->held_blocks;
    case RESETS_WDSEL:
        return c->resets_wdsel;
    case RESETS_DONE: /* some cycles later on the chip */
        return ~c->held_blocks & ALL_RESETS;
    }
    return no_register(p, "RESETS", reg);
}

static void resets_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg == RESETS_RESET)
        blocks_hold(p, c, put(c->held_blocks, value, how) & ALL_RESETS);
    else if (reg == RESETS_WDSEL)
        c->resets_wdsel = put(c->resets_wdsel, value, how) & ALL_RESETS;
    else if (reg != RESETS_DONE)
        no_register(p, "RESETS", reg);
}

static const block_kind resets_kind = {.read = resets_read, .write = resets_write};

/* ----------------------------------------------------------- registers of PSM */

enum { PSM_FRCE_ON = 0, PSM_FRCE_OFF = 4, PSM_WDSEL = 8, PSM_DONE = 12 };
#define PSM_ALL 0x1ffffffu
#define PSM_PROC1 BIT(24)

static uint32_t psm_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case PSM_FRCE_ON:
        return c->psm_on;
    case PSM_FRCE_OFF:
        return c->psm_off;
    case PSM_WDSEL:
        return c->psm_wdsel;
    case PSM_DONE:
        return PSM_ALL & ~c->psm_off;
    }
    return no_register(p, "PSM", reg);
}

static void psm_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg == PSM_FRCE_ON) {
        c->psm_on = put(c->psm_on, value, how) & PSM_ALL;
    } else if (reg == PSM_FRCE_OFF) {
        c->psm_off = put(c->psm_off, value, how) & PSM_ALL;
        if (c->psm_off & ~PSM_PROC1)
            refuse(p, "holding more than core 1 in reset (PSM_FRCE_OFF)");
    } else if (reg == PSM_WDSEL) {
        c->psm_wdsel = put(c->psm_wdsel, value, how) & PSM_ALL;
    } else if (reg != PSM_DONE) {
        no_register(p, "PSM", reg);
    }
}

static const block_kind psm_kind = {.read = psm_read, .write = psm_write};

/* -------------------------------------------------------- registers of POWMAN */

enum {
    POWMAN_BADPASSWD = 0x00,
    POWMAN_VREG_CTRL = 0x04,
    POWMAN_VREG_STS = 0x08,
    POWMAN_VREG = 0x0c,
    POWMAN_BOD = 0x1c,
    POWMAN_CHIP_RESET = 0x2c,
    POWMAN_WDSEL = 0x30,
    POWMAN_STATE = 0x38,
    POWMAN_SCRATCH0 = 0xb0,
    POWMAN_BOOT3 = 0xdc,
};
#define VREG_UNLOCK BIT(13)
#define VREG_NO_LIMIT BIT(8)

static uint32_t powman_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg >= POWMAN_SCRATCH0 && reg <= POWMAN_BOOT3)
        return c->powman.scratch[(reg - POWMAN_SCRATCH0) / 4];
    switch (reg) {
    case POWMAN_BADPASSWD:
        return c->powman.bad;
    case POWMAN_VREG_CTRL:
        return c->regulator.ctrl;
    case POWMAN_VREG_STS:
        return c->regulator.good ? BIT(4) : 0;
    case POWMAN_VREG:
        return c->regulator.vsel;
    case POWMAN_BOD:
        return 0xb1;
    case POWMAN_CHIP_RESET:
        return c->powman.reset & 0x1fff0000;
    case POWMAN_WDSEL:
        return c->powman.wdsel;
    case POWMAN_STATE:
        return 0xf;
    }
    refuse(p, "this register of POWMAN: only VREG, BOD, CHIP_RESET, WDSEL, STATE and the scratch registers are there;"
              " another");
    return 0;
}

static void powman_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg >= POWMAN_SCRATCH0 && reg <= POWMAN_BOOT3) { /* DS 6.4: 32 bits, without a password */
        uint32_t *word = &c->powman.scratch[(reg - POWMAN_SCRATCH0) / 4];
        *word = put(*word, value, how);
        return;
    }
    if (reg == POWMAN_BADPASSWD) {
        c->powman.bad &= ~value;
        return;
    }
    if (value >> 16 != 0x5afe) {
        nh_fault(p, "a register of POWMAN is written without the password 0x5afe in its upper half: it keeps its "
                    "value (DS 6.4)");
        c->powman.bad = 1;
        return;
    }
    value &= 0xffff;
    switch (reg) {
    case POWMAN_VREG_CTRL:
        c->regulator.ctrl = put(c->regulator.ctrl, value, how) | (c->regulator.ctrl & VREG_UNLOCK);
        break;
    case POWMAN_VREG:
        if (!(c->regulator.ctrl & VREG_UNLOCK)) {
            nh_fault(p, "POWMAN_VREG is written while it is locked (UNLOCK in POWMAN_VREG_CTRL, DS 6.3.2)");
            return;
        }
        value = put(c->regulator.vsel, value, how) & 0x1f2;
        if (value >> 4 > 15 && !(c->regulator.ctrl & VREG_NO_LIMIT))
            value = (value & 2) | 0xf0;
        if (value >> 4 > 15)
            nh_fault(p, "the core gets more than 1.3 V (POWMAN_VREG)");
        c->regulator.vsel = value;
        break;
    case POWMAN_CHIP_RESET:
        break; /* the flags for a double tap and for a rescue are never set here */
    case POWMAN_WDSEL:
        c->powman.wdsel = put(c->powman.wdsel, value, how) & 0x1111;
        break;
    case POWMAN_BOD:
        if (put(0xb1, value, how) != 0xb1)
            refuse(p, "another threshold of the brown-out detector (POWMAN_BOD)");
        break;
    default:
        powman_read(p, c, n, reg);
    }
}

static const block_kind powman_kind = {.read = powman_read, .write = powman_write};

/* ------------------------------------------------- SYSINFO, SYSCFG, BOOTRAM */

static uint32_t sysinfo_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case 0x00:
        return 0x30004927; /* stepping A3, DS 12.15.1 */
    case 0x04:
        return 1; /* QFN-60 */
    case 0x08:
        return BIT(1); /* a chip, not an FPGA */
    }
    return no_register(p, "SYSINFO", reg);
}

static void sysinfo_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)value, (void)how;
    sysinfo_read(p, c, n, reg);
}

static const block_kind sysinfo_kind = {.read = sysinfo_read, .write = sysinfo_write};

static void syscfg_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    memset(&c->syscfg, 0, sizeof c->syscfg);
    c->syscfg.debug = 6;
}

static uint32_t syscfg_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    const uint32_t words[] = {
        0, c->syscfg.bypass[0], c->syscfg.bypass[1], c->syscfg.debug, c->syscfg.memories, c->syscfg.aux};
    if (reg < sizeof words)
        return words[reg / 4];
    return no_register(p, "SYSCFG", reg);
}

static void syscfg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    value = put(syscfg_read(p, c, n, reg), value, how);
    if (reg == 0x04 || reg == 0x08) /* two cycles less of delay, which is left out here in any case */
        c->syscfg.bypass[reg / 8] = value;
    else if (reg == 0x0c)
        c->syscfg.debug = value & 14;
    else if (reg == 0x14)
        c->syscfg.aux = value & 0xff;
    else if (reg == 0x10 && value)
        refuse(p, "switching memories off (SYSCFG_MEMPOWERDOWN)");
}

static const block_kind syscfg_kind = {.read = syscfg_read, .write = syscfg_write, .reset = syscfg_reset};

enum { BOOTRAM_ONCE = 0x800, BOOTLOCK_STAT = 0x808, BOOTLOCK0 = 0x80c, BOOTLOCK_END = 0x82c };

static void bootram_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    memset(&c->boot, 0, sizeof c->boot);
    c->boot.locks = 0xff;
}

static uint32_t bootram_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    uint32_t word = 0;
    if (reg < sizeof c->boot.ram) {
        memcpy(&word, c->boot.ram + reg, 4);
    } else if (reg >= BOOTRAM_ONCE && reg < BOOTLOCK_STAT) {
        word = c->boot.once[reg >> 2 & 1];
    } else if (reg == BOOTLOCK_STAT) {
        word = c->boot.locks;
    } else if (reg >= BOOTLOCK0 && reg < BOOTLOCK_END) {
        word = c->boot.locks & BIT((reg - BOOTLOCK0) / 4);
        c->boot.locks &= ~word;
    } else {
        return no_register(p, "BOOTRAM", reg);
    }
    return word;
}

static void bootram_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg < sizeof c->boot.ram) {
        uint32_t word;
        memcpy(&word, c->boot.ram + reg, 4);
        word = put(word, value, how);
        memcpy(c->boot.ram + reg, &word, 4);
    } else if (reg >= BOOTRAM_ONCE && reg < BOOTLOCK_STAT) {
        c->boot.once[reg >> 2 & 1] |= value;
    } else if (reg == BOOTLOCK_STAT) {
        c->boot.locks = put(c->boot.locks, value, how) & 0xff;
    } else if (reg >= BOOTLOCK0 && reg < BOOTLOCK_END) {
        c->boot.locks |= BIT((reg - BOOTLOCK0) / 4);
    } else {
        no_register(p, "BOOTRAM", reg);
    }
}

static const block_kind bootram_kind = {.read = bootram_read, .write = bootram_write, .reset = bootram_reset};
