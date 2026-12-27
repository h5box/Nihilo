/* flash.c - the interface of the flash: its keys, erasing and programming (RM chapter 3). clock.c has its
 * wait states.
 *
 * What an operation leaves behind if a reset or a loss of the supply ends it is not guaranteed (RM 3.6).
 * So bits that are on their way stand there from its beginning, and what was asked for from its end;
 * the core cannot look in between.
 *
 * Left out and refused: option bytes, the OTP area, and 64 bits at a time, which need 8 V at a pin. */

enum {
    FLASH_ACR = 0x00,
    FLASH_KEYR = 0x04,
    FLASH_OPTKEYR = 0x08,
    FLASH_SR = 0x0c,
    FLASH_CR = 0x10,
    FLASH_OPTCR = 0x14,
};
/* FLASH_SR, RM 3.9.5 */
#define F_EOP BIT(0)
#define F_OPERR BIT(1)
#define F_PGPERR BIT(6)
#define F_PGSERR BIT(7)
#define F_FLAGS 0xf3u
#define F_BSY BIT(16)
/* FLASH_CR, RM 3.9.7 */
#define F_PG BIT(0)
#define F_SER BIT(1)
#define F_MER BIT(2)
#define F_SECTOR(cr) ((cr) >> 3 & 15)
#define F_PSIZE(cr) ((cr) >> 8 & 3)
#define F_STRT BIT(16)
#define F_EOPIE BIT(24)
#define F_ERRIE BIT(25)
#define F_LOCK BIT(31)
/* RM 3.9.10: as ST delivers the chip */
#define OPTIONS 0x0fffaaedu

/* RM table 5: twelve sectors */
enum { SECTORS = 12 };
static uint32_t sector_bytes(uint32_t n) {
    return n < 4 ? 0x4000 : n == 4 ? 0x10000 : 0x20000;
}
static uint32_t sector_at(uint32_t n) {
    return n < 4 ? n * 0x4000 : n == 4 ? 0x10000 : (n - 4) * 0x20000;
}

/* DS table 40, typical, by PSIZE. The times of a sector are those of its size. */
#define PROGRAM_TIME (16 * NH_US)
static nh_time erase_time(uint32_t bytes, uint32_t psize) {
    static const uint16_t ms[4][3] = {{400, 300, 250}, {1200, 700, 550}, {2000, 1300, 1000}, {16000, 11000, 8000}};
    return ms[bytes == 0x4000 ? 0 : bytes == 0x10000 ? 1 : bytes == 0x20000 ? 2 : 3][psize] * NH_MS;
}

static void flash_irq(nh_part *p, chip *c) {
    irq_line(p, c, IRQ_FLASH, c->flash.sr & (F_EOP | F_OPERR));
}

/* RM 3.6.6: a flag for the mistake, and a second one if somebody wants an interrupt for it */
static void flash_fails(nh_part *p, chip *c, uint32_t flag) {
    c->flash.sr |= flag | (c->flash.cr & F_ERRIE ? F_OPERR : 0);
    flash_irq(p, c);
}

/* RM table 13: how many bits at a time the supply allows */
static bool flash_powered(nh_part *p, const chip *c) {
    static const double least[3] = {1.8, 2.1, 2.7};
    uint32_t psize = F_PSIZE(c->flash.cr);
    if (psize == 3) {
        refuse(p, "writing the flash 64 bits at a time (PSIZE = 3 in FLASH_CR)");
        return false;
    }
    /* A reading of the supply in the middle of a step may be a little low. */
    if (nh_volts(p, PIN_VDD) < 0.99 * least[psize])
        nh_fault(p, "the flash is written %u bits at a time, which needs %.1f V (RM table 13)", 8u << psize,
                 least[psize]);
    if (hertz_of(c->rcc.hclk) < 1e6)
        nh_fault(p, "the flash is written with HCLK below 1 MHz (RM 3.6)");
    return true;
}

static void flash_starts(nh_part *p, chip *c, nh_time lasts) {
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

/* RM 3.6.3 */
static void flash_erases(nh_part *p, chip *c) {
    uint32_t cr = c->flash.cr, n = F_SECTOR(cr);
    if (!(cr & (F_SER | F_MER))) {
        nh_fault(p, "STRT in FLASH_CR without SER or MER does something unpredictable (RM 3.6.3)");
        return;
    }
    if (!(cr & F_MER) && n >= SECTORS) {
        nh_fault(p, "sector %u of the flash is to be erased, but there are only %u (RM 3.9.7)", (unsigned)n, SECTORS);
        return;
    }
    if (!flash_powered(p, c))
        return;
    c->flash.cr |= F_STRT;
    c->flash.at = cr & F_MER ? 0 : sector_at(n);
    c->flash.erasing = cr & F_MER ? FLASH_BYTES : sector_bytes(n);
    flash_wipes(p, c->flash.at, c->flash.erasing, false);
    nh_wears(p, FLASH_BASE + c->flash.at, c->flash.erasing, 10e3); /* NEND, DS8626 table 42 */
    flash_starts(p, c, erase_time(c->flash.erasing, F_PSIZE(cr)));
}

static bool flash_programs(const chip *c) {
    return c->flash.cr & F_PG;
}

/* RM 3.6.4: any bit may be programmed to 0 at any time. PGAERR never comes, for the core cuts an access that
 * crosses a boundary into pieces before. */
static void flash_store(nh_part *p, chip *c, uint32_t at, uint32_t value, int bytes) {
    if (c->flash.busy > c->now) {
        refuse(p, "writing the flash while it is busy, where the bus would stand still,");
        return;
    }
    if (!(c->flash.cr & F_PG) || c->flash.cr & (F_LOCK | F_SER | F_MER)) {
        if (!(c->flash.sr & F_PGSERR))
            nh_note(p, "a write to the flash at 0x%08x without PG in FLASH_CR does nothing but set PGSERR",
                    (unsigned)(FLASH_BASE + at));
        flash_fails(p, c, F_PGSERR);
        return;
    }
    if (!flash_powered(p, c))
        return;
    if (bytes != 1 << F_PSIZE(c->flash.cr)) {
        flash_fails(p, c, F_PGPERR);
        return;
    }
    uint32_t old = 0;
    nh_flash_load(p, FLASH_BASE + at, &old, (uint32_t)bytes);
    uint32_t torn = old & (value | rubbish(at));
    c->flash.at = at;
    c->flash.word = old & value;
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
    c->flash.cr &= ~F_STRT;
    if (c->flash.cr & F_EOPIE)
        c->flash.sr |= F_EOP;
    flash_irq(p, c);
}

/* --------------------------------------------------------------- registers */

static void flash_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->flash.acr = 0;
    c->flash.cr = F_LOCK;
}

static uint32_t flash_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0;
    stays(p, c, NEVER);
    switch (reg & ~3u) {
    case FLASH_ACR:
        value = c->flash.acr;
        break;
    case FLASH_KEYR:
    case FLASH_OPTKEYR:
        break;
    case FLASH_SR:
        value = c->flash.sr | (c->flash.busy > c->now ? F_BSY : 0);
        break;
    case FLASH_CR:
        value = c->flash.cr;
        break;
    case FLASH_OPTCR:
        value = OPTIONS;
        break;
    default:
        no_register(p, "the flash interface", reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

/* RM 3.6.1: two words in a row; anything else is a bus error and locks FLASH_CR until a reset. */
static void flash_key(nh_part *p, chip *c, uint32_t value) {
    static const uint32_t keys[2] = {0x45670123, 0xcdef89ab};
    if (c->flash.jammed || !(c->flash.cr & F_LOCK) || value != keys[c->flash.keys]) {
        nh_fault(p, "a wrong key for FLASH_CR, or one that is not needed, locks it until the next reset (RM 3.6.1)");
        c->flash.jammed = true;
        c->flash.cr |= F_LOCK;
        nh_cortex_refuses(p, c, blocks[B_FLASH].base + FLASH_KEYR, true);
        c->replan = true;
    } else if (++c->flash.keys == 2) {
        c->flash.keys = 0;
        c->flash.cr &= ~F_LOCK;
    }
}

static void flash_control(nh_part *p, chip *c, uint32_t value) {
    if (c->flash.busy > c->now) {
        refuse(p, "writing FLASH_CR while the flash is busy, where the bus would stand still,");
    } else if (c->flash.cr & F_LOCK) {
        nh_fault(p, "FLASH_CR is written while it is locked (RM 3.6.1)");
    } else {
        c->flash.cr = value & (F_LOCK | F_ERRIE | F_EOPIE | 0x37f);
        if (value & F_STRT)
            flash_erases(p, c);
    }
}

static void flash_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    switch (reg & ~3u) {
    case FLASH_ACR:
        value = merged(c->flash.acr, value, reg & 3, bytes);
        if ((value & BIT(11) && value & BIT(9)) || (value & BIT(12) && value & BIT(10)))
            nh_fault(p, "a cache of the flash is reset while it is on (RM 3.9.1)");
        c->flash.acr = value & 0x1f07;
        clocks_update(p, c);
        break;
    case FLASH_KEYR:
        flash_key(p, c, value);
        break;
    case FLASH_SR:
        c->flash.sr &= ~(value << 8 * (reg & 3) & F_FLAGS);
        flash_irq(p, c);
        break;
    case FLASH_CR:
        flash_control(p, c, merged(c->flash.cr, value, reg & 3, bytes));
        break;
    case FLASH_OPTKEYR:
    case FLASH_OPTCR:
        refuse(p, "writing the option bytes of the flash");
        break;
    default:
        no_register(p, "the flash interface", reg);
    }
}

static const block_kind flash_kind = {.read = flash_read, .write = flash_write, .reset = flash_reset};
