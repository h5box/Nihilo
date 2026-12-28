/* gpio.c - the registers of GPIO, RM 8.4. What they do to the pads stands in pins.c. */

/* That a pin does not have the function, or that it is not modelled. */
static void function_missing(nh_part *p, int pad, uint32_t number, bool there) {
    if (there)
        nh_fault(p, "the alternate function %u of " PAD_FORMAT " is not modelled", (unsigned)number, PAD_NAME(pad));
    else
        nh_fault(p, PAD_FORMAT " has no alternate function %u", PAD_NAME(pad), (unsigned)number);
}

/* A register that says how pins work, with so many bits for each from the pin `first` on. */
static void gpio_configure(nh_part *p, chip *c, int n, uint32_t *word, uint32_t value, int first, int bits) {
    port *port = &c->port[n];
    uint32_t changed = 0;
    for (int i = 0; i < 32 / bits && first + i < 16; i++) {
        uint32_t field = (BIT(bits) - 1) << bits * i;
        if (!((value ^ *word) & field))
            continue;
        if (pad_locked(p, c, 16 * n + first + i)) {
            value = (value & ~field) | (*word & field);
        } else if (bonded(c, 16 * n + first + i)) {
            changed |= BIT(first + i);
        }
    }
    bool functions_change = word == &port->moder || word == port->afr || word == port->afr + 1;
    if (functions_change)
        pads_leave(p, c, n, changed);
    *word = value;
    port_sort(c, n);
    if (functions_change)
        pads_join(p, c, n, changed);
    for (int bit = 0; bit < 16; bit++)
        if (changed >> bit & 1)
            pad_refresh(p, c, 16 * n + bit);
#ifdef PULSES
    if (changed && (functions_change || word == &port->otyper))
        timers_rewired(p, c);
#endif
    for (int bit = 0; word == &port->moder && bit < 16; bit++) {
        uint32_t mode = pad_mode(c, 16 * n + bit);
        if ((changed >> bit & 1) && !(port->listens >> bit & 1) && (mode == MODE_OUT || mode == MODE_ALTERNATE))
            nh_level_set(p, c->pin_of[16 * n + bit], true);
    }
    /* The two wires of SWD are the function 0 of PA13 and PA14. */
    for (int pad = 13; n == 0 && functions_change && pad <= 14; pad++)
        if (changed >> pad & 1)
            nh_debugger_off(p, c->pin_of[pad], pad_mode(c, pad) != MODE_ALTERNATE || pad_function(c, pad) != 0);
}

enum {
    GPIO_MODER = 0x00,
    GPIO_OTYPER = 0x04,
    GPIO_OSPEEDR = 0x08,
    GPIO_PUPDR = 0x0c,
    GPIO_IDR = 0x10,
    GPIO_ODR = 0x14,
    GPIO_BSRR = 0x18,
    GPIO_LCKR = 0x1c,
    GPIO_AFRL = 0x20,
    GPIO_AFRH = 0x24,
};

static uint32_t gpio_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    port *port = &c->port[n];
    uint32_t *const words[] = {&port->moder, &port->otyper, &port->ospeedr, &port->pupdr,  NULL,
                               &port->odr,   NULL,          NULL,           &port->afr[0], &port->afr[1]};
    uint32_t word = reg >> 2, value = 0;
    if (port_has_more(reg)) {
        return port_reads_more(port, reg) >> 8 * (reg & 3) & lanes(bytes);
    } else if (word >= sizeof words / sizeof *words) {
        no_register(p, "a GPIO port", reg);
        return 0;
    }
    if (words[word]) {
        value = *words[word];
        if (bytes == 4)
            nh_core_shows(p, words[word], 4);
    } else if (reg == GPIO_IDR) {
        nh_core_shows(p, &port->idr, 2);
        return port->idr;
    } else if (word == GPIO_IDR / 4) {
        value = port->idr;
    } else if (word == GPIO_LCKR / 4) {
        if (port->lock_step == KEY_101)
            port->lock_step = FIXED_PINS;
        value = port->lckr | (port->lock_step == FIXED_PINS ? LCKK : 0);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void gpio_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    port *port = &c->port[n];
    uint32_t at = reg & 3, low = value << 8 * at;
    switch (reg & ~3u) {
    case GPIO_MODER:
        gpio_configure(p, c, n, &port->moder, merged(port->moder, value, at, bytes), 0, 2);
        break;
    case GPIO_OTYPER:
        gpio_configure(p, c, n, &port->otyper, merged(port->otyper, value, at, bytes) & 0xffff, 0, 1);
        break;
    case GPIO_OSPEEDR:
        gpio_configure(p, c, n, &port->ospeedr, merged(port->ospeedr, value, at, bytes), 0, 2);
        break;
    case GPIO_PUPDR:
        gpio_configure(p, c, n, &port->pupdr, merged(port->pupdr, value, at, bytes), 0, 2);
        break;
    case GPIO_IDR:
        nh_fault(p, "GPIOx_IDR can only be read (RM 8.4.5)");
        break;
    case GPIO_ODR:
        port_puts(p, c, port, merged(port->odr, value, at, bytes) & 0xffff);
        break;
    case GPIO_BSRR: /* RM 8.4.7: setting wins */
        port_puts(p, c, port, (port->odr & ~(low >> 16)) | (low & 0xffff));
        break;
    case GPIO_LCKR:
        if (bytes < 4)
            nh_fault(p, "GPIOx_LCKR takes only accesses of 32 bits while its key is written (RM 8.4.8)");
        gpio_lock(port, value);
        break;
    case GPIO_AFRL:
        gpio_configure(p, c, n, &port->afr[0], merged(port->afr[0], value, at, bytes), 0, 4);
        break;
    case GPIO_AFRH:
        gpio_configure(p, c, n, &port->afr[1], merged(port->afr[1], value, at, bytes), 8, 4);
        break;
    default:
        if (port_has_more(reg))
            port_writes_more(p, c, port, reg, value, bytes);
        else
            no_register(p, "a GPIO port", reg);
    }
}

static const block_kind gpio_kind = {.read = gpio_read, .write = gpio_write, .reset = gpio_reset};
