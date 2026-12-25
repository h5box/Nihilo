/* debug_g0.c - DBG of an STM32G0, which lies at a bus and not among the registers of the core as that of a G4 does.
 * RM0444 40.10. Nothing halts the core here, so all of it can be read again and does nothing. That a Stop mode takes
 * more current with DBG_STOP is not computed. Only a loss of the supply resets it, see chip_reset(). */

/* What can be written in DBG_CR, DBG_APB_FZ1 and DBG_APB_FZ2, without the bits of timers that the notes of the manual
 * give to larger chips */
static const uint32_t debug_bits[] = {0x6, 0xc0601c33, 0x00068800};

static bool debug_word(nh_part *p, uint32_t reg, int bytes) {
    if (reg > 0x0c)
        no_register(p, "DBG", reg);
    else if (bytes != 4 || reg & 3)
        nh_fault(p, "DBG can only be used by words (RM 40.10)");
    else
        return true;
    return false;
}

static uint32_t debug_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    if (!debug_word(p, reg, bytes))
        return 0;
    return reg ? c->debug[reg / 4 - 1] : DEVICE_ID;
}

static void debug_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (debug_word(p, reg, bytes) && reg)
        c->debug[reg / 4 - 1] = value & debug_bits[reg / 4 - 1];
}

static const block_kind debug_kind = {.read = debug_read, .write = debug_write};
