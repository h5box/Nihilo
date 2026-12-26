/* nor.c - what a program changes in the flash that it runs from, a W25Q16JV, through the functions of the ROM.
 *
 * What an operation leaves that has lost its supply is not guaranteed. So bits that are on their way stand there from
 * its beginning, and what was asked for from its end. That the cache still holds what the flash has lost is not
 * noticed. */

/* W25Q16JV, Revision H, 9.6: typical times */
#define PAGE_TIME (400 * NH_US)
#define SECTOR_TIME (45 * NH_MS)
#define BLOCK_TIME (150 * NH_MS)
enum { FLASH_PAGE = 256, FLASH_SECTOR = 4096, FLASH_BLOCK = 65536 };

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
    flash_unwatched(p, c);
    memset(&c->flash, 0, sizeof c->flash);
}
