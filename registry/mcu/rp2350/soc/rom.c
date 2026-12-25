/* rom.c - the ROM as a program sees it (DS 5.4).
 *
 * Nothing of it is here. A program finds a function by asking the ROM for it, so the model gives out addresses
 * at which nothing stands, and does what the function would do when the core arrives at one. Functions that it cannot
 * do are found as well, and are refused when they are called.
 */

/* DS table 464; the version is that of the silicon A4. */
#define ROM_MAGIC 0x0402754du
enum { LATER = 0 };     /* a function says so that is ready when it calls rom_done() */
enum { AT_ONCE = 200 }; /* cycles after which others may want to know what the core does meanwhile */
/* Within the part of the ROM for Arm; that is all that these addresses have to do with the real ones. */
enum { ROM_TABLE = 0x3000, ROM_LOOKUP = 0x4000, ROM_FUNCTIONS = 0x4010, ROM_DEVINFO = 0x4100 };
#define BOOTRAM_BASE 0x400e0000u
/* DS 5.4.1 and boot/bootrom_constants.h of the SDK: whose functions are asked for */
enum { FOR_ARM_SECURE = 4, FOR_ARM_OTHER = 16, FOR_DATA = 64 };

static uint32_t rom_read(nh_part *p, chip *c, uint32_t addr, int bytes) {
    static const uint32_t start[] = {ROM_MAGIC, ROM_TABLE | (ROM_LOOKUP | 1) << 16};
    if (addr >= 0x10 && addr + (uint32_t)bytes <= 0x18)
        return assemble((const uint8_t *)start + (addr - 0x10), bytes);
    if (addr == ROM_DEVINFO && bytes == 4)
        return BOOTRAM_BASE + DEVINFO_AT;
    nh_fault(p, "the ROM is read at 0x%04x, and the model knows only what stands from 0x10 to 0x17", (unsigned)addr);
    nh_cortex_refuses(p, c, addr, false);
    return 0;
}

/* DS 5.4.8. What a function gets stands in the registers, and its answer goes to the first of them. It returns how
 * many cycles it takes. */
static uint32_t state_reset(nh_part *p, chip *c) {
    (void)p;
    if (c->core.cpu.x[0] & 4) /* STATE_RESET_GLOBAL_STATE gives all boot locks back */
        c->boot.locks = 0xff;
    return CALL_CYCLES;
}

/* Of what it can tell the model knows the package and the number of the chip, for which cores the chip has started, and
 * how: normally, from the slot 0 of its flash, for want of a table of partitions. The word with the diagnosis stays 0.
 * The names are those of the ROM's source, and so are the errors. */
enum {
    CHIP_INFO = 1,
    CPU_INFO = 4,
    BOOT_INFO = 0x40,
    KNOWN_INFO = 0x45,
    ALL_INFO = 0x5f,
    BAD_ALIGNMENT = -11,
    BUFFER_TOO_SMALL = -13
};
enum { NOT_PERMITTED = -4, INVALID_ARG = -5, INVALID_ADDRESS = -10, LOCK_REQUIRED = -19 };
#define SLOT_0 0xfeu
static uint32_t get_sys_info(nh_part *p, chip *c) {
    uint32_t *r = c->core.cpu.x, to = r[0], room = r[1], flags = r[2] & ALL_INFO, out[9] = {flags}, n = 1;
    if (flags & ~(uint32_t)KNOWN_INFO)
        refuse(p, "what get_sys_info() of the ROM tells about its OTP memory and its random number");
    flags &= KNOWN_INFO;
    out[0] = flags;
    if (flags & CHIP_INFO) { /* QFN60; and a number that the factory draws by lot, here any that differs in a chain */
        out[n++] = 1;
        out[n++] = 0x5eed0000u + (uint32_t)nh_node(p);
        out[n++] = 0x4e49484cu;
    }
    if (flags & CPU_INFO)
        out[n++] = 0;
    if (flags & BOOT_INFO) {
        out[n] = SLOT_0 << 16 | SLOT_0;
        n += 4;
    }
    if (to % 4 || n > room) {
        r[0] = (uint32_t)(to % 4 ? BAD_ALIGNMENT : BUFFER_TOO_SMALL);
        return CALL_CYCLES;
    }
    for (uint32_t i = 0; i < n; i++)
        bus_write(p, c, to + 4 * i, out[i], 4);
    r[0] = n;
    return CALL_CYCLES;
}

/* DS 5.4.8.3 and the following. The pads to the flash are always connected here. */
static uint32_t connects(nh_part *p, chip *c) {
    (void)p, (void)c;
    return CALL_CYCLES;
}
static uint32_t enter_cmd_xip(nh_part *p, chip *c) {
    flash_mode(p, c, 0, SLOW_CLOCK);
    return CALL_CYCLES;
}
/* varm_generic_flash.c: two waits of 50 us at 92 MHz, and 84 clocks of the flash */
static uint32_t exit_xip(nh_part *p, chip *c) {
    enter_cmd_xip(p, c);
    return 2 * 50 * 92 + 84 * SLOW_CLOCK;
}
static uint32_t select_mode(nh_part *p, chip *c) {
    uint32_t *r = c->core.cpu.x;
    if (r[0] >= MODES)
        nh_fault(p, "flash_select_xip_read_mode() of the ROM knows no mode %u (DS 5.4.8.7)", (unsigned)r[0]);
    else
        flash_mode(p, c, r[0], r[1] & 0xff);
    return CALL_CYCLES;
}
/* ESTIMATE: a store and a jump for each line of the cache */
static uint32_t flush_cache(nh_part *p, chip *c) {
    flash_forget_lines(p, c);
    return 2048 * 4;
}
static uint32_t range_erase(nh_part *p, chip *c) {
    uint32_t *r = c->core.cpu.x;
    bool blocks = r[2] == FLASH_BLOCK && (r[3] & 0xff) == 0xd8;
    if (!blocks && !(r[2] == FLASH_SECTOR && (r[3] & 0xff) == 0x20) && r[1] >= r[2])
        refuse(p, "flash_range_erase() of the ROM with another block than 64 KB by D8h or 4 KB by 20h");
    return flash_begins(p, c, true, r[0], 0, r[1], blocks) ? LATER : CALL_CYCLES;
}
static uint32_t range_program(nh_part *p, chip *c) {
    uint32_t *r = c->core.cpu.x;
    return flash_begins(p, c, false, r[0], r[1], r[2], false) ? LATER : CALL_CYCLES;
}
/* With the address translation as it is after a start */
static uint32_t to_storage(nh_part *p, chip *c) {
    (void)p;
    uint32_t *r = c->core.cpu.x;
    if (r[0] - FLASH_BASE >= 0x2000000)
        r[0] = (uint32_t)INVALID_ADDRESS;
    return CALL_CYCLES;
}

/* DS 5.4.8.8, varm_checked_flash.c. Without a table of partitions everything is permitted. */
static uint32_t flash_op(nh_part *p, chip *c) {
    enum { RUNTIME = 1, SECURITY = 0x300, OP = 0x70000, ERASE = 0, PROGRAM = 0x10000, READ = 0x20000 };
    uint32_t *r = c->core.cpu.x, flags = r[0], at = r[1] - FLASH_BASE, bytes = r[2], to = r[3], op = flags & OP;
    uint32_t unit = op == ERASE ? FLASH_SECTOR : op == PROGRAM ? FLASH_PAGE : 1;
    int wrong = 0;
    if ((flags & RUNTIME) && (at > 0x2000000 || bytes > 0x2000000 - at))
        wrong = INVALID_ADDRESS;
    else if ((c->boot.locks & (BIT(7) | BIT(1))) == BIT(1))
        wrong = LOCK_REQUIRED;
    else if (flags & ~(uint32_t)(RUNTIME | SECURITY | OP) || !(flags & SECURITY) || op > READ)
        wrong = INVALID_ARG;
    else if (at >= 0x2000000 || bytes > 0x2000000 - at)
        wrong = NOT_PERMITTED;
    else if (at % unit || bytes % unit)
        wrong = BAD_ALIGNMENT;
    r[0] = (uint32_t)wrong;
    if (wrong)
        return CALL_CYCLES;
    if (op != READ)
        return flash_begins(p, c, op == ERASE, at, to, bytes, false) ? LATER : CALL_CYCLES;
    if (at > FLASH_BYTES || bytes > FLASH_BYTES - at) {
        nh_fault(p, "flash_op() of the ROM reads %u bytes from 0x%06x on, but the flash ends at 0x%06x",
                 (unsigned)bytes, (unsigned)at, FLASH_BYTES);
        return CALL_CYCLES;
    }
    for (uint32_t i = 0; i < bytes; i++)
        bus_write(p, c, to + i, bus_read(p, c, FLASH_BASE + at + i, 1), 1);
    return CALL_CYCLES + (bytes + 7) / 8 * c->core.cpu.fill;
}

static const struct {
    char code[3];
    const char *name;
    uint32_t (*does)(nh_part *p, chip *c);
} functions[] = {
    {"AB", "pick_ab_partition", NULL},
    {"CI", "chain_image", NULL},
    {"CX", "flash_enter_cmd_xip", enter_cmd_xip},
    {"EB", "explicit_buy", NULL},
    {"EX", "flash_exit_xip", exit_xip},
    {"FA", "flash_runtime_to_storage_addr", to_storage},
    {"FC", "flash_flush_cache", flush_cache},
    {"FO", "flash_op", flash_op},
    {"GB", "get_b_partition", NULL},
    {"GP", "get_partition_table_info", NULL},
    {"GS", "get_sys_info", get_sys_info},
    {"GU", "get_uf2_target_partition", NULL},
    {"IF", "connect_internal_flash", connects},
    {"LP", "load_partition_table", NULL},
    {"OA", "otp_access", NULL},
    {"RA", "flash_reset_address_trans", connects},
    {"RB", "reboot", NULL},
    {"RC", "set_rom_callback", NULL},
    {"RE", "flash_range_erase", range_erase},
    {"RP", "flash_range_program", range_program},
    {"SC", "secure_call", NULL},
    {"SP", "set_ns_api_permission", NULL},
    {"SR", "bootrom_state_reset", state_reset},
    {"VB", "validate_ns_buffer", NULL},
    {"XM", "flash_select_xip_read_mode", select_mode},
};
enum { FUNCTIONS = sizeof functions / sizeof functions[0] };

static uint32_t rom_lookup(nh_part *p, uint32_t code, uint32_t whose) {
    if (whose == FOR_DATA && code == ('F' | 'D' << 8))
        return ROM_DEVINFO;
    if (whose != FOR_ARM_SECURE) {
        refuse(p, whose == FOR_DATA ? "other data of the ROM than flash_devinfo16_ptr"
                                    : "a function of the ROM for others than secure Arm code");
        return 0;
    }
    for (uint32_t n = 0; n < FUNCTIONS; n++)
        if (code == ((uint32_t)functions[n].code[0] | (uint32_t)functions[n].code[1] << 8))
            return (ROM_FUNCTIONS + 4 * n) | 1;
    return 0;
}

/* While a function is at work the core stays at its beginning, where interrupts find it and return to. */
static void rom_keeps(nh_part *p, chip *c) {
    c->rom.inside = true;
    c->core.cpu.asleep = 1;
    flash_watched(p, c);
}
static void rom_returns(nh_part *p, chip *c, uint32_t cycles) {
    memset(&c->rom, 0, sizeof c->rom);
    wait_cycle(c, WAIT_ROM, NEVER);
    nh_cortex_returns(p, c, cycles);
}
static void rom_done(nh_part *p, chip *c) {
    if (c->rom.inside)
        rom_returns(p, c, 1);
}
static void rom_due(nh_part *p, chip *c, int n) {
    (void)n;
    rom_done(p, c);
}
/* After nh_cortex_look(), which may have begun an interrupt */
static void rom_left(nh_part *p, chip *c) {
    if (!c->rom.inside || c->core.cpu.asleep)
        return;
    c->rom.inside = false;
    if (c->due[WAIT_ROM] != NEVER) {
        c->rom.left = c->due[WAIT_ROM] - c->cycle + 1;
        wait_cycle(c, WAIT_ROM, NEVER);
    }
    flash_watches(p, c);
}

/* The core wants to execute at an address of the ROM. False if no function begins there. */
static bool rom_called(nh_part *p, chip *c, uint32_t at) {
    uint32_t *r = c->core.cpu.x, n = (at - ROM_FUNCTIONS) / 4;
    if (at == ROM_LOOKUP) {
        r[0] = rom_lookup(p, r[0], r[1]);
        nh_cortex_returns(p, c, LOOKUP_CYCLES);
        return true;
    }
    if (at < ROM_FUNCTIONS || at % 4 || n >= FUNCTIONS)
        return false;
    if (c->rom.at == at && c->rom.back == r[14]) { /* an interrupt is over */
        if (!c->flash.now && !c->rom.left) {
            rom_returns(p, c, CALL_CYCLES);
            return true;
        }
        rom_keeps(p, c);
        if (c->rom.left)
            wait_cycle(c, WAIT_ROM, c->cycle + c->rom.left);
        c->rom.left = 0;
        return true;
    }
    uint32_t cycles = CALL_CYCLES;
    if (functions[n].does) {
        cycles = functions[n].does(p, c);
    } else {
        nh_fault(p, "%s() of the ROM is not modelled", functions[n].name);
        r[0] = ~0u; /* most of them say with a negative number that they failed */
    }
    if (cycles == LATER || cycles > AT_ONCE) {
        c->rom.at = at, c->rom.back = r[14];
        rom_keeps(p, c);
        if (cycles != LATER)
            wait_cycle(c, WAIT_ROM, c->cycle + cycles);
    } else {
        nh_cortex_returns(p, c, cycles);
    }
    return true;
}
