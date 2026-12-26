/* rom.c - the ROM as a program sees it (DS 2.8.3).
 *
 * Nothing of it is here. A program finds a function by asking the ROM for it, so the model gives out addresses at which
 * nothing stands, and does what the function would do when the core arrives at one. Functions that it cannot do are
 * found as well, and are refused when they are called. */

/* DS 2.8.3.1; the version is that of the silicon B2. */
#define ROM_MAGIC 0x0301754du
/* All that these addresses have to do with the real ones is that they lie within the ROM. */
enum { ROM_TABLE = 0x3000, ROM_DATA_TABLE = 0x3400, ROM_LOOKUP = 0x3800, ROM_FUNCTIONS = 0x3810 };

static uint32_t rom_read(nh_part *p, chip *c, uint32_t addr, int bytes) {
    static const uint32_t start[] = {ROM_MAGIC, ROM_TABLE | ROM_DATA_TABLE << 16, ROM_LOOKUP | 1};
    if (addr >= 0x10 && addr + (uint32_t)bytes <= 0x1a)
        return assemble((const uint8_t *)start + (addr - 0x10), bytes);
    if (c->held && addr < 8) /* the core that starts, see begins() */
        return c->start[addr / 4];
    nh_fault(p, "the ROM is read at 0x%04x, and the model knows only what stands from 0x10 to 0x19", (unsigned)addr);
    nh_cortex_refuses(p, c, addr, false);
    return 0;
}

/* What a function gets stands in the registers, and its answer goes to the first of them. It returns how many cycles
 * it takes, as a real one has shown (rom_ in examples/truth/records/rp2040-exact-silicon-b2.txt); DS table 165 has one
 * less. */
static uint32_t popcount(nh_part *p, chip *c) {
    (void)p;
    uint32_t *r = c->core.cpu.x;
    r[0] = (uint32_t)__builtin_popcount(r[0]);
    return 21;
}
static uint32_t reversed(nh_part *p, chip *c) {
    (void)p;
    uint32_t *r = c->core.cpu.x, v = 0;
    for (int i = 0; i < 32; i++)
        v |= (r[0] >> i & 1) << (31 - i);
    r[0] = v;
    return 23;
}
static uint32_t zeros_above(nh_part *p, chip *c) {
    (void)p;
    uint32_t *r = c->core.cpu.x;
    bool any = r[0];
    r[0] = any ? (uint32_t)__builtin_clz(r[0]) : 32;
    return any ? 13 : 11;
}
static uint32_t zeros_below(nh_part *p, chip *c) {
    (void)p;
    uint32_t *r = c->core.cpu.x;
    bool any = r[0];
    r[0] = any ? (uint32_t)__builtin_ctz(r[0]) : 32;
    return any ? 14 : 12;
}

/* What the four functions take has been measured with 0, 1, 4, 16, 64 and 256 bytes; between these it is ESTIMATED as
 * on two straight lines, one below 16 bytes and one from there on. */
static uint32_t memory_takes(uint32_t bytes, uint32_t few, uint32_t each_quarter, uint32_t many, uint32_t sixteen) {
    return bytes < 16 ? few + bytes * each_quarter / 4 : many + bytes * sixteen / 16;
}
static void fill_bytes(nh_part *p, chip *c) {
    const uint32_t *r = c->core.cpu.x;
    for (uint32_t i = 0; i < r[2]; i++)
        bus_write(p, c, r[0] + i, r[1] & 0xff, 1);
}
static void copy_bytes(nh_part *p, chip *c) {
    const uint32_t *r = c->core.cpu.x;
    for (uint32_t i = 0; i < r[2]; i++)
        bus_write(p, c, r[0] + i, bus_read(p, c, r[1] + i, 1), 1);
}
static uint32_t fill_memory(nh_part *p, chip *c) {
    fill_bytes(p, c);
    return memory_takes(c->core.cpu.x[2], 12, 8, 38, 8);
}
static uint32_t fill_words(nh_part *p, chip *c) {
    fill_bytes(p, c);
    return memory_takes(c->core.cpu.x[2], 22, 1, 29, 8);
}
static uint32_t copy_memory(nh_part *p, chip *c) {
    copy_bytes(p, c);
    return memory_takes(c->core.cpu.x[2], 12, 16, 36, 13);
}
static uint32_t copy_words(nh_part *p, chip *c) {
    copy_bytes(p, c);
    return memory_takes(c->core.cpu.x[2], 12, 16, 24, 13);
}

/* The ROM starts the chip again with its watchdog, which spares the oscillators, and shows its drive then. */
static uint32_t to_usb_boot(nh_part *p, chip *c) {
    c->to_drive = true;
    c->psm_wdsel = PSM_WITHOUT_OSCILLATORS;
    ask_reset(c, HAD_WATCHDOG);
    (void)p;
    return CALL_CYCLES;
}

/* program_flash_generic.c of its source. The registers are written as the ROM writes them. */
#define SS_CTRL_AT (0x40018000u + SS_CTRL)
#define SSI_AT(reg) (0x18000000u + (reg))
enum { COMMAND_CLOCK = 6 }; /* cycles of clk_sys for one of the flash */

static uint32_t connects(nh_part *p, chip *c) {
    uint32_t both = BIT(R_IO_QSPI) | BIT(R_PADS_QSPI), held = c->held_blocks & ~both;
    blocks_hold(p, c, held | both);
    blocks_hold(p, c, held);
    for (uint32_t i = 0; i < 6; i++)
        bus_write(p, c, 0x40018004 + 8 * i, 0, 4);
    return CALL_CYCLES;
}

static bool flash_connected(nh_part *p, const chip *c) {
    if (!(c->held_blocks & (BIT(R_IO_QSPI) | BIT(R_PADS_QSPI))) && !(c->qspi.ctrl[SS_CTRL / 8] & 0x1f))
        return true;
    nh_fault(p, "a function of the ROM works at the flash, but its pads are not connected to it: "
                "connect_internal_flash() comes first (DS 2.8.3.1.3)");
    return false;
}

static uint32_t exit_xip(nh_part *p, chip *c) {
    if (!flash_connected(p, c))
        return CALL_CYCLES;
    bus_write(p, c, SSI_AT(SSI_SSIENR), 0, 4);
    bus_write(p, c, SSI_AT(SSI_BAUDR), COMMAND_CLOCK, 4);
    bus_write(p, c, SSI_AT(SSI_CTRLR0), 7u << 16, 4);
    bus_write(p, c, SSI_AT(SSI_SER), 1, 4);
    bus_write(p, c, SSI_AT(SSI_SSIENR), 1, 4);
    bus_write(p, c, SS_CTRL_AT, 0, 4);
    memset(&c->memory, 0, sizeof c->memory);
    /* two waits of 2048 rounds, and 80 clocks of the flash */
    return 2 * 2048 * 3 + 80 * COMMAND_CLOCK;
}

static uint32_t flush_cache(nh_part *p, chip *c) {
    if (!flash_connected(p, c))
        return CALL_CYCLES;
    xip_flush(p, c);
    bus_write(p, c, SS_CTRL_AT, c->qspi.ctrl[SS_CTRL / 8] & ~0x300u, 4);
    return 1024 + CALL_CYCLES; /* DS 2.6.3.2 */
}

static uint32_t enter_cmd_xip(nh_part *p, chip *c) {
    bus_write(p, c, SSI_AT(SSI_SSIENR), 0, 4);
    bus_write(p, c, SSI_AT(SSI_CTRLR0), 31u << 16 | 3u << 8, 4);
    bus_write(p, c, SSI_AT(SSI_SPI), (uint32_t)READ_DATA << 24 | 2u << 8 | 6u << 2, 4);
    bus_write(p, c, SSI_AT(SSI_SSIENR), 1, 4);
    return CALL_CYCLES;
}

/* Whether a command gets to the flash */
static bool flash_listens(nh_part *p, chip *c) {
    if (!flash_connected(p, c))
        return false;
    if (c->ssi.on && ssi_frames(c) == FRF_STANDARD && (c->ssi.ctrlr0 >> 16 & 31) == 7 && !c->memory.continuous) {
        c->command_div = (uint8_t)c->ssi.baud;
        return true;
    }
    nh_fault(p, "a function of the ROM erases or programs the flash while SSI is set to run a program from it: "
                "flash_exit_xip() comes first (DS 2.8.3.1.3)");
    return false;
}
static uint32_t range_erase(nh_part *p, chip *c) {
    const uint32_t *r = c->core.cpu.x;
    bool blocks = r[2] == FLASH_BLOCK && (r[3] & 0xff) == 0xd8;
    if (!blocks && !(r[2] == FLASH_SECTOR && (r[3] & 0xff) == 0x20) && r[1] >= r[2])
        refuse(p, "flash_range_erase() of the ROM with another block than 64 KB by D8h or 4 KB by 20h");
    return flash_listens(p, c) && flash_begins(p, c, true, r[0], 0, r[1], blocks) ? LATER : CALL_CYCLES;
}
static uint32_t range_program(nh_part *p, chip *c) {
    const uint32_t *r = c->core.cpu.x;
    return flash_listens(p, c) && flash_begins(p, c, false, r[0], r[1], r[2], false) ? LATER : CALL_CYCLES;
}

static const struct {
    char code[3];
    const char *name;
    uint32_t (*does)(nh_part *p, chip *c);
} functions[] = {
    {"P3", "popcount32", popcount},
    {"R3", "reverse32", reversed},
    {"L3", "clz32", zeros_above},
    {"T3", "ctz32", zeros_below},
    {"MS", "memset", fill_memory},
    {"S4", "memset4", fill_words},
    {"MC", "memcpy", copy_memory},
    {"C4", "memcpy44", copy_words},
    {"UB", "reset_to_usb_boot", to_usb_boot},
    {"DT", "debug_trampoline", NULL},
    {"DE", "debug_trampoline_end", NULL},
    {"WV", "wait_for_vector", NULL},
    {"IF", "connect_internal_flash", connects},
    {"EX", "flash_exit_xip", exit_xip},
    {"RE", "flash_range_erase", range_erase},
    {"RP", "flash_range_program", range_program},
    {"FC", "flash_flush_cache", flush_cache},
    {"CX", "flash_enter_cmd_xip", enter_cmd_xip},
};
enum { FUNCTIONS = sizeof functions / sizeof functions[0] };

/* rom_table_lookup(), which gets a table and a code */
static uint32_t rom_lookup(nh_part *p, uint32_t table, uint32_t code) {
    if (table == ROM_DATA_TABLE) {
        refuse(p, "the data of the ROM: its tables of functions for floating point, its copyright and its revision");
        return 0;
    }
    if (table != ROM_TABLE) {
        nh_fault(p, "the ROM is asked for a function in a table at 0x%08x, where none is (DS 2.8.3)", (unsigned)table);
        return 0;
    }
    for (uint32_t n = 0; n < FUNCTIONS; n++)
        if (code == ((uint32_t)functions[n].code[0] | (uint32_t)functions[n].code[1] << 8))
            return (ROM_FUNCTIONS + 4 * n) | 1;
    return 0;
}
