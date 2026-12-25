/* flash.c - the interface of the flash: its keys, erasing and programming (RM chapter 5, which is about
 * chips with one bank; chapter 3 about those with two, of which only the first is modelled). clock.c has its wait
 * states.
 *
 * What an operation leaves behind if a reset or a loss of the supply ends it is not guaranteed (RM
 * 5.3.5). So bits that are on their way stand there from its beginning, and what was asked for from its
 * end; the core cannot look in between. A real chip finds most of such double words by their ECC and
 * raises an NMI when one is read; that is left out. */

enum {
    FLASH_ACR = 0x00,
    FLASH_PDKEYR = 0x04, /* not in an STM32G0 */
    FLASH_KEYR = 0x08,
    FLASH_OPTKEYR = 0x0c,
    FLASH_SR = 0x10,
    FLASH_CR = 0x14,
    FLASH_ECCR = 0x18,
    FLASH_OPTR = 0x20,
};
/* FLASH_SR, RM 5.7.5 */
#define F_EOP BIT(0)
#define F_OPERR BIT(1)
#define F_PROGERR BIT(3)
#define F_PGAERR BIT(5)
#define F_SIZERR BIT(6)
#define F_PGSERR BIT(7)
#define F_ERRORS 0x3f8u
#define F_BSY BIT(16)
/* FLASH_CR, RM 5.7.6 */
#define F_PG BIT(0)
#define F_PER BIT(1)
#define F_MER BIT(2)
/* Erases that a page takes: NEND in table 47 of DS12589 (STM32G431), 48 of DS12288 (STM32G474) and 45 of DS12992
 * STM32G031, each at least 10 kcycles up to 105 °C. */
#define FLASH_CYCLES 10e3
#define F_PAGE(cr) ((cr) >> 3 & 127)
#define F_BKER BIT(11)
#define F_MER2 BIT(15)
#define F_STRT BIT(16)
#define F_FSTPG BIT(18)
#define F_EOPIE BIT(24)
#define F_ERRIE BIT(25)
#define F_OPTLOCK BIT(30)
#define F_LOCK BIT(31)
#ifdef CHIP_IS_G0
#define F_CFGBSY BIT(18) /* of FLASH_SR, RM0444 3.7.4: one word of two has come, or it is busy */
#define ACR_RESET 0x00040600u
#define ACR_PLAIN 0x00050f07u
#define ACR_EMPTY BIT(16)
/* RM0444 table 17: as ST delivers the chip */
#define OPTIONS 0xffffffaau
/* DS12992 table 44, typical */
#define PROGRAM_TIME (85 * NH_US)
#define ERASE_TIME (22 * NH_MS)
#define MASS_ERASE_TIME (22100 * NH_US)
#else
#define F_CFGBSY 0u
#define ACR_RESET 0x00040601u
#define ACR_PLAIN 0x00041f0fu
#define ACR_EMPTY 0u
/* RM 5.4.1, table 30: as ST delivers the chip */
#define OPTIONS 0xffeff8aau
/* DS table 46, typical */
#define PROGRAM_TIME (81700 * NH_NS)
#define ERASE_TIME (22020 * NH_US)
#define MASS_ERASE_TIME (22130 * NH_US)
#endif

static void flash_irq(nh_part *p, chip *c) {
    irq_line(p, c, IRQ_FLASH, c->flash.sr & (F_EOP | F_OPERR));
}

/* RM 5.3.7: a flag for the mistake, and a second one if somebody wants an interrupt for it */
static void flash_fails(nh_part *p, chip *c, uint32_t flag) {
    c->flash.sr |= flag | (c->flash.cr & F_ERRIE ? F_OPERR : 0);
    c->flash.half = false;
    flash_irq(p, c);
}

static void flash_starts(nh_part *p, chip *c, nh_time lasts) {
    if (c->pwr.range2)
        nh_fault(p, "the flash is written while the regulator is in range 2 (" CITE("5.3.5", "3.3.6") ")");
    c->flash.busy = c->now + lasts;
    wait_time(c, WAIT_FLASH, c->flash.busy);
    supply_current(p, c);
    nh_flash_waits(p, c->flash.busy); /* last: from here on the time of the core is that of the end */
}

/* Bytes from `at` on as erased, or as they are if that is broken off: some bits have become 1. */
static void flash_wipes(nh_part *p, uint32_t at, uint32_t bytes, bool done) {
    for (uint8_t page[FLASH_PAGE]; bytes; at += FLASH_PAGE, bytes -= FLASH_PAGE) {
        nh_flash_load(p, FLASH_BASE + at, page, FLASH_PAGE);
        for (uint32_t i = 0; i < FLASH_PAGE; i++)
            page[i] = done ? 0xff : (uint8_t)(page[i] | rubbish(at + i));
        nh_flash_store(p, FLASH_BASE + at, page, FLASH_PAGE);
    }
}

/* RM 5.3.6 */
static void flash_erases(nh_part *p, chip *c) {
    uint32_t cr = c->flash.cr, what = cr & (F_PER | F_MER);
    if (!what) {
        nh_fault(p, "STRT in FLASH_CR without PER or MER1 does something unpredictable (" CITE("5.7.6", "3.7.5") ")");
        return;
    }
    if (c->flash.sr & F_ERRORS || what == (F_PER | F_MER) || cr & F_PG) {
        flash_fails(p, c, F_PGSERR);
        return;
    }
    if (what == F_PER && F_PAGE(cr) * FLASH_PAGE >= FLASH_BYTES) {
        nh_fault(p,
                 "page %u of the flash is to be erased, but there are only %u (" CITE("tables 7 and 31", "table 9") ")",
                 (unsigned)F_PAGE(cr), (unsigned)(FLASH_BYTES / FLASH_PAGE));
        return;
    }
    c->flash.cr |= F_STRT;
    c->flash.erases = what == F_PER ? F_PAGE(cr) * FLASH_PAGE : 0;
    c->flash.erasing = what == F_PER ? FLASH_PAGE : FLASH_BYTES;
    flash_wipes(p, c->flash.erases, c->flash.erasing, false);
    nh_wears(p, FLASH_BASE + c->flash.erases, c->flash.erasing, FLASH_CYCLES);
    flash_starts(p, c, what == F_PER ? ERASE_TIME : MASS_ERASE_TIME);
}

/* RM 5.3.7: a double word, in two words, the lower one first */
static void flash_store(nh_part *p, chip *c, uint32_t at, uint32_t value, int bytes) {
    if (!block_on(c, B_FLASH)) {
        nh_fault(p, "the flash is written while the clock of its interface is off (" CITE("7.2.17", "5.2.17") ")");
        return;
    }
    if (c->flash.busy > c->now) {
        nh_fault(p, "the flash is written while it is busy, see BSY in FLASH_SR (" CITE("5.3.7", "3.3.8") ")");
        return;
    }
    if (c->flash.sr & F_ERRORS || (c->flash.cr & (F_PG | F_PER | F_MER)) != F_PG) {
        flash_fails(p, c, F_PGSERR);
    } else if (bytes != 4) {
        flash_fails(p, c, F_SIZERR);
    } else if (at != (c->flash.half ? c->flash.at + 4 : at & ~7u)) {
        flash_fails(p, c, F_PGAERR);
    } else if (!c->flash.half) {
        c->flash.half = true;
        c->flash.at = at;
        c->flash.word[0] = value;
    } else {
        uint32_t *word = c->flash.word, old[2], torn[2];
        c->flash.half = false;
        word[1] = value;
        nh_flash_load(p, FLASH_BASE + c->flash.at, old, 8);
        if ((old[0] & old[1]) != ~0u && (word[0] | word[1])) {
            flash_fails(p, c, F_PROGERR);
            return;
        }
        for (uint32_t i = 0; i < 2; i++)
            torn[i] = old[i] & (word[i] | rubbish(c->flash.at + i));
        nh_flash_store(p, FLASH_BASE + c->flash.at, torn, 8);
        c->flash.erasing = 0;
        flash_starts(p, c, PROGRAM_TIME);
    }
}

static void flash_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (c->flash.erasing)
        flash_wipes(p, c->flash.erases, c->flash.erasing, true);
    else
        nh_flash_store(p, FLASH_BASE + c->flash.at, c->flash.word, 8);
    c->flash.busy = 0;
    c->flash.cr &= ~F_STRT;
    /* RM 5.7.5: the flag only comes with its interrupt, although RM 5.3.7 asks to look at it. */
    if (c->flash.cr & F_EOPIE)
        c->flash.sr |= F_EOP;
    flash_irq(p, c);
    supply_current(p, c);
}

/* --------------------------------------------------------------- registers */

static void flash_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->flash.acr = ACR_RESET | (c->empty ? ACR_EMPTY : 0);
    c->flash.cr = F_LOCK | F_OPTLOCK;
}

static uint32_t flash_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0;
    stays(p, c, NEVER);
    switch (reg & ~3u) {
    case FLASH_ACR:
        value = c->flash.acr;
        break;
    case FLASH_SR:
        value = c->flash.sr | (c->flash.busy > c->now ? F_BSY | F_CFGBSY : c->flash.half ? F_CFGBSY : 0);
        break;
    case FLASH_CR:
        value = c->flash.cr;
        break;
    case FLASH_PDKEYR:
    case FLASH_KEYR:
    case FLASH_OPTKEYR:
    case FLASH_ECCR:
        break;
    case FLASH_OPTR:
        value = OPTIONS;
        break;
    default:
        no_register(p, "the flash interface", reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

/* RM 5.3.5: two words in a row; anything else is a bus error and locks FLASH_CR until a reset. */
static void flash_key(nh_part *p, chip *c, uint32_t value) {
    static const uint32_t keys[2] = {0x45670123, 0xcdef89ab};
    if (c->flash.jammed || !(c->flash.cr & F_LOCK) || value != keys[c->flash.keys]) {
        nh_fault(p, "a wrong key for FLASH_CR, or one that is not needed, locks it until the next reset (" CITE(
                        "5.3.5", "3.3.6") ")");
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
    if (c->flash.busy > c->now || (F_CFGBSY && c->flash.half)) {
        nh_fault(p, "FLASH_CR is written while the flash is busy, see BSY in FLASH_SR (" CITE("5.3.5", "3.3.6") ")");
    } else if (c->flash.cr & F_LOCK) {
        nh_fault(p, "FLASH_CR is written while it is locked (" CITE("5.3.5", "3.3.6") ")");
    } else if (value & F_FSTPG) {
        refuse(p, "fast programming of the flash (FSTPG in FLASH_CR)");
    } else if (value & (BIT(17) | BIT(27) | BIT(28))) {
        refuse(p, "writing option bytes and a securable area of the flash (FLASH_CR)");
    } else if (FLASH_BANKS > 1 && value & (F_BKER | F_MER2)) {
        refuse(p, "the second bank of the flash (BKER and MER2 in FLASH_CR)");
    } else {
        /* RDERRIE is of no use: no area is protected against reading.
         * OPTLOCK (bit 30) is set-only (`rs`, RM 5.7.6 / RM0444 3.7.5): writing 0 is a no-op
         * because option bytes can only be unlocked through FLASH_OPTKEYR. */
        c->flash.cr = (value & (F_LOCK | F_EOPIE | F_ERRIE | BIT(26) | 0x3ff)) | F_OPTLOCK;
        if (!(value & F_PG))
            c->flash.half = false;
        if (value & F_STRT)
            flash_erases(p, c);
    }
}

static void flash_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    switch (reg & ~3u) {
    case FLASH_ACR:
        value = merged(c->flash.acr, value, reg & 3, bytes);
        if (value & (BIT(13) | BIT(14)))
            refuse(p, "the flash in power-down (RUN_PD and SLEEP_PD in FLASH_ACR)");
        if ((value & BIT(11) && value & BIT(9)) || (value & BIT(12) && value & BIT(10)))
            nh_fault(p, "a cache of the flash is reset while it is on (" CITE("5.7.1", "3.7.1") ")");
        c->flash.acr = value & ACR_PLAIN;
        if (ACR_EMPTY)
            c->empty = value & ACR_EMPTY;
#ifndef CHIP_IS_G0
        if (value & BIT(11)) /* ICRST */
            memset(&c->cache, 0, sizeof c->cache);
        if (value & BIT(12)) /* DCRST */
            memset(&c->data_cache, 0, sizeof c->data_cache);
#endif
        clocks_update(p, c);
        break;
    case FLASH_KEYR:
        flash_key(p, c, value);
        break;
    case FLASH_SR:
        c->flash.sr &= ~(value << 8 * (reg & 3));
        flash_irq(p, c);
        break;
    case FLASH_CR:
        flash_control(p, c, merged(c->flash.cr, value, reg & 3, bytes));
        break;
    case FLASH_ECCR:
        if (value & BIT(24))
            refuse(p, "errors that the ECC of the flash finds (FLASH_ECCR)");
        break;
    case FLASH_PDKEYR:
    case FLASH_OPTKEYR:
    case FLASH_OPTR:
        refuse(p, "writing option bytes of the flash and its power-down");
        break;
    default:
        no_register(p, "the flash interface", reg);
    }
}

static const block_kind flash_kind = {.read = flash_read, .write = flash_write, .reset = flash_reset};
