/* flash.c - what a program changes in the flash inside the chip, a W25Q16JV (DS 14.3), and QMI, the interface that
 * reads it (DS 12.14).
 *
 * The functions of the ROM do the work (DS 5.4.8). Meanwhile the core is in the ROM and nobody can read the flash: an
 * interrupt whose handler stands there, or a DMA channel that reads there, ends in a bus error on the chip. QMI
 * itself is modelled as far as the ROM and the SDK need it; its direct mode, address translation and other
 * formats than those of the ROM are left out. That the cache still holds what the flash has lost is not noticed.
 *
 * What an operation leaves that has lost its supply is not guaranteed. So bits that are on their way stand there from
 * its beginning, and what was asked for from its end. */

/* W25Q16JV, Revision H, 9.6: typical times */
#define PAGE_TIME (400 * NH_US)
#define SECTOR_TIME (45 * NH_MS)
#define BLOCK_TIME (150 * NH_MS)
enum { FLASH_PAGE = 256, FLASH_SECTOR = 4096, FLASH_BLOCK = 65536 };

/* native_generic_flash.h of the ROM: a clock for every flash, and the one with which its search begins */
enum { SLOW_CLOCK = 12, FIRST_CLOCK = 3 };
/* The formats that flash_select_xip_read_mode() knows, varm_generic_flash.c: commands 03h, 0Bh, BBh and EBh */
enum { MODES = 4, FIRST_MODE = 3 };
static const struct {
    uint32_t rfmt, rcmd, clocks; /* clocks: from select to select, for the 8 bytes of a line */
} modes[MODES] = {
    {0x00001000, 0x03, 8 + 24 + 64},
    {0x00021000, 0x0b, 8 + 24 + 8 + 64},
    {0x00009154, 0xbb, 8 + 12 + 4 + 32},
    {0x000492a8, 0xeb, 8 + 6 + 2 + 4 + 16},
};

/* What stands where in the RAM that the ROM keeps for itself; only the SDK's way through it is known. */
enum { SETUP_AT = 0, SETUP_BYTES = 256, DEVINFO_AT = 0x3f0 };
/* DS 5.4.8.5: 16 MB at the first select line, nothing at the second one */
#define DEVINFO 0x0c00u

enum {
    QMI_DIRECT_CSR = 0,
    QMI_M0_TIMING = 0x0c,
    QMI_M0_RCMD = 0x14,
    QMI_M0_WFMT = 0x18,
    QMI_M1_TIMING = 0x20,
    QMI_ATRANS0 = 0x34,
    QMI_END = 0x54,
};

/* ----------------------------------------------------------------- reading */

static void flash_forget_lines(nh_part *p, chip *c) {
    memset(&c->lines, 0, sizeof c->lines);
    uint32_t div = c->qmi[QMI_M0_TIMING / 4] & 0xff, fill = modes[c->read_mode].clocks * (div ? div : 256);
    if (fill > NH_FILL_MAX) {
        nh_fault(p,
                 "QMI reads the flash with a clock so slow that a line of the cache takes %u cycles of clk_sys; the "
                 "model knows at most %u",
                 (unsigned)fill, NH_FILL_MAX);
        fill = NH_FILL_MAX;
    }
    nh_core_cache(p, &c->lines, sizeof c->lines, fill);
}

static void flash_mode(nh_part *p, chip *c, uint32_t mode, uint32_t div) {
    c->read_mode = (uint8_t)mode;
    c->command_div = (uint8_t)div;
    /* COOLDOWN 1, PAGEBREAK at 1024, MIN_DESELECT 7, RXDELAY 2 */
    uint32_t timing = 1u << 30 | 2u << 28 | 7u << 12 | 2u << 8 | (div & 0xff);
    for (int k = 0; k < 2; k++) {
        uint32_t *window = &c->qmi[(k ? QMI_M1_TIMING : QMI_M0_TIMING) / 4];
        window[0] = timing, window[1] = modes[mode].rfmt, window[2] = modes[mode].rcmd;
    }
    flash_forget_lines(p, c);
}

/* As the ROM leaves it all for a program that it has found with its first try. The function for the program that
 * wants this again is no code here but a mark that cannot be taken for some, see flash_setup_called(). */
static void flash_boots(nh_part *p, chip *c) {
    static const uint32_t resets[] = {[QMI_M0_WFMT / 4] = 0x1000, 0xa002, [QMI_M1_TIMING / 4 + 3] = 0x1000, 0xa002};
    memset(c->qmi, 0, sizeof c->qmi);
    memcpy(c->qmi, resets, sizeof resets);
    for (uint32_t i = 0; i < 8; i++)
        c->qmi[QMI_ATRANS0 / 4 + i] = 0x04000000 | (i & 3) << 10;
    flash_mode(p, c, FIRST_MODE, FIRST_CLOCK);
    for (uint32_t i = 0; i < SETUP_BYTES; i += 4) {
        uint32_t mark = 0xde00de00u | i / 4; /* UDF, which nobody writes as code */
        memcpy(c->boot.ram + SETUP_AT + i, &mark, 4);
    }
    uint32_t info = DEVINFO;
    memcpy(c->boot.ram + DEVINFO_AT, &info, 4);
}

/* The SDK copies that function to RAM and calls it there. */
static bool flash_setup_called(nh_part *p, chip *c) {
    uint32_t mark = 0xde00de00u, at = c->core.cpu.pc;
    if (at - RAM_BASE > RAM_BYTES - SETUP_BYTES || memcmp(c->ram + (at - RAM_BASE), &mark, 4) ||
        memcmp(c->ram + (at - RAM_BASE), c->boot.ram + SETUP_AT, SETUP_BYTES))
        return false;
    flash_mode(p, c, FIRST_MODE, FIRST_CLOCK);
    nh_cortex_returns(p, c, CALL_CYCLES);
    return true;
}

/* A write to the space of XIP that looks after the cache, DS 4.4.1.1. Without a memory that is written through it there
 * is nothing to clean. All lines go at once where the program names one after the other. */
static void flash_maintains(nh_part *p, chip *c, uint32_t addr) {
    uint32_t what = addr & 7, line = addr >> 3 & 0x7ff;
    if (what == 7)
        refuse(p, "a line of the XIP cache that is pinned");
    else if (what == 2 || (what == 0 && !line))
        flash_forget_lines(p, c);
    else if (what > 3)
        nh_fault(p, "0x%08x names no way to look after the XIP cache (DS 4.4.1.1)", (unsigned)addr);
}

/* ---------------------------------------------------------------- writing */

/* Bytes of the operation under way as they are at its end or, before that, broken off */
static void flash_changes(nh_part *p, chip *c, bool done) {
    uint8_t piece[FLASH_PAGE];
    for (uint32_t k = 0; k < c->flash.now; k += sizeof piece) {
        uint32_t at = c->flash.at + k;
        nh_flash_load(p, FLASH_BASE + at, piece, sizeof piece);
        for (uint32_t i = 0; i < sizeof piece; i++) {
            uint8_t chance = done ? 0 : (uint8_t)(rubbish(at + i) >> 8);
            if (c->flash.erases)
                piece[i] |= done ? 0xff : chance;
            else
                piece[i] &= c->flash.data[i] | chance;
        }
        nh_flash_store(p, FLASH_BASE + at, piece, sizeof piece);
    }
}

/* The next page, sector or block */
static uint32_t flash_step(const chip *c, uint32_t at, uint32_t left) {
    if (!c->flash.erases)
        return FLASH_PAGE;
    return c->flash.blocks && !(at % FLASH_BLOCK) && left >= FLASH_BLOCK ? FLASH_BLOCK : FLASH_SECTOR;
}
static nh_time flash_time(const chip *c, uint32_t step) {
    uint64_t clocks = 8 * (4 + (c->flash.erases ? 0 : FLASH_PAGE));
    return clocks * c->command_div * c->clk.period[CLK_SYS] / 1000 + (step == FLASH_PAGE     ? PAGE_TIME
                                                                      : step == FLASH_SECTOR ? SECTOR_TIME
                                                                                             : BLOCK_TIME);
}

static void flash_goes_on(nh_part *p, chip *c) {
    c->flash.now = flash_step(c, c->flash.at, c->flash.left);
    if (!c->flash.erases)
        for (uint32_t i = 0; i < FLASH_PAGE; i++)
            c->flash.data[i] = (uint8_t)bus_read(p, c, c->flash.from + i, 1);
    flash_changes(p, c, false);
    wait_time(c, WAIT_FLASH, c->now + flash_time(c, c->flash.now));
}

/* Begins what a function of the ROM was called for. False: there is nothing to do, or nothing that can be done. */
static bool flash_begins(nh_part *p, chip *c, bool erases, uint32_t at, uint32_t from, uint32_t bytes, bool blocks) {
    uint32_t unit = erases ? FLASH_SECTOR : FLASH_PAGE;
    if (at % unit || bytes % unit) {
        nh_fault(p, "the flash is %s by %u bytes from 0x%06x on: both have to be multiples of %u (DS 5.4.8.10)",
                 erases ? "erased" : "programmed", (unsigned)bytes, (unsigned)at, (unsigned)unit);
        return false;
    }
    if (at > FLASH_BYTES || bytes > FLASH_BYTES - at) {
        nh_fault(p, "the flash is %s from 0x%06x to 0x%06x, but it ends at 0x%06x", erases ? "erased" : "programmed",
                 (unsigned)at, (unsigned)(at + bytes), FLASH_BYTES);
        return false;
    }
    if (!erases && from - RAM_BASE > RAM_BYTES - bytes) {
        nh_fault(p,
                 "the flash is programmed with what stands at 0x%08x: it has to be in RAM, for the flash cannot be "
                 "read meanwhile (DS 5.4.8.10)",
                 (unsigned)from);
        return false;
    }
    if (c->flash.now) {
        nh_fault(p, "an interrupt erases or programs the flash while that still does so");
        return false;
    }
    if (!bytes)
        return false;
    c->flash.erases = erases, c->flash.blocks = blocks;
    c->flash.at = at, c->flash.left = bytes, c->flash.from = from;
    c->flash.until = c->now;
    for (uint32_t k = 0, step; k < bytes; k += step) {
        step = flash_step(c, at + k, bytes - k);
        c->flash.until += flash_time(c, step);
    }
    flash_goes_on(p, c);
    return true;
}

/* An interrupt has taken the core out of the ROM: from now on the runtime notices whether it needs the flash. */
static void flash_watches(nh_part *p, chip *c) {
    if (!c->flash.now || c->flash.watched)
        return;
    c->flash.watched = true;
    nh_flash_waits(p, c->flash.until);
}
/* It is back, or the flash is ready. */
static void flash_watched(nh_part *p, chip *c) {
    if (!c->flash.watched)
        return;
    c->flash.watched = false;
    if (!c->core.cpu.flash_until)
        nh_fault(p, "an interrupt needs the flash while that erases or programs: a bus error on the chip. Its handler, "
                    "and all that this uses, has to stand in RAM, or interrupts are switched off meanwhile");
    nh_flash_waits(p, 0);
}

static void flash_due(nh_part *p, chip *c, int n) {
    (void)n;
    flash_changes(p, c, true);
    c->flash.at += c->flash.now;
    c->flash.from += c->flash.now;
    c->flash.left -= c->flash.now;
    if (c->flash.left) {
        flash_goes_on(p, c);
        return;
    }
    c->flash.now = 0;
    flash_watched(p, c);
    rom_done(p, c);
}

/* What a reset does. The flash has none of its own and ends the step that it is at, unless its supply has gone. */
static void flash_breaks(nh_part *p, chip *c, bool supply) {
    if (c->flash.now && !supply)
        flash_changes(p, c, true);
    wait_time(c, WAIT_FLASH, NH_NEVER);
    if (c->flash.watched)
        nh_flash_waits(p, 0);
    memset(&c->flash, 0, sizeof c->flash);
}

/* -------------------------------------------------------------- registers */

static uint32_t qmi_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg < QMI_M0_TIMING || reg >= QMI_END) {
        if (reg >= QMI_END)
            return no_register(p, "XIP_QMI", reg);
        refuse(p, "the direct mode of QMI (DIRECT_CSR, DIRECT_TX, DIRECT_RX)");
        return 0;
    }
    stays(p, c, NEVER);
    return c->qmi[reg / 4];
}

/* With nothing at the second select line its registers are free for everybody. */
static void qmi_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    uint32_t was = qmi_read(p, c, n, reg);
    if (reg < QMI_M0_TIMING || reg >= QMI_END)
        return;
    value = put(was, value, how);
    if (value == was)
        return;
    if (reg > QMI_M0_TIMING && (reg <= QMI_M0_RCMD || reg >= QMI_ATRANS0)) {
        refuse(p, reg < QMI_ATRANS0 ? "a format of its own for reading the flash (QMI_M0_RFMT, QMI_M0_RCMD)"
                                    : "the address translation of QMI (ATRANS)");
        return;
    }
    c->qmi[reg / 4] = value;
    if (reg == QMI_M0_TIMING) {
        /* DS 14.3 */
        double hertz = hertz_of(c->clk.period[CLK_SYS]) / (value & 0xff ? value & 0xff : 256);
        if (hertz > 133e6 + 1e3)
            nh_fault(p, "QMI reads the flash with %.0f MHz, and 133 MHz are its limit (DS 14.3)", hertz / 1e6);
        flash_forget_lines(p, c);
    }
}

static const block_kind qmi_kind = {.read = qmi_read, .write = qmi_write};

/* The pads to the flash keep the settings of the ROM. */
static uint32_t qspi_pads_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    static const uint16_t held[] = {0, 0x56, 0x56, 0x56, 0x5a, 0x5a, 0x5a};
    if (reg / 4 >= sizeof held / sizeof held[0])
        return no_register(p, "PADS_QSPI", reg);
    stays(p, c, NEVER);
    return held[reg / 4];
}
static void qspi_pads_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    uint32_t was = qspi_pads_read(p, c, n, reg);
    if (put(was, value, how) != was)
        refuse(p, "another setting of the pads to the flash (PADS_QSPI)");
}

static const block_kind qspi_pads_kind = {.read = qspi_pads_read, .write = qspi_pads_write};
