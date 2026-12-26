/* loader.c - what stands between the program and the flash: the table of its pages (TRM 3.3.3), the registers of the
 * cache, and the program in the ROM that loads another one from the start of the flash (TRM 7.2.1).
 *
 * The manual leaves the registers of the cache out; the names are those of Espressif's soc/extmem_reg.h. What an image
 * looks like is in the ESP-IDF Programming Guide, "App Image Format"; what the ROM says of it and leaves behind was
 * seen in Espressif's emulator, which runs the true one. */

/* ------------------------------------------------------------ the pages */

#define PAGE_TABLE 0x600c5000u
#define PAGE_NONE BIT(8) /* an entry that shows nothing */
enum { PAGE_BYTES = 64 << 10 };

/* Offsets / 4 */
enum {
    CACHE_CTRL,
    CACHE_CTRL1,
    CACHE_LOCK = 0x1c / 4,
    CACHE_SYNC = 0x28 / 4,
    CACHE_PRELOAD = 0x34 / 4,
    CACHE_AUTOLOAD = 0x40 / 4,
    CACHE_IBUS_FIRST = 0x54 / 4,
    CACHE_ILG_ENA = 0x78 / 4,
    CACHE_ILG_CLR,
    CACHE_ILG_ST,
    CACHE_ACS_ENA,
    CACHE_ACS_CLR,
    CACHE_ACS_ST,
    CACHE_STATE = 0xb0 / 4,
    CACHE_FREEZE = 0xcc / 4,
};
#define CACHE_ON BIT(0)
#define CACHE_SHUT 3u /* bit 0 the bus of instructions, bit 1 that of data */
#define CACHE_FROZEN BIT(0)
#define CACHE_FREEZE_DONE BIT(2)

static const reg cache_regs[] = {
    {CACHE_CTRL, 1, PLAIN, 0, CACHE_ON, "EXTMEM_ICACHE_CTRL_REG"},
    {CACHE_CTRL1, 1, PLAIN, CACHE_SHUT, CACHE_SHUT, "EXTMEM_ICACHE_CTRL1_REG"},
    {CACHE_LOCK, 1, PLAIN, 4, 0, "EXTMEM_ICACHE_LOCK_CTRL_REG"},
    {CACHE_SYNC, 1, PLAIN, 2, 0, "EXTMEM_ICACHE_SYNC_CTRL_REG"},
    {CACHE_PRELOAD, 1, PLAIN, 2, 0, "EXTMEM_ICACHE_PRELOAD_CTRL_REG"},
    {CACHE_AUTOLOAD, 1, PLAIN, 8, 0, "EXTMEM_ICACHE_AUTOLOAD_CTRL_REG"},
    /* Requests for an interrupt when a program goes wrong with the cache. Most of what they tell is a fault here, so
     * none comes. */
    {CACHE_ILG_ENA, 1, PLAIN, 0, 0x1a3, "EXTMEM_CACHE_ILG_INT_ENA_REG"},
    {CACHE_ILG_CLR, 1, ACTS, 0, 0x1a3, "EXTMEM_CACHE_ILG_INT_CLR_REG"},
    {CACHE_ILG_ST, 1, PLAIN, 0, 0, "EXTMEM_CACHE_ILG_INT_ST_REG"},
    {CACHE_ACS_ENA, 1, PLAIN, 0, 0x3f, "EXTMEM_CORE0_ACS_CACHE_INT_ENA_REG"},
    {CACHE_ACS_CLR, 1, ACTS, 0, 0x3f, "EXTMEM_CORE0_ACS_CACHE_INT_CLR_REG"},
    {CACHE_ACS_ST, 1, PLAIN, 0, 0, "EXTMEM_CORE0_ACS_CACHE_INT_ST_REG"},
    {CACHE_STATE, 1, PLAIN, 1, 0, "EXTMEM_CACHE_STATE_REG"},
    {CACHE_FREEZE, 1, PLAIN, 0, 3 | CACHE_FREEZE_DONE, "EXTMEM_ICACHE_FREEZE_REG"},
};

static bool flash_shown(const chip *c) {
    return c->extmem[CACHE_CTRL] & CACHE_ON && (c->extmem[CACHE_CTRL1] & CACHE_SHUT) != CACHE_SHUT &&
           !(c->extmem[CACHE_FREEZE] & CACHE_FROZEN);
}

/* The page of the flash that an entry shows, or NH_NO_PAGE. Both windows show the same. */
static uint16_t page_shown(const chip *c, uint32_t n) {
    uint32_t entry = c->table[n];
    return flash_shown(c) && !(entry & PAGE_NONE) && entry < SEEN_PAGES ? (uint16_t)entry : NH_NO_PAGE;
}

/* The runtime knows as many addresses as the flash has bytes. The table has entries for twice as many: what is read
 * there comes through bus_read(), and code does not run there. */
static void pages_changed(nh_part *p, chip *c) {
    for (uint32_t n = 0; n < SEEN_PAGES; n++)
        c->pages[n] = page_shown(c, n);
    nh_core_maps(p, c->pages, SEEN_PAGES);
}

static void table_wrote(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes) {
    uint32_t n = (addr - PAGE_TABLE) / 4;
    if (bytes != 4) {
        nh_fault(p, "the table of pages takes whole words only");
        return;
    }
    c->table[n] = value & 0x1ff;
    pages_changed(p, c);
}

static void cache_empty(chip *c) {
    memset(&c->cache, 0, sizeof c->cache);
    c->lines_before = 0;
}

static void cache_wrote(nh_part *p, chip *c, uint32_t at) {
    uint32_t *r = c->extmem;
    if (at == CACHE_FREEZE)
        r[at] = (r[at] & 3) | (r[at] & CACHE_FROZEN ? CACHE_FREEZE_DONE : 0);
    if (r[CACHE_CTRL] & CACHE_ON && (r[CACHE_CTRL1] & CACHE_SHUT) - 1 < 2)
        nh_note_once(p, "one of the two buses to the cache is shut (EXTMEM_ICACHE_CTRL1_REG): nothing is stopped by it "
                        "here, a real chip would raise an interrupt");
    pages_changed(p, c);
}

/* As the ROM has them for a program that runs where it lies, or for a loader */
static void pages_reset(nh_part *p, chip *c, bool straight) {
    c->extmem[CACHE_CTRL] = CACHE_ON;
    c->extmem[CACHE_CTRL1] = 0;
    for (uint32_t n = 0; n < TABLE_PAGES; n++)
        c->table[n] = straight ? n : PAGE_NONE;
    pages_changed(p, c);
}

/* Where the flash holds what is seen at an address of its windows, or a number beyond its end */
static uint32_t flash_place(const chip *c, uint32_t addr) {
    uint32_t at = addr >> 24 == FLASH_CODE >> 24 ? addr - FLASH_CODE : addr - FLASH_DATA;
    uint32_t page = at < TABLE_PAGES * PAGE_BYTES ? page_shown(c, at / PAGE_BYTES) : NH_NO_PAGE;
    return page == NH_NO_PAGE ? ~0u : page * PAGE_BYTES + at % PAGE_BYTES;
}
static bool in_windows(uint32_t addr) {
    return addr - FLASH_CODE < TABLE_PAGES * PAGE_BYTES || addr - FLASH_DATA < TABLE_PAGES * PAGE_BYTES;
}

/* Why nothing is seen at an address of the windows */
static const char *unseen(const chip *c) {
    return !(c->extmem[CACHE_CTRL] & CACHE_ON)          ? "the cache is off"
           : c->extmem[CACHE_FREEZE] & CACHE_FROZEN     ? "the cache is frozen"
           : (c->extmem[CACHE_CTRL1] & 3) == CACHE_SHUT ? "both buses to the cache are shut"
                                                        : "the table of pages shows none there";
}

/* ------------------------------------------------- the loader in the ROM */

enum { IMAGE_MAGIC = 0xe9, IMAGE_HEAD = 24, IMAGE_SEGMENTS = 16 };
/* The last digit of the frequency: 40, 26, 20 or 80 MHz */
static uint32_t image_clock(uint32_t head) {
    uint32_t code = head >> 24 & 15;
    return code < 3 ? code + 2 : 1;
}

enum { ROM_TEXT = 1200 /* what it says of 16 segments at most */ };

/* What ESP-IDF finds in the RAM of the ROM: rom_spiflash_legacy_data in esp32c3.rom.ld, and the structure in its
 * esp_rom_spiflash.h */
enum { ROM_FLASH_DATA = 0x3fcdfff0, ROM_FLASH_CHIP = 0x3fcdf5c0 };
/* The stack that the loader gets, and an address in the ROM where it came from */
enum { ROM_STACK = 0x3fcde560, ROM_CALLER = 0x4004a296 };

static uint32_t image_word(nh_part *p, uint32_t at) {
    uint8_t bytes[4] = {0};
    if (at <= FLASH_BYTES - 4)
        nh_flash_load(p, FLASH_CODE + at, bytes, 4);
    return assemble(bytes, 4);
}

static bool flash_has_image(nh_part *p) {
    return (image_word(p, 0) & 0xff) == IMAGE_MAGIC;
}

static void hex_text(char *text, uint32_t value) {
    int n = 2, shift = 28;
    text[0] = '0', text[1] = 'x';
    while (shift && !(value >> shift))
        shift -= 4;
    for (; shift >= 0; shift -= 4)
        text[n++] = "0123456789abcdef"[value >> shift & 15];
    text[n] = 0;
}

static void says(char *text, const char *more) {
    strncat(text, more, ROM_TEXT - strlen(text) - 1);
}
static void says_hex(char *text, uint32_t value) {
    char digits[11];
    hex_text(digits, value);
    says(text, digits);
}

/* Copies the segments to where they say and writes what the ROM says of them. NULL, or what is wrong. */
static const char *image_loads(nh_part *p, chip *c, char *text) {
    static const char *const modes[] = {"QIO", "QOUT", "DIO", "DOUT", "FAST READ", "SLOW READ"};
    uint32_t head = image_word(p, 0), entry = image_word(p, 4), at = IMAGE_HEAD;
    uint32_t mode = head >> 16 & 0xff, count = head >> 8 & 0xff;
    uint8_t sum = 0xef;
    if (count > IMAGE_SEGMENTS)
        return "says that it has more than 16 segments";
    if (mode >= sizeof modes / sizeof modes[0])
        return "wants the flash read in a mode that the ROM does not know";
    text[0] = 0;
    says(text, "SPIWP:0xee\r\nmode:");
    says(text, modes[mode]);
    char divider[] = ", clock div:0\r\n";
    divider[sizeof divider - 4] = (char)('0' + image_clock(head));
    says(text, divider);
    for (uint32_t n = 0; n < count; n++) {
        uint32_t to = image_word(p, at), bytes = image_word(p, at + 4);
        at += 8;
        if (bytes > RAM_BYTES || at + bytes > FLASH_BYTES)
            return "has a segment that is longer than the RAM or the flash";
        uint8_t *there = memory(c, to, bytes ? (int)bytes : 1);
        if (!there)
            return "has a segment for an address that is not in the RAM";
        nh_flash_load(p, FLASH_CODE + at, there, bytes);
        for (uint32_t i = 0; i < bytes; i++)
            sum ^= there[i];
        at += bytes;
        says(text, "load:");
        says_hex(text, to);
        says(text, ",len:");
        says_hex(text, bytes);
        says(text, "\r\n");
    }
    if ((image_word(p, at | 15) & 0xff) != sum)
        return "does not have the checksum that belongs to its segments";
    says(text, "entry ");
    says_hex(text, entry);
    says(text, "\r\n");
    c->loaded = entry;
    return NULL;
}

/* SPI0 as the header asks. For two lines it is as ESP-IDF sets it afterwards; no chip was asked what its ROM leaves
 * there after an image, only that it leaves less after a direct start. */
static void image_sets_flash(nh_part *p, chip *c) {
    uint32_t head = image_word(p, 0), mode = head >> 16 & 0xff, div = image_clock(head), *r = c->spi0;
    static const struct {
        uint32_t ctrl, dummies;
        uint8_t command;
    } ways[] = {
        {MEM_FASTRD | BIT(24), 6, 0xeb},  {MEM_FASTRD | BIT(20), 8, 0x6b}, {MEM_FASTRD | MEM_DIO, 4, 0xbb},
        {MEM_FASTRD | MEM_DUAL, 8, 0x3b}, {MEM_FASTRD, 8, 0x0b},           {0, 0, 0x03},
    };
    r[MEM_CTRL] = MEM_WP | MEM_DUMMY_OUT | MEM_Q_POL | MEM_D_POL | ways[mode].ctrl;
    r[MEM_CLOCK] = div == 1 ? MEM_SYSCLK : (div - 1) << 16 | (div / 2 - 1) << 8 | (div - 1);
    r[MEM_USER] = 0xc0 | (ways[mode].dummies ? MEM_USR_DUMMY : 0);
    r[MEM_USER1] = 23u << 26 | (ways[mode].dummies ? ways[mode].dummies - 1 : 0);
    r[MEM_USER2] = 7u << 28 | ways[mode].command;
    nh_core_cache(p, &c->cache, sizeof c->cache, line_cycles(c));
    wait_for(c, WAIT_SPI0, c->now); /* whether that can be modelled */
    c->spi1[MEM_CLOCK] = r[MEM_CLOCK];
}

/* Its text is longer than the FIFO, and the ROM waits for room. */
static void image_speaks(nh_part *p, chip *c) {
    uart *u = &c->uarts[0];
    char text[ROM_TEXT];
    const char *wrong = image_loads(p, c, text);
    if (wrong) {
        nh_fault(p,
                 "the image at the start of the flash %s, so the ROM does not start it. Give the one file that "
                 "`idf.py merge-bin` writes, with the loader at 0x0",
                 wrong);
        return;
    }
    while (text[c->said] && u->tx_count < FIFO_BYTES - 1)
        uart_puts(p, c, 0, (uint8_t)text[c->said++]);
    uart_irqs(c, 0);
    if (text[c->said]) {
        wait_for(c, WAIT_START, c->now + 16 * frame_time(u));
        return;
    }
    c->boot = RUNNING;
    image_sets_flash(p, c);
    pages_reset(p, c, false);
    c->cpu.x[RA] = ROM_CALLER;
    c->cpu.x[SP] = ROM_STACK;
    rom_leaves(p, c, c->loaded);
}
