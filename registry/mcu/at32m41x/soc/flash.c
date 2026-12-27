/* flash.c - the interface of the flash: its keys, erasing and programming (RM chapter 5). clock.c has its
 * wait states.
 *
 * What an operation leaves behind if a reset or a loss of the supply ends it is not said. So bits that are on their
 * way stand there from its beginning, and what was asked for from its end; the core, which waits meanwhile (RM 5.2),
 * cannot look in between.
 *
 * Left out and refused: the user system data, the OTP memory, the security library, the boot memory as an extension and
 * the calculation of a checksum. */

enum {
    FLASH_PSR = 0x00,
    FLASH_UNLOCK = 0x04,
    FLASH_USD_UNLOCK = 0x08,
    FLASH_STS = 0x0c,
    FLASH_CTRL = 0x10,
    FLASH_ADDR = 0x14,
    FLASH_USD = 0x1c,
    FLASH_EPPS = 0x20,
    SLIB_STS0 = 0x74,
    SLIB_STS1 = 0x78,
    SLIB_MISC_STS = 0x80,
};
/* FLASH_STS, RM 5.9.4 */
#define F_OBF BIT(0)
#define F_PRGMERR BIT(2)
#define F_EPPERR BIT(4)
#define F_ODF BIT(5)
/* FLASH_CTRL, RM 5.9.5 */
#define F_FPRGM BIT(0)
#define F_SECERS BIT(1)
#define F_BANKERS BIT(2)
#define F_USD (BIT(4) | BIT(5))
#define F_ERSTR BIT(6)
#define F_OPLK BIT(7)
#define F_ERRIE BIT(10)
#define F_ODFIE BIT(12)

enum { SECTOR_BYTES = 0x400 }; /* RM table 5-1 */
/* DS table 18, typical. A word is taken to last as long as a byte. */
#define PROGRAM_TIME (60 * NH_US)
#define SECTOR_TIME (6600 * NH_US)
#define MASS_TIME (8200 * NH_US)

static void flash_irq(nh_part *p, chip *c) {
    uint32_t s = c->flash.sts, r = c->flash.ctrl;
    irq_line(p, c, IRQ_FLASH, (r & F_ODFIE && s & F_ODF) || (r & F_ERRIE && s & (F_PRGMERR | F_EPPERR)));
}

static void flash_starts(nh_part *p, chip *c, nh_time lasts) {
    if (!oscillator_ready(c, O_HSI))
        nh_fault(p, "the flash is written while HICK is off, which it needs for that (RM 5.2)");
    c->flash.busy = c->now + lasts;
    wait_time(c, WAIT_FLASH, c->flash.busy);
    nh_flash_waits(p, c->flash.busy);
}

/* Bytes from `at` on as erased, or as they are if that is broken off: some bits have become 1. */
static void flash_wipes(nh_part *p, uint32_t at, uint32_t bytes, bool done) {
    for (uint8_t piece[NH_PAGE_BYTES]; bytes; at += sizeof piece, bytes -= (uint32_t)sizeof piece) {
        nh_flash_load(p, FLASH_BASE + at, piece, sizeof piece);
        for (uint32_t i = 0; i < sizeof piece; i++)
            piece[i] = done ? 0xff : (uint8_t)(piece[i] | rubbish(at + i));
        nh_flash_store(p, FLASH_BASE + at, piece, sizeof piece);
    }
}

/* RM 5.2.2 */
static void flash_erases(nh_part *p, chip *c) {
    uint32_t what = c->flash.ctrl & (F_SECERS | F_BANKERS), at = c->flash.addr - FLASH_BASE;
    if (what != F_SECERS && what != F_BANKERS) {
        nh_fault(p, "ERSTR in FLASH_CTRL needs one of SECERS and BANKERS beside it (RM 5.2.2)");
        return;
    }
    if (what == F_SECERS && at >= FLASH_BYTES) {
        if (c->flash.addr >> 16 == 0x1fff)
            refuse(p, "erasing the boot memory");
        else
            nh_fault(p, "there is no sector of the flash at 0x%08x (FLASH_ADDR, RM table 5-1)",
                     (unsigned)c->flash.addr);
        return;
    }
    c->flash.ctrl |= F_ERSTR;
    c->flash.at = what == F_BANKERS ? 0 : at / SECTOR_BYTES * SECTOR_BYTES;
    c->flash.erasing = what == F_BANKERS ? FLASH_BYTES : SECTOR_BYTES;
    flash_wipes(p, c->flash.at, c->flash.erasing, false);
    nh_wears(p, FLASH_BASE + c->flash.at, c->flash.erasing, 100e3); /* NEND, DS table 19 */
    flash_starts(p, c, what == F_BANKERS ? MASS_TIME : SECTOR_TIME);
}

static bool flash_programs(const chip *c) {
    return c->flash.ctrl & F_FPRGM;
}

/* RM 5.2.3: only what is erased takes other data than zeros. Whether all bits of the address decide, or those that are
 * written, is not said: those that are written. */
static void flash_store(nh_part *p, chip *c, uint32_t at, uint32_t value, int bytes) {
    if (c->flash.busy > c->now) {
        refuse(p, "writing the flash while it is busy, where the bus would stand still,");
        return;
    }
    if (c->flash.ctrl & F_OPLK || !(c->flash.ctrl & F_FPRGM)) {
        nh_fault(
            p,
            "the flash is written at 0x%08x without FPRGM in an unlocked FLASH_CTRL (RM 5.2.3): it keeps what it has",
            (unsigned)(FLASH_BASE + at));
        return;
    }
    uint32_t old = 0, all = lanes(bytes);
    nh_flash_load(p, FLASH_BASE + at, &old, (uint32_t)bytes);
    if (old != all && value & all) {
        c->flash.sts |= F_PRGMERR;
        flash_irq(p, c);
        return;
    }
    uint32_t torn = old & (value | rubbish(at));
    c->flash.at = at;
    c->flash.word = value;
    c->flash.wide = (uint8_t)bytes;
    c->flash.erasing = 0;
    nh_flash_store(p, FLASH_BASE + at, &torn, (uint32_t)bytes);
    flash_starts(p, c, PROGRAM_TIME);
}

static void flash_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (c->flash.erasing)
        flash_wipes(p, c->flash.at, c->flash.erasing, true);
    else
        nh_flash_store(p, FLASH_BASE + c->flash.at, &c->flash.word, c->flash.wide);
    c->flash.busy = 0;
    c->flash.ctrl &= ~F_ERSTR;
    c->flash.sts |= F_ODF;
    flash_irq(p, c);
}

/* --------------------------------------------------------------- registers */

static void flash_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->flash.psr = 0x1f0;
    c->flash.ctrl = F_OPLK;
}

/* The keys and settings of what is refused, RM table 5-6 */
static bool flash_left_out(uint32_t reg) {
    return reg == FLASH_USD_UNLOCK || (reg >= 0x7c && reg <= 0x8c) || (reg >= 0x160 && reg <= 0x170);
}

static uint32_t flash_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n, (void)bytes;
    stays(p, c, NEVER);
    switch (reg) {
    case FLASH_PSR:
        return c->flash.psr;
    case FLASH_UNLOCK:
    case FLASH_USD_UNLOCK:
    case FLASH_ADDR:
    case SLIB_MISC_STS:
        return 0;
    case FLASH_STS:
        return c->flash.sts | (c->flash.busy > c->now ? F_OBF : 0);
    case FLASH_CTRL:
        return c->flash.ctrl;
    case FLASH_USD:
        return 0x03fffffc;
    case SLIB_STS0:
        return 0x00ff0000;
    case FLASH_EPPS:
    case SLIB_STS1:
        return ~0u;
    }
    if (!flash_left_out(reg))
        no_register(p, "the flash interface", reg);
    return 0;
}

/* RM 5.2.1: two words in a row; anything else is a bus error and locks FLASH_CTRL until a reset. */
static void flash_key(nh_part *p, chip *c, uint32_t value) {
    static const uint32_t keys[2] = {0x45670123, 0xcdef89ab};
    if (c->flash.jammed || !(c->flash.ctrl & F_OPLK) || value != keys[c->flash.keys]) {
        nh_fault(p, "a wrong key for FLASH_CTRL, or one that is not needed, locks it until the next reset (RM 5.2.1)");
        c->flash.jammed = true;
        c->flash.ctrl |= F_OPLK;
        nh_cortex_refuses(p, c, blocks[B_FLASH].base + FLASH_UNLOCK, true);
        c->replan = true;
    } else if (++c->flash.keys == 2) {
        c->flash.keys = 0;
        c->flash.ctrl &= ~F_OPLK;
    }
}

static void flash_control(nh_part *p, chip *c, uint32_t value) {
    if (c->flash.busy > c->now) {
        refuse(p, "writing FLASH_CTRL while the flash is busy");
    } else if (c->flash.ctrl & F_OPLK) {
        nh_fault(p, "FLASH_CTRL is written while it is locked (RM 5.2.1)");
    } else if (value & F_USD) {
        refuse(p, "writing the user system data of the flash");
    } else {
        c->flash.ctrl = value & (F_ODFIE | F_ERRIE | F_OPLK | F_BANKERS | F_SECERS | F_FPRGM);
        flash_irq(p, c);
        if (value & F_ERSTR)
            flash_erases(p, c);
    }
}

static void flash_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (bytes != 4) {
        nh_fault(p, "the registers of the flash take only accesses of 32 bits (RM 5.9)");
        return;
    }
    switch (reg) {
    case FLASH_PSR: /* the flags follow the bits below them */
        c->flash.psr = (value & 0x157) | (value & 0x50) << 1;
        clocks_update(p, c);
        break;
    case FLASH_UNLOCK:
        flash_key(p, c, value);
        break;
    case FLASH_STS:
        c->flash.sts &= ~value;
        flash_irq(p, c);
        break;
    case FLASH_CTRL:
        flash_control(p, c, value);
        break;
    case FLASH_ADDR:
        c->flash.addr = value;
        break;
    default:
        if (flash_left_out(reg))
            refuse(p, "the user system data, the security library and the checksum of the flash");
        else
            no_register(p, "the flash interface", reg);
    }
}

static const block_kind flash_kind = {.read = flash_read, .write = flash_write, .reset = flash_reset};
