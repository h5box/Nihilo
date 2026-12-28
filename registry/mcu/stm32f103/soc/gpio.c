/* gpio.c - the registers of GPIO (RM 8.2). What they do to the pads stands in pins.c of the STM32F4, whose ports say
 * the same with more registers: here four bits of GPIOx_CRL or GPIOx_CRH come to a mode, an output type and a pull. */

enum {
    GPIO_CRL = 0x00,
    GPIO_CRH = 0x04,
    GPIO_IDR = 0x08,
    GPIO_ODR = 0x0c,
    GPIO_BSRR = 0x10,
    GPIO_BRR = 0x14,
    GPIO_LCKR = 0x18,
};
/* CNFx while MODEx is 0; otherwise bit 0 is open drain and bit 1 the output of a peripheral. */
enum { CNF_ANALOG, CNF_FLOATING, CNF_PULLED, CNF_RESERVED };
#define SHAPES_AFTER_RESET 0x44444444u /* floating inputs */

/* AFIO_MAPR */
#define PD01_REMAP BIT(15)
#define SWJ_CFG (7u << 24)
enum { SWJ_ALL, SWJ_NO_JTRST, SWJ_NO_JTAG, SWJ_OFF = 4 };

/* RM table 33: whether the debug port has a pad, whatever the port says; PB3 and PB4 are JTDO and JNTRST. */
static bool pad_debugs(const chip *c, int pad) {
    uint32_t swj = (c->mapr & SWJ_CFG) >> 24;
    if (pad == PA13 || pad == PA14)
        return swj != SWJ_OFF;
    if (pad == PA15 || pad == PB3)
        return swj < SWJ_NO_JTAG;
    return pad == PB4 && swj == SWJ_ALL;
}

/* RM 8.1.1: JTDI, JTMS and JNTRST are pulled up, JTCK down. JTDO, which nobody asks here, is left alone. */
static uint32_t debug_pull(int pad) {
    return pad == PB3 ? 0 : pad == PA14 ? 2 : 1;
}

/* RM 8.3.2: the pins of the crystal are PD0 and PD1 only when AFIO_MAPR says so. */
static bool pad_away(const chip *c, int pad) {
    return (pad == PD0 || pad == PD1) && !(c->mapr & PD01_REMAP);
}

static bool pad_heard(const chip *c, int pad) {
    FOR_FUNCTIONS(f, pad, 0) {
        if (function_known(f))
            return true;
    }
    return false;
}

static void set_bits(uint32_t *word, int at, int bits, uint32_t value) {
    *word = (*word & ~((BIT(bits) - 1) << at)) | value << at;
}

/* What a pad does by its four bits, by its bit of ODR and by AFIO_MAPR */
static void pad_shape(chip *c, int pad) {
    port *port = &c->port[pad >> 4];
    int bit = pad & 15;
    uint32_t shape = c->shape[pad >> 4][bit >> 3] >> 4 * (bit & 7) & 15, cnf = shape >> 2, pull = 0;
    uint32_t mode = MODE_IN;
    bool output = shape & 3, listens = false, pulled = false;
    if (pad_debugs(c, pad)) {
        pull = debug_pull(pad);
        cnf = output = false;
    } else if (pad_away(c, pad) || (!output && cnf == CNF_ANALOG)) {
        mode = MODE_ANALOG;
        output = false;
    } else if (output) {
        mode = cnf & 2 ? MODE_ALTERNATE : MODE_OUT;
    } else {
        pulled = cnf == CNF_PULLED;
        pull = !pulled ? 0 : port->odr >> bit & 1 ? 1 : 2;
        listens = pad_heard(c, pad);
        mode = listens ? MODE_ALTERNATE : MODE_IN;
    }
    set_bits(&port->moder, 2 * bit, 2, mode);
    set_bits(&port->otyper, bit, 1, output && (cnf & 1));
    set_bits(&port->pupdr, 2 * bit, 2, pull);
    set_bits(&port->afr[bit >> 3], 4 * (bit & 7), 4, output ? FOR_OUTPUT : FOR_INPUT);
    port->listens = (uint16_t)((port->listens & ~BIT(bit)) | (uint32_t)listens << bit);
    c->pulled[pad >> 4] = (uint16_t)((c->pulled[pad >> 4] & ~BIT(bit)) | (uint32_t)pulled << bit);
}

/* After their connections were cut: some pads of a port, given as bits, get what the registers say now. */
static void port_shape(nh_part *p, chip *c, int n, uint32_t changed) {
    for (int bit = 0; bit < 16; bit++)
        if (changed >> bit & 1)
            pad_shape(c, 16 * n + bit);
    port_sort(c, n);
    pads_join(p, c, n, changed);
    for (int bit = 0; bit < 16; bit++) {
        int pad = 16 * n + bit;
        if (!(changed >> bit & 1))
            continue;
        pad_refresh(p, c, pad);
        uint32_t mode = pad_mode(c, pad);
        /* The level of an input chooses its pull. */
        if (mode == MODE_OUT || (mode == MODE_ALTERNATE && !(c->port[n].listens >> bit & 1)) ||
            (c->pulled[n] >> bit & 1))
            nh_level_set(p, c->pin_of[pad], true);
        if (pad == PA13 || pad == PA14)
            nh_debugger_off(p, c->pin_of[pad], !pad_debugs(c, pad));
    }
}

/* The pads that the package has, as bits */
static uint32_t port_bonded(const chip *c, int n) {
    uint32_t pads = 0;
    for (int bit = 0; bit < 16; bit++)
        pads |= (uint32_t)bonded(c, 16 * n + bit) << bit;
    return pads;
}

static void write_shapes(nh_part *p, chip *c, int n, int half, uint32_t value) {
    uint32_t *word = &c->shape[n][half], changed = 0;
    for (int i = 0; i < 8; i++) {
        int pad = 16 * n + 8 * half + i;
        uint32_t field = 15u << 4 * i, shape = value >> 4 * i & 15;
        if (!((value ^ *word) & field))
            continue;
        if (pad_locked(p, c, pad)) {
            value = (value & ~field) | (*word & field);
            continue;
        }
        changed |= BIT(8 * half + i);
        if (!bonded(c, pad))
            continue;
        if (shape == CNF_RESERVED << 2)
            nh_fault(p, PAD_FORMAT " is set to the reserved mode CNF = 11b of an input (RM 8.2.1)", PAD_NAME(pad));
        if ((shape & 3) && pad_debugs(c, pad))
            nh_fault(p,
                     PAD_FORMAT " is set up as an output, but it belongs to the debug port until SWJ_CFG in AFIO_MAPR "
                                "gives it free (RM 8.3.5)",
                     PAD_NAME(pad));
        if ((shape & 3) && pad_away(c, pad))
            nh_fault(p,
                     PAD_FORMAT " is set up as an output, but its pin belongs to the crystal unless PD01_REMAP in "
                                "AFIO_MAPR is set (RM 8.3.2)",
                     PAD_NAME(pad));
    }
    changed &= port_bonded(c, n);
    pads_leave(p, c, n, changed);
    *word = value;
    port_shape(p, c, n, changed);
}

/* RM table 17: with an input its bit of ODR says which way it is pulled. */
static void write_odr(nh_part *p, chip *c, int n, uint32_t levels) {
    port *port = &c->port[n];
    uint32_t turned = (port->odr ^ levels) & c->pulled[n];
    port_puts(p, c, port, levels);
    for (; turned; turned &= turned - 1) {
        int pad = 16 * n + __builtin_ctz(turned);
        pad_shape(c, pad);
        pad_refresh(p, c, pad);
    }
}

static uint32_t gpio_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    port *port = &c->port[n];
    if (bytes != 4 || reg > GPIO_LCKR) {
        no_register(p, bytes != 4 ? "a GPIO port, which takes only accesses of 32 bits (RM 8.1)," : "a GPIO port", reg);
        return 0;
    }
    switch (reg) {
    case GPIO_CRL:
    case GPIO_CRH:
        nh_core_shows(p, &c->shape[n][reg / 4], 4);
        return c->shape[n][reg / 4];
    case GPIO_IDR:
        nh_core_shows(p, &port->idr, 2);
        return port->idr;
    case GPIO_ODR:
        nh_core_shows(p, &port->odr, 4);
        return port->odr;
    case GPIO_LCKR:
        if (port->lock_step == KEY_101)
            port->lock_step = FIXED_PINS;
        return port->lckr | (port->lock_step == FIXED_PINS ? LCKK : 0);
    }
    return 0; /* BSRR and BRR */
}

static void gpio_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    port *port = &c->port[n];
    if (bytes != 4)
        reg = ~0u;
    switch (reg) {
    case GPIO_CRL:
    case GPIO_CRH:
        write_shapes(p, c, n, reg / 4, value);
        break;
    case GPIO_IDR:
        nh_fault(p, "GPIOx_IDR can only be read (RM 8.2.3)");
        break;
    case GPIO_ODR:
        write_odr(p, c, n, value & 0xffff);
        break;
    case GPIO_BSRR: /* RM 8.2.5: setting wins */
        write_odr(p, c, n, (port->odr & ~(value >> 16)) | (value & 0xffff));
        break;
    case GPIO_BRR:
        write_odr(p, c, n, port->odr & ~(value & 0xffff));
        break;
    case GPIO_LCKR:
        gpio_lock(port, value);
        break;
    default:
        if (bytes != 4)
            nh_fault(p, "a GPIO port takes only accesses of 32 bits (RM 8.1)");
        else
            no_register(p, "a GPIO port", reg);
    }
}

static const block_kind gpio_kind = {.read = gpio_read, .write = gpio_write, .reset = gpio_reset};

/* ------------------------------------------------- what pins.c asks for */

/* After its reset */
static void port_starts(chip *c, int n) {
    c->shape[n][0] = c->shape[n][1] = SHAPES_AFTER_RESET;
    c->pulled[n] = 0;
    for (int bit = 0; bit < 16; bit++)
        pad_shape(c, 16 * n + bit);
}

static void function_missing(nh_part *p, int pad, uint32_t number, bool there) {
    (void)number;
    if (there)
        nh_fault(p, PAD_FORMAT " is set up for the output of a block that is not modelled", PAD_NAME(pad));
    else
        nh_fault(p,
                 PAD_FORMAT " is set up for the output of a block, but none brings a signal there with AFIO_MAPR as "
                            "it is (RM 8.3)",
                 PAD_NAME(pad));
}
