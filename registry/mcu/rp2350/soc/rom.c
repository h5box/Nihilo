/* rom.c - the ROM as a program sees it (DS 5.4).
 *
 * Nothing of it is here. A program finds a function by asking the ROM for it, so the model gives out addresses
 * at which nothing stands, and does what the function would do when the core arrives at one. Functions that it cannot
 * do are found as well, and are refused when they are called.
 */

/* DS table 464; the version is that of the silicon A4. */
#define ROM_MAGIC 0x0402754du
/* ESTIMATE: what a call takes, for a walk through a table and for little else */
enum { LOOKUP_CYCLES = 200, CALL_CYCLES = 50 };
/* Within the part of the ROM for Arm; that is all that these addresses have to do with the real ones. */
enum { ROM_TABLE = 0x3000, ROM_LOOKUP = 0x4000, ROM_FUNCTIONS = 0x4010 };
/* DS 5.4.1 and boot/bootrom_constants.h of the SDK: whose functions are asked for */
enum { FOR_ARM_SECURE = 4, FOR_ARM_OTHER = 16, FOR_DATA = 64 };

static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);

static uint32_t rom_read(nh_part *p, chip *c, uint32_t addr, int bytes) {
    static const uint32_t start[] = {ROM_MAGIC, ROM_TABLE | (ROM_LOOKUP | 1) << 16};
    if (addr >= 0x10 && addr + (uint32_t)bytes <= 0x18)
        return assemble((const uint8_t *)start + (addr - 0x10), bytes);
    nh_fault(p, "the ROM is read at 0x%04x, and the model knows only what stands from 0x10 to 0x17", (unsigned)addr);
    nh_cortex_refuses(p, c, addr, false);
    return 0;
}

/* DS 5.4.8. What a function gets stands in the registers, and its answer goes to the first of them. */
static void state_reset(nh_part *p, chip *c) {
    (void)p;
    if (c->core.cpu.x[0] & 4) /* STATE_RESET_GLOBAL_STATE gives all boot locks back */
        c->boot.locks = 0;
}

/* Of what it can tell the model knows for which cores the chip has started, and how: normally, from the slot
 * 0 of its flash, for want of a table of partitions. The word with the diagnosis stays 0. The names are those of
 * the ROM's source, and so are the errors. */
enum { CPU_INFO = 4, BOOT_INFO = 0x40, ALL_INFO = 0x5f, BAD_ALIGNMENT = -11, BUFFER_TOO_SMALL = -13 };
#define SLOT_0 0xfeu
static void get_sys_info(nh_part *p, chip *c) {
    uint32_t *r = c->core.cpu.x, to = r[0], room = r[1], flags = r[2] & ALL_INFO, out[8] = {flags}, n = 1;
    if (flags & ~(uint32_t)(CPU_INFO | BOOT_INFO))
        refuse(p, "what get_sys_info() of the ROM tells about the single chip and its OTP memory");
    flags &= CPU_INFO | BOOT_INFO;
    out[0] = flags;
    if (flags & CPU_INFO)
        out[n++] = 0;
    if (flags & BOOT_INFO) {
        out[n] = SLOT_0 << 16 | SLOT_0;
        n += 4;
    }
    if (to % 4 || n > room) {
        r[0] = (uint32_t)(to % 4 ? BAD_ALIGNMENT : BUFFER_TOO_SMALL);
        return;
    }
    for (uint32_t i = 0; i < n; i++)
        bus_write(p, c, to + 4 * i, out[i], 4);
    r[0] = n;
}
static const struct {
    char code[3];
    const char *name;
    void (*does)(nh_part *p, chip *c);
} functions[] = {
    {"AB", "pick_ab_partition", NULL},
    {"CI", "chain_image", NULL},
    {"CX", "flash_enter_cmd_xip", NULL},
    {"EB", "explicit_buy", NULL},
    {"EX", "flash_exit_xip", NULL},
    {"FA", "flash_runtime_to_storage_addr", NULL},
    {"FC", "flash_flush_cache", NULL},
    {"FO", "flash_op", NULL},
    {"GB", "get_b_partition", NULL},
    {"GP", "get_partition_table_info", NULL},
    {"GS", "get_sys_info", get_sys_info},
    {"GU", "get_uf2_target_partition", NULL},
    {"IF", "connect_internal_flash", NULL},
    {"LP", "load_partition_table", NULL},
    {"OA", "otp_access", NULL},
    {"RA", "flash_reset_address_trans", NULL},
    {"RB", "reboot", NULL},
    {"RC", "set_rom_callback", NULL},
    {"RE", "flash_range_erase", NULL},
    {"RP", "flash_range_program", NULL},
    {"SC", "secure_call", NULL},
    {"SP", "set_ns_api_permission", NULL},
    {"SR", "bootrom_state_reset", state_reset},
    {"VB", "validate_ns_buffer", NULL},
    {"XM", "flash_select_xip_read_mode", NULL},
};
enum { FUNCTIONS = sizeof functions / sizeof functions[0] };

static uint32_t rom_lookup(nh_part *p, uint32_t code, uint32_t whose) {
    if (whose != FOR_ARM_SECURE) {
        refuse(p, whose == FOR_DATA ? "the data that the ROM offers"
                                    : "a function of the ROM for others than secure Arm code");
        return 0;
    }
    for (uint32_t n = 0; n < FUNCTIONS; n++)
        if (code == ((uint32_t)functions[n].code[0] | (uint32_t)functions[n].code[1] << 8))
            return (ROM_FUNCTIONS + 4 * n) | 1;
    return 0;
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
    if (functions[n].does) {
        functions[n].does(p, c);
    } else {
        nh_fault(p, "%s() of the ROM is not modelled", functions[n].name);
        r[0] = ~0u; /* most of them say with a negative number that they failed */
    }
    nh_cortex_returns(p, c, CALL_CYCLES);
    return true;
}
