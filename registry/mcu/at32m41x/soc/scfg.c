/* scfg.c - what the pads have of their own: SCFG (RM chapter 7), what the ports hold after a reset, the registers that
 * a port has beside those of an STM32F4, and who gets the interrupts of EXINT. */

enum {
    SCFG_CFG1 = 0x00,
    SCFG_CFG2 = 0x04,
    SCFG_EXINTC1 = 0x08,
    SCFG_EXINTC4 = 0x14,
    SCFG_UHDRV = 0x2c,
    SCFG_IOCFG = 0x60,
    SCFG_IOKEY = 0x64,
};

/* comp.c: the comparators are among these registers. */
static void comp_reset(nh_part *p, chip *c);
static bool comp_owns(uint32_t reg);
static uint32_t comp_read(nh_part *p, chip *c, uint32_t reg);
static void comp_write(nh_part *p, chip *c, uint32_t reg, uint32_t value);

static void syscfg_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(c->cfg, 0, sizeof c->cfg);
    c->uhdrv = 0;
    comp_reset(p, c);
    memset(c->exticr, 0, sizeof c->exticr);
    ports_sort(c);
}

static uint32_t syscfg_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    if (reg <= SCFG_CFG2)
        return c->cfg[reg / 4];
    if (reg >= SCFG_EXINTC1 && reg <= SCFG_EXINTC4 + 3)
        return c->exticr[(reg - SCFG_EXINTC1) / 4];
    if (reg == SCFG_UHDRV)
        return c->uhdrv;
    if (comp_owns(reg))
        return comp_read(p, c, reg & ~3u) >> 8 * (reg & 3) & lanes(bytes);
    if (reg != SCFG_IOCFG && reg != SCFG_IOKEY)
        no_register(p, "SCFG", reg);
    return 0;
}

static void syscfg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (bytes != 4) {
        nh_fault(p, "the registers of SCFG take only accesses of 32 bits (RM 7.2)");
    } else if (reg == SCFG_CFG1) {
        if (value & BIT(4))
            refuse(p, "PA11 and PA12 at the pins of PA9 and PA10 (PA11_12_RMP in SCFG_CFG1)");
        c->cfg[0] = value & 0xf0;
    } else if (reg == SCFG_CFG2) {
        if (value & 5)
            refuse(p, "a break of the timers by the supply monitor or a lockup of the core (SCFG_CFG2)");
        c->cfg[1] = value & 0x01000005;
    } else if (reg >= SCFG_EXINTC1 && reg <= SCFG_EXINTC4) {
        c->exticr[(reg - SCFG_EXINTC1) / 4] = value & 0xffff;
        ports_sort(c);
    } else if (comp_owns(reg)) {
        comp_write(p, c, reg, value);
    } else if (reg == SCFG_UHDRV) { /* pads have the output resistance of the package either way */
        c->uhdrv = value & 0x6a;
    } else if (reg == SCFG_IOCFG) {
        if (value & 1)
            refuse(p, "PF2 at the pin NRST (NRST_RMP in SCFG_IOCFG)");
    } else if (reg != SCFG_IOKEY) {
        no_register(p, "SCFG", reg);
    }
}

static const block_kind syscfg_kind = {.read = syscfg_read, .write = syscfg_write, .reset = syscfg_reset};

/* ------------------------------------------------- what pins.c asks for */

/* RM 6.3.1 and 6.3.4: all pads are analog but the three for debugging. The resistor at PB3 that the datasheet names
 * (table 8, note 8) is not in the value that the manual gives for its register: the register is taken. */
static void port_starts(chip *c, int n) {
    port *port = &c->port[n];
    port->moder = n == 0 ? 0xebffffff : n == 1 ? 0xffffffbf : ~0u;
    port->pupdr = n == 0 ? 0x24000000 : 0;
}

enum { GPIO_CLR = 0x28, GPIO_TOGR = 0x2c, GPIO_HDRV = 0x3c };

static bool port_has_more(uint32_t reg) {
    uint32_t word = reg & ~3u;
    return word == GPIO_CLR || word == GPIO_TOGR || word == GPIO_HDRV;
}

static uint32_t port_reads_more(const port *port, uint32_t reg) {
    return (reg & ~3u) == GPIO_HDRV ? port->hdrv : 0;
}

/* RM 6.3.11 to 6.3.13 */
static void port_writes_more(nh_part *p, chip *c, port *port, uint32_t reg, uint32_t value, int bytes) {
    uint32_t bits = merged((reg & ~3u) == GPIO_HDRV ? port->hdrv : 0, value, reg & 3, bytes) & 0xffff;
    if ((reg & ~3u) == GPIO_CLR)
        port_puts(p, c, port, port->odr & ~bits);
    else if ((reg & ~3u) == GPIO_TOGR)
        port_puts(p, c, port, port->odr ^ bits);
    else
        port->hdrv = (uint16_t)bits;
}

static bool pad_minds(const chip *c, int pad) {
    (void)c, (void)pad;
    return false;
}

static void pad_minded(nh_part *p, chip *c, int pad) {
    (void)p, (void)c, (void)pad;
}

/* RM table 1-3 and 8.1, by line; nothing has the place 63. */
static int exti_irq(int line) {
    static const uint8_t others[] = {IRQ_PVM,       IRQ_ERTC_ALARM, 63,        IRQ_TAMP_STAMP,
                                     IRQ_ERTC_WKUP, IRQ_CMP2_1,     IRQ_CMP2_1};
    return line <= 4 ? IRQ_EXINT0 + line : line <= 9 ? IRQ_EXINT9_5 : line <= 15 ? IRQ_EXINT15_10 : others[line - 16];
}
