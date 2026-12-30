/* syscfg.c - what the pads of the STM32F405 have of its own: SYSCFG (RM 9.2), what the ports hold after a reset, and
 * who gets the interrupts of EXTI. */

enum {
    SYSCFG_MEMRMP = 0x00,
    SYSCFG_PMC = 0x04,
    SYSCFG_EXTICR1 = 0x08,
    SYSCFG_EXTICR4 = 0x14,
    SYSCFG_CMPCR = 0x20,
};

static void syscfg_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->cmpcr = 0;
    memset(c->exticr, 0, sizeof c->exticr);
    ports_sort(c);
}

static uint32_t syscfg_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word >= SYSCFG_EXTICR1 && word <= SYSCFG_EXTICR4)
        value = c->exticr[(word - SYSCFG_EXTICR1) / 4];
    else if (word == SYSCFG_CMPCR)
        value = c->cmpcr;
    else if (word != SYSCFG_MEMRMP && word != SYSCFG_PMC)
        no_register(p, "SYSCFG", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void syscfg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    value = merged(syscfg_read(p, c, n, word, 4), value, reg & 3, bytes);
    if (word == SYSCFG_MEMRMP) {
        if (value & 3)
            refuse(p, "another memory than the flash at address 0 (SYSCFG_MEMRMP)");
    } else if (word >= SYSCFG_EXTICR1 && word <= SYSCFG_EXTICR4) {
        c->exticr[(word - SYSCFG_EXTICR1) / 4] = value & 0xffff;
        ports_sort(c);
    } else if (word == SYSCFG_CMPCR) { /* the slopes of the outputs are not modelled: ready at once */
        c->cmpcr = value & 1 ? 0x101 : 0;
    }
}

static const block_kind syscfg_kind = {.read = syscfg_read, .write = syscfg_write, .reset = syscfg_reset};

/* ------------------------------------------------- what pins.c asks for */

/* RM 8.4.1 to 8.4.4: the pins for debugging are set up after a reset, all others are inputs. */
static void port_starts(chip *c, int n) {
    port *port = &c->port[n];
    if (n == 0) {
        port->moder = 0xa8000000;
        port->ospeedr = 0x0c000000;
        port->pupdr = 0x64000000;
    } else if (n == 1) {
        port->moder = 0x00000280;
        port->ospeedr = 0x000000c0;
        port->pupdr = 0x00000100;
    }
}

static bool port_has_more(uint32_t reg) {
    (void)reg;
    return false;
}

static uint32_t port_reads_more(const port *port, uint32_t reg) {
    (void)port, (void)reg;
    return 0;
}

static void port_writes_more(nh_part *p, chip *c, port *port, uint32_t reg, uint32_t value, int bytes) {
    (void)p, (void)c, (void)port, (void)reg, (void)value, (void)bytes;
}

/* VBUS may be at PA9. */
static bool pad_minds(const chip *c, int pad) {
    return pad == PA9 && usb_listens(c);
}

static void pad_minded(nh_part *p, chip *c, int pad) {
    (void)pad;
    usb_wires(p, c);
}

/* RM table 61 and section 12.2.5, by line */
static int exti_irq(int line) {
    static const uint8_t others[] = {IRQ_PVD,         IRQ_RTC_ALARM,  IRQ_OTG_FS_WKUP, 62 /* Ethernet */,
                                     IRQ_OTG_HS_WKUP, IRQ_TAMP_STAMP, IRQ_RTC_WKUP};
    return line <= 4 ? IRQ_EXTI0 + line : line <= 9 ? IRQ_EXTI9_5 : line <= 15 ? IRQ_EXTI15_10 : others[line - 16];
}
