/* pins.c - pads: GPIO (RM chapter 8), the signals that alternate functions bring to them, SYSCFG
 * (RM 9.2) and the detection of edges (EXTI, RM 12.2). */

#define PIN_TEXT(port, bit) [P##port##bit] = TEXT(PIN_P##port##bit),
/* The number of a pin as text, or the name of its macro if this package has no such pin */
static const char *const pin_texts[PADS] = {PAD_LIST(PIN_TEXT)};

typedef struct function {
    uint8_t pad, number, block, signal;
    const char *name;
} function;
#define PAD_AF(pad, number, block, signal) {pad, number, B_##block, SIG_##signal, #block "_" #signal},
/* One that nothing here knows */
#define PAD_OTHER(pad, number, signal) {pad, number, B_SYS, SIG_OTHER, #signal},
static const function functions[] = {
#include PADS_FILE
};
#undef PAD_AF
#undef PAD_OTHER
enum { FUNCTIONS = sizeof functions / sizeof *functions };
/* A pad brings out at most that many signals at once, such as TIM2_CH1 and TIM2_ETR. */
#define FOR_FUNCTIONS(f, which, number_)                                                                               \
    for (const function *f = functions; f < functions + FUNCTIONS; f++)                                                \
        if (f->pad == (which) && f->number == (number_))

#define PAD_FORMAT "P%c%d"
#define PAD_NAME(pad) "ABCDEFGHI"[(pad) >> 4], (pad) & 15

enum { MODE_IN, MODE_OUT, MODE_ALTERNATE, MODE_ANALOG };
#define EVENTOUT 15

static bool bonded(const chip *c, int pad) {
    return c->pin_of[pad] != NO_PIN;
}

static uint32_t pad_mode(const chip *c, int pad) {
    return c->port[pad >> 4].moder >> 2 * (pad & 15) & 3;
}

static uint32_t pad_function(const chip *c, int pad) {
    return c->port[pad >> 4].afr[pad >> 3 & 1] >> 4 * (pad & 7) & 15;
}

/* The pins of an oscillator that runs, RM 8.3.13 and 8.3.14 */
static bool pad_taken(const chip *c, int pad) {
    if (pad == PH0 || pad == PH1)
        return oscillator_wanted(c, O_HSE) && (pad == PH0 || !(c->rcc.cr & HSEBYP));
    if (pad == PC14 || pad == PC15)
        return oscillator_wanted(c, O_LSE) && (pad == PC14 || !(c->rcc.bdcr & LSEBYP));
    return false;
}

/* What the peripherals drive onto a pad. One that has switched its output off leaves it alone. */
static nh_out alternate(nh_part *p, chip *c, int pad) {
    nh_out result = NH_Z;
    FOR_FUNCTIONS(f, pad, pad_function(c, pad)) {
        const block *b = &blocks[f->block];
        nh_out out = b->kind->out && f->signal != SIG_OTHER ? b->kind->out(c, b->n, f->signal) : NH_Z;
        if (out == NH_Z)
            continue;
        if (result != NH_Z)
            nh_fault(p, "two peripherals drive " PAD_FORMAT " at the same time", PAD_NAME(pad));
        result = out;
    }
    return result;
}

static void pad_drives(nh_part *p, chip *c, int pad, nh_out drive) {
    if (c->drive[pad] == drive)
        return;
    c->drive[pad] = (uint8_t)drive;
    nh_drive(p, c->pin_of[pad], drive);
}

static nh_out pad_wants(nh_part *p, chip *c, int pad) {
    const port *port = &c->port[pad >> 4];
    uint32_t mode = pad_mode(c, pad), bit = BIT(pad & 15);
    if (pad_taken(c, pad))
        return NH_Z;
    nh_out drive = NH_Z;
    if (mode == MODE_OUT)
        drive = port->odr & bit ? NH_HIGH : NH_LOW;
    else if (mode == MODE_ALTERNATE)
        drive = alternate(p, c, pad);
    return drive == NH_HIGH && (port->otyper & bit) ? NH_Z : drive;
}

/* RM 8.3.12: an analog pin has neither. */
static nh_out pad_pulls(const chip *c, int pad) {
    uint32_t pull = pad_mode(c, pad) == MODE_ANALOG ? 0 : c->port[pad >> 4].pupdr >> 2 * (pad & 15) & 3;
    return pull == 1 ? NH_HIGH : pull == 2 ? NH_LOW : NH_Z;
}

/* ------------------------------------------------- signals of peripherals */

static bool connected_to(const chip *c, int pad, const function *f) {
    const uint8_t *pads = c->pads_of[f->block][f->signal];
    return pads[0] == pad + 1 || pads[1] == pad + 1;
}

/* The level as the digital part sees it */
static bool sees(const chip *c, int pad) {
    return c->port[pad >> 4].idr >> (pad & 15) & 1;
}

static bool pad_connected(const chip *c, int block, int signal) {
    return c->pads_of[block][signal][0];
}

static nh_out level_of(bool high) {
    return high ? NH_HIGH : NH_LOW;
}

static bool pad_seen(const chip *c, int block, int signal) {
    int pad = c->pads_of[block][signal][0] - 1;
    return pad < 0 ? blocks[block].kind->idle >> signal & 1 : sees(c, pad);
}

static void pad_out(nh_part *p, chip *c, int block, int signal) {
    for (int i = 0; i < 2; i++) {
        int pad = c->pads_of[block][signal][i] - 1;
        if (pad >= 0)
            pad_drives(p, c, pad, pad_wants(p, c, pad));
    }
}

/* Tells a block the level of one of its signals. */
static void signal_in(nh_part *p, chip *c, const function *f) {
    const block *b = &blocks[f->block];
    if (b->kind->in && f->signal != SIG_OTHER)
        b->kind->in(p, c, b->n, f->signal, pad_seen(c, f->block, f->signal));
}

static void disconnect(nh_part *p, chip *c, int pad, uint32_t number) {
    FOR_FUNCTIONS(f, pad, number) {
        if (!connected_to(c, pad, f))
            continue;
        uint8_t *pads = c->pads_of[f->block][f->signal];
        if (pads[0] == pad + 1)
            pads[0] = pads[1];
        pads[1] = 0;
        signal_in(p, c, f);
    }
}

/* Many programs, those with libopencm3 among them, write MODER first and then AFR. In between, a pin has the function
 * 0, which it may not have: that is worth a message only if it stays so. */
#define FUNCTION_GRACE (100 * NH_US)
/* That a pin does not have the function, or that it is not modelled. */
static void function_missing(nh_part *p, int pad, uint32_t number, bool there) {
    if (there)
        nh_fault(p, "the alternate function %u of " PAD_FORMAT " is not modelled", (unsigned)number, PAD_NAME(pad));
    else
        nh_fault(p, PAD_FORMAT " has no alternate function %u", PAD_NAME(pad), (unsigned)number);
}

static bool function_known(const function *f) {
    const block_kind *kind = blocks[f->block].kind;
    return f->signal != SIG_OTHER && (kind->in || kind->out || f->block == B_SYS);
}

static void functions_due(nh_part *p, chip *c, int n) {
    (void)n;
    for (int pad = 0; pad < 16 * PORTS; pad++) {
        uint32_t number = pad_function(c, pad);
        if (!bonded(c, pad) || pad_mode(c, pad) != MODE_ALTERNATE || number == EVENTOUT)
            continue;
        bool any = false, known = false;
        FOR_FUNCTIONS(f, pad, number) {
            any = true;
            known |= function_known(f);
        }
        if (!any || (!known && !number))
            function_missing(p, pad, number, any);
    }
}

static void connect(nh_part *p, chip *c, int pad, uint32_t number) {
    if (number == EVENTOUT) {
        refuse(p, "EVENTOUT, the alternate function 15");
        return;
    }
    int known = 0, any = 0;
    FOR_FUNCTIONS(f, pad, number) {
        any++;
        if (!function_known(f))
            continue;
        known++;
        uint8_t *pads = c->pads_of[f->block][f->signal];
        if (pads[1])
            nh_fault(p, "%s is on more than two pins, " PAD_FORMAT " is not modelled", f->name, PAD_NAME(pad));
        else
            pads[pads[0] != 0] = (uint8_t)(pad + 1);
        signal_in(p, c, f);
    }
    if (!any || (!known && !number))
        wait_time(c, WAIT_FUNCTIONS, c->now + FUNCTION_GRACE);
    else if (!known)
        function_missing(p, pad, number, true);
}

/* ------------------------------------------------------------------- pads */

static uint32_t exti_ports(const chip *c, int line) {
    return c->exticr[line >> 2] >> 4 * (line & 3) & 15;
}

/* Keeps at hand which pads others listen to, see edge() in soc.c, and which only put out their bit. */
static void port_sort(chip *c, int n) {
    port *port = &c->port[n];
    port->heard = port->plain = port->digital = 0;
    for (int bit = 0; bit < 16; bit++) {
        int pad = 16 * n + bit;
        uint32_t mode = pad_mode(c, pad);
        if (!bonded(c, pad))
            continue;
        if (mode != MODE_ANALOG)
            port->digital |= BIT(bit);
        if (mode == MODE_OUT && !pad_taken(c, pad))
            port->plain |= BIT(bit);
        bool wakes = exti_ports(c, bit) == (uint32_t)n && ((c->exti.rtsr | c->exti.ftsr) & BIT(bit));
        if (mode == MODE_ALTERNATE || wakes || (pad == PA9 && usb_listens(c)))
            port->heard |= BIT(bit);
    }
}

/* The digital part sees another level at a pad. */
static void pad_changes(nh_part *p, chip *c, int pad, bool high) {
    port *port = &c->port[pad >> 4];
    int line = pad & 15;
    port->idr = (uint16_t)((port->idr & ~BIT(line)) | (uint32_t)high << line);
    if (exti_ports(c, line) == (uint32_t)pad >> 4)
        exti_edge(p, c, line, high);
    if (pad_mode(c, pad) != MODE_ALTERNATE)
        return;
    FOR_FUNCTIONS(f, pad, pad_function(c, pad)) {
        if (c->pads_of[f->block][f->signal][0] == pad + 1)
            signal_in(p, c, f);
    }
}

static void pad_refresh(nh_part *p, chip *c, int pad) {
    if (!bonded(c, pad))
        return;
    pad_drives(p, c, pad, pad_wants(p, c, pad));
    nh_out pull = pad_pulls(c, pad);
    if (c->pull[pad] != pull) {
        c->pull[pad] = (uint8_t)pull;
        nh_pull(p, c->pin_of[pad], pull);
    }
    /* RM 8.3.12: an analog pin reads 0. */
    bool seen = pad_mode(c, pad) != MODE_ANALOG && (c->raw[pad >> 4] >> (pad & 15) & 1);
    if (seen != sees(c, pad))
        pad_changes(p, c, pad, seen);
}

static void port_refresh(nh_part *p, chip *c, int n) {
    port_sort(c, n);
    for (int bit = 0; bit < 16; bit++)
        pad_refresh(p, c, 16 * n + bit);
}

static void pads_refresh(nh_part *p, chip *c) {
    for (int n = 0; n < PORTS; n++)
        port_refresh(p, c, n);
}

/* The input cell of a pad reports a new level. */
static void pad_level(nh_part *p, chip *c, int pad, bool high) {
    uint32_t bit = BIT(pad & 15);
    uint16_t *raw = &c->raw[pad >> 4];
    *raw = (uint16_t)(high ? *raw | bit : *raw & ~bit);
    if (pad_mode(c, pad) != MODE_ANALOG && high != sees(c, pad))
        pad_changes(p, c, pad, high);
    if (pad == PA9 && usb_listens(c))
        usb_wires(p, c);
}

/* ------------------------------------------------------------------- GPIO */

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
#define LCKK BIT(16)

/* RM 8.4.1 to 8.4.4: the pins for debugging are set up after a reset, all others are inputs. */
static void gpio_reset(nh_part *p, chip *c, int n) {
    port *port = &c->port[n];
    if (!c->held)
        for (int bit = 0; bit < 16; bit++)
            if (pad_mode(c, 16 * n + bit) == MODE_ALTERNATE)
                disconnect(p, c, 16 * n + bit, pad_function(c, 16 * n + bit));
    uint16_t idr = port->idr;
    *port = (struct port){.idr = idr};
    if (n == 0) {
        port->moder = 0xa8000000;
        port->ospeedr = 0x0c000000;
        port->pupdr = 0x64000000;
    } else if (n == 1) {
        port->moder = 0x00000280;
        port->ospeedr = 0x000000c0;
        port->pupdr = 0x00000100;
    }
    for (int pad = 16 * n; pad < 16 * n + 16; pad++)
        if (pad_mode(c, pad) == MODE_ALTERNATE)
            connect(p, c, pad, 0);
    port_refresh(p, c, n);
}

/* RM 8.4.8: the key is to be written 1, 0, 1 and then read, while the other bits stay. After that the
 * settings of the pins named are fixed. */
enum { UNLOCKED, KEY_1, KEY_10, KEY_101, FIXED_PINS };

static uint32_t gpio_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    port *port = &c->port[n];
    uint32_t *const words[] = {&port->moder, &port->otyper, &port->ospeedr, &port->pupdr,  NULL,
                               &port->odr,   NULL,          NULL,           &port->afr[0], &port->afr[1]};
    uint32_t word = reg >> 2, value = 0;
    if (word >= sizeof words / sizeof *words) {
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

/* A port puts out other levels. */
static void port_puts(nh_part *p, chip *c, port *port, uint32_t levels) {
    uint32_t pads = (levels ^ port->odr) & port->plain;
    int first = 16 * (int)(port - c->port);
    port->odr = levels;
    for (; pads; pads &= pads - 1) {
        int bit = __builtin_ctz(pads);
        nh_out drive = !(levels >> bit & 1) ? NH_LOW : port->otyper >> bit & 1 ? NH_Z : NH_HIGH;
        pad_drives(p, c, first + bit, drive);
    }
}

static void gpio_lock(port *port, uint32_t value) {
    static const uint8_t next[] = {[UNLOCKED] = KEY_1, [KEY_1] = KEY_10, [KEY_10] = KEY_101, [KEY_101] = UNLOCKED};
    uint8_t *step = &port->lock_step;
    if (*step == FIXED_PINS)
        return;
    bool key = value & LCKK, expected = *step != KEY_1;
    bool same = *step == UNLOCKED || (value & 0xffff) == port->lckr;
    *step = key == expected && same ? next[*step] : UNLOCKED;
    port->lckr = value & 0xffff;
}

/* A register that says how pins work, with so many bits for each from the pin `first` on. */
static void gpio_configure(nh_part *p, chip *c, int n, uint32_t *word, uint32_t value, int first, int bits) {
    port *port = &c->port[n];
    uint32_t changed = 0;
    for (int i = 0; i < 32 / bits && first + i < 16; i++) {
        uint32_t field = (BIT(bits) - 1) << bits * i;
        if (!((value ^ *word) & field))
            continue;
        if (port->lock_step == FIXED_PINS && (port->lckr & BIT(first + i))) {
            nh_fault(p, PAD_FORMAT " is locked by GPIOx_LCKR and keeps its settings (RM 8.3.6)",
                     PAD_NAME(16 * n + first + i));
            value = (value & ~field) | (*word & field);
        } else if (bonded(c, 16 * n + first + i)) {
            changed |= BIT(first + i);
        }
    }
    uint32_t was = 0;
    for (int bit = 0; bit < 16; bit++)
        if ((changed >> bit & 1) && pad_mode(c, 16 * n + bit) == MODE_ALTERNATE)
            was |= BIT(bit);
    bool functions_change = word == &port->moder || word == port->afr || word == port->afr + 1;
    for (int bit = 0; functions_change && bit < 16; bit++)
        if (was >> bit & 1)
            disconnect(p, c, 16 * n + bit, pad_function(c, 16 * n + bit));
    *word = value;
    port_sort(c, n);
    for (int bit = 0; functions_change && bit < 16; bit++)
        if ((changed >> bit & 1) && pad_mode(c, 16 * n + bit) == MODE_ALTERNATE)
            connect(p, c, 16 * n + bit, pad_function(c, 16 * n + bit));
    for (int bit = 0; bit < 16; bit++)
        if (changed >> bit & 1)
            pad_refresh(p, c, 16 * n + bit);
    /* The two wires of SWD are the function 0 of PA13 and PA14. */
    for (int pad = 13; n == 0 && functions_change && pad <= 14; pad++)
        if (changed >> pad & 1)
            nh_debugger_off(p, c->pin_of[pad], pad_mode(c, pad) != MODE_ALTERNATE || pad_function(c, pad) != 0);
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
        no_register(p, "a GPIO port", reg);
    }
}

static const block_kind gpio_kind = {.read = gpio_read, .write = gpio_write, .reset = gpio_reset};

/* ----------------------------------------------------------------- SYSCFG */

enum {
    SYSCFG_MEMRMP = 0x00,
    SYSCFG_PMC = 0x04,
    SYSCFG_EXTICR1 = 0x08,
    SYSCFG_EXTICR4 = 0x14,
    SYSCFG_CMPCR = 0x20,
};

static void ports_sort(chip *c) {
    for (int n = 0; n < PORTS; n++)
        port_sort(c, n);
}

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

/* ------------------------------------------------------------------- EXTI */

enum { EXTI_IMR = 0x00, EXTI_EMR = 0x04, EXTI_RTSR = 0x08, EXTI_FTSR = 0x0c, EXTI_SWIER = 0x10, EXTI_PR = 0x14 };
#define EXTI_LINES 0x7fffffu

/* RM table 61 and section 12.2.5, by line */
static int exti_irq(int line) {
    static const uint8_t others[] = {IRQ_PVD,         IRQ_RTC_ALARM,  IRQ_OTG_FS_WKUP, 62 /* Ethernet */,
                                     IRQ_OTG_HS_WKUP, IRQ_TAMP_STAMP, IRQ_RTC_WKUP};
    return line <= 4 ? IRQ_EXTI0 + line : line <= 9 ? IRQ_EXTI9_5 : line <= 15 ? IRQ_EXTI15_10 : others[line - 16];
}

static void exti_irqs(nh_part *p, chip *c) {
    uint32_t on = c->exti.pr & c->exti.imr;
    for (int line = 0; line < 23; line++) {
        /* Lines that share an interrupt follow each other. */
        int irq = exti_irq(line);
        bool asks = on >> line & 1;
        while (line < 22 && exti_irq(line + 1) == irq)
            asks |= on >> ++line & 1;
        irq_line(p, c, irq, asks);
    }
}

/* RM figure 41 has the mask for interrupts behind the pending bit, which is therefore set in any case. */
static void exti_happens(nh_part *p, chip *c, int line) {
    if (c->exti.emr >> line & 1) {
        nh_cortex_wakes(p, &arm, c);
        c->replan = true;
    }
    if (c->exti.pr >> line & 1)
        return;
    c->exti.pr |= BIT(line);
    exti_irqs(p, c);
}

static void exti_edge(nh_part *p, chip *c, int line, bool high) {
    if (!((high ? c->exti.rtsr : c->exti.ftsr) >> line & 1))
        return;
    exti_happens(p, c, line);
    adc_line(p, c, line);
    dac_line(p, c, line);
}

static void exti_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(&c->exti, 0, sizeof c->exti);
    exti_irqs(p, c);
}

static uint32_t exti_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const uint32_t words[] = {c->exti.imr, c->exti.emr, c->exti.rtsr, c->exti.ftsr, c->exti.swier, c->exti.pr};
    if (reg > EXTI_PR || bytes != 4) {
        no_register(p, "EXTI", reg);
        return 0;
    }
    stays(p, c, NEVER);
    return words[reg / 4];
}

static void exti_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (bytes != 4)
        reg = ~0u;
    value &= EXTI_LINES;
    switch (reg) {
    case EXTI_IMR:
        c->exti.imr = value;
        break;
    case EXTI_EMR:
        c->exti.emr = value;
        break;
    case EXTI_RTSR:
        c->exti.rtsr = value;
        ports_sort(c);
        break;
    case EXTI_FTSR:
        c->exti.ftsr = value;
        ports_sort(c);
        break;
    case EXTI_SWIER:
        c->exti.swier |= value;
        for (uint32_t rest = value; rest; rest &= rest - 1)
            exti_happens(p, c, __builtin_ctz(rest));
        break;
    case EXTI_PR:
        c->exti.pr &= ~value;
        c->exti.swier &= ~value;
        break;
    default:
        no_register(p, "EXTI", reg);
        return;
    }
    exti_irqs(p, c);
}

static const block_kind exti_kind = {.read = exti_read, .write = exti_write, .reset = exti_reset};

/* ------------------------------------------------------------------ reset */

/* When the supply comes: which pads the package has, and their levels */
static void pads_find(nh_part *p, chip *c) {
    memset(c->pin_of, NO_PIN, sizeof c->pin_of);
    memset(c->pad_of, NO_PAD, sizeof c->pad_of);
    for (int pad = 0; pad < PADS; pad++) {
        if (pin_texts[pad][0] < '0' || pin_texts[pad][0] > '9')
            continue;
        int pin = atoi(pin_texts[pad]);
        c->pin_of[pad] = (uint8_t)pin;
        c->pad_of[pin] = (uint8_t)pad;
        if (nh_level(p, pin))
            c->raw[pad >> 4] |= (uint16_t)BIT(pad & 15);
    }
}
