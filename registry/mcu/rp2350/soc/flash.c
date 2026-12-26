/* flash.c - QMI, the interface that reads the flash inside the chip, a W25Q16JV (DS 12.14 and 14.3).
 *
 * The functions of the ROM do the work (DS 5.4.8), and nor.c what they change in the flash. Meanwhile the core is in
 * the ROM and nobody can read the flash: an interrupt whose handler stands there, or a DMA channel that reads there,
 * ends in a bus error on the chip. QMI itself is modelled as far as the ROM and the SDK need it; its direct mode,
 * address translation and other formats than those of the ROM are left out. */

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

/* ------------------------------------- while the ROM erases and programs, see nor.c */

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

static void flash_unwatched(nh_part *p, const chip *c) {
    if (c->flash.watched)
        nh_flash_waits(p, 0);
}
