/* rcc_map.c - where the registers of RCC stand, RM 7.3. What they do is in rcc.c. */

enum {
    RCC_CR = 0x00,
    RCC_PLLCFGR = 0x04,
    RCC_CFGR = 0x08,
    RCC_CIR = 0x0c,
    RCC_AHB1RSTR = 0x10,
    RCC_AHB1ENR = 0x30,
    RCC_AHB1LPENR = 0x50,
    RCC_BDCR = 0x70,
    RCC_CSR = 0x74,
};

/* RM 7.3.9: ADCRST resets all converters, the bits after it, where the enables of two of them are, do
 * not exist. */
#define ADC_RESETS (BIT(9) | BIT(10))

/* Number of a bus in three groups of registers with 8 words each, or -1 */
static int bus_register(uint32_t reg, uint32_t first) {
    uint32_t n = (reg - first) / 4;
    return reg >= first && n <= APB2 && n != 3 ? (int)n : -1;
}

static uint32_t rcc_word(nh_part *p, chip *c, uint32_t reg) {
    switch (reg) {
    case RCC_CR:
        return c->rcc.cr;
    case RCC_PLLCFGR:
        return c->rcc.pllcfgr;
    case RCC_CFGR:
        return c->rcc.cfgr;
    case RCC_CIR:
        return c->rcc.cir;
    case RCC_BDCR:
        return c->rcc.bdcr;
    case RCC_CSR:
        return c->rcc.csr | c->reset_flags;
    }
    int bus = bus_register(reg, RCC_AHB1RSTR);
    if (bus >= 0)
        return c->rcc.reset[bus] & ~(bus == APB2 ? ADC_RESETS : 0);
    bus = bus_register(reg, RCC_AHB1ENR);
    if (bus >= 0)
        return c->rcc.on[bus];
    bus = bus_register(reg, RCC_AHB1LPENR);
    if (bus >= 0)
        return c->rcc.in_sleep[bus] & (bus_bits(bus) | (bus == AHB1 ? LPEN_MEMORIES : 0));
    if (rcc_has_more(reg))
        return rcc_reads_more(c, reg);
    no_register(p, SAY_RCC, reg);
    return 0;
}

static uint32_t rcc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    stays(p, c, NEVER);
    return rcc_word(p, c, reg & ~3u) >> 8 * (reg & 3) & lanes(bytes);
}

static void rcc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    value = merged(rcc_word(p, c, word), value, reg & 3, bytes);
    int bus = bus_register(word, RCC_AHB1RSTR), on = bus_register(word, RCC_AHB1ENR);
    int asleep = bus_register(word, RCC_AHB1LPENR);
    if (bus >= 0) {
        if (bus == APB2)
            value = (value & ~ADC_RESETS) | (value & BIT(8) ? ADC_RESETS : 0);
        write_resets(p, c, bus, value & bus_bits(bus) & ~(bus == AHB1 ? NO_RESETS : 0));
        return;
    }
    if (on >= 0) {
        if (value & ~bus_bits(on))
            nh_fault(p,
                     "a clock is switched on for a block that this chip does not have (RCC offset 0x%02x, bits 0x%08x)",
                     (unsigned)word, (unsigned)(value & ~bus_bits(on)));
        write_enables(p, c, on, value);
        return;
    }
    if (asleep >= 0) {
        c->rcc.in_sleep[asleep] = value | ~(bus_bits(asleep) | (asleep == AHB1 ? LPEN_MEMORIES : 0));
        return;
    }
    switch (word) {
    case RCC_CR:
        write_cr(p, c, value);
        break;
    case RCC_PLLCFGR:
        if (value != c->rcc.pllcfgr && (c->rcc.cr & PLLON)) {
            nh_fault(p, SAY_PLL_RUNS);
            break;
        }
        c->rcc.pllcfgr = value;
        clocks_update(p, c);
        break;
    case RCC_CFGR:
        write_cfgr(p, c, value);
        break;
    case RCC_CIR:
        write_cir(p, c, value);
        break;
    case RCC_BDCR:
        write_bdcr(p, c, value);
        break;
    case RCC_CSR:
        write_csr(p, c, value);
        break;
    default:
        if (rcc_has_more(word))
            rcc_writes_more(p, c, word, value);
        else
            no_register(p, SAY_RCC, reg);
    }
}

static const block_kind rcc_kind = {.read = rcc_read, .write = rcc_write, .reset = rcc_reset};
