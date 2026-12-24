/* pins.c - pads: GPIO (RM chapter 9), the signals that alternate functions bring to them, SYSCFG
 * (RM chapter 10) and the detection of edges (EXTI, RM chapter 15). */

#define PIN_TEXT(port, bit) [P##port##bit] = TEXT(PIN_P##port##bit),
/* The number of a pin as text, or the name of its macro if this package has no such pin */
static const char *const pin_texts[PADS] = {PAD_LIST(PIN_TEXT)};

/* Signals that nothing here knows */
#define SIG_CK SIG_OTHER
#define SIG_DE SIG_OTHER /* the same pads and functions as RTS, RM 38.5.21 */
#define SIG_CKIN SIG_OTHER
#define SIG_MCK SIG_OTHER
#define SIG_SD SIG_OTHER
#define SIG_WS SIG_OTHER
#define SIG_IN1 SIG_OTHER
#define SIG_IN2 SIG_OTHER
#define SIG_SYNC SIG_OTHER
#define SIG_MCO SIG_OTHER
#define SIG_EVENTOUT SIG_OTHER
#define SIG_OUT2 SIG_OTHER
#define SIG_REFIN SIG_OTHER
#define SIG_CK1 SIG_OTHER
#define SIG_CK2 SIG_OTHER
#define SIG_D1 SIG_OTHER
#define SIG_D2 SIG_OTHER
#define SIG_D3 SIG_OTHER
#define SIG_FS_A SIG_OTHER
#define SIG_FS_B SIG_OTHER
#define SIG_MCLK_A SIG_OTHER
#define SIG_MCLK_B SIG_OTHER
#define SIG_SCK_A SIG_OTHER
#define SIG_SCK_B SIG_OTHER
#define SIG_SD_A SIG_OTHER
#define SIG_SD_B SIG_OTHER
#define SIG_IR_OUT SIG_OTHER
#define SIG_TRACECLK SIG_OTHER
#define SIG_SLEEP SIG_OTHER
#define SIG_TRACED0 SIG_OTHER
#define SIG_TRACED1 SIG_OTHER
#define SIG_TRACED2 SIG_OTHER
#define SIG_TRACED3 SIG_OTHER
#define SIG_FRSTX1 SIG_OTHER
#define SIG_FRSTX2 SIG_OTHER

typedef struct function {
    uint8_t pad, number, block, signal;
    const char *name;
} function;
#define PAD_AF(pad, number, block, signal) {pad, number, B_##block, SIG_##signal, #block "_" #signal},
/* One of a block that nothing here knows */
#define PAD_OTHER(pad, number, block, signal) {pad, number, B_##block, SIG_OTHER, #block "_" #signal},
static const function functions[] = {
#include PADS_FILE
};
#undef PAD_AF
#undef PAD_OTHER
enum { FUNCTIONS = sizeof functions / sizeof *functions };
/* A pad brings out at most that many signals at once, such as SPI2_SCK and I2S2_CK. */
#define FOR_FUNCTIONS(f, which, number_)                                                                               \
    for (const function *f = functions; f < functions + FUNCTIONS; f++)                                                \
        if (f->pad == (which) && f->number == (number_))

#define PAD_FORMAT "P%c%d"
#define PAD_NAME(pad) "ABCDEFG"[(pad) >> 4], (pad) & 15

enum { MODE_IN, MODE_OUT, MODE_ALTERNATE, MODE_ANALOG };
#define NRST PG10
#define BOOT0 PB8

static bool bonded(const chip *c, int pad) {
    return c->pin_of[pad] != NO_PIN;
}

static uint32_t pad_mode(const chip *c, int pad) {
    return c->port[pad >> 4].moder >> 2 * (pad & 15) & 3;
}

static uint32_t pad_function(const chip *c, int pad) {
    return c->port[pad >> 4].afr[pad >> 3 & 1] >> 4 * (pad & 7) & 15;
}

/* The reset pin as shipped (RM 9.3.16), those of an oscillator that runs (RM 9.3.13), and those of USB. */
static bool pad_taken(const chip *c, int pad) {
    if (pad == NRST || usb_has(c, pad))
        return true;
    if (pad == PF0 || pad == PF1)
        return oscillator_wanted(c, O_HSE) && (pad == PF0 || !(c->rcc.cr & HSEBYP));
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
        if (out != NH_Z && b->kind == &timer_kind && timer_pulses(c, b->n, f->signal))
            out = PULSES;
        if (out == NH_Z)
            continue;
        if (result != NH_Z)
            nh_fault(p, "two peripherals drive " PAD_FORMAT " at the same time", PAD_NAME(pad));
        result = out;
    }
    return result;
}

/* DS12589 table 12, note 6: the chip pulls PB6 down while PA9 is high, and PB4 while PA10 is, as a USB-C
 * socket without a supply wants it, until UCPD1_DBDIS is set (RM 6.4.3). Not as a pull but as an error, for
 * nobody who uses the pin wants that. The pins as a reset leaves them are used by nobody. */
#define DBDIS BIT(14)
static void check_dead_battery(nh_part *p, const chip *c, int pad) {
    int by = pad == PB6 ? PA9 : PA10;
    uint32_t mode = pad_mode(c, pad);
    bool used = mode == MODE_IN || mode == MODE_OUT || (mode == MODE_ALTERNATE && pad_function(c, pad));
    bool high = c->raw[0] >> (by & 15) & 1 || c->drive[by] == NH_HIGH || c->drive[by] == PULSES;
    if (used && high && !(c->pwr.cr3 & DBDIS))
        nh_fault(p,
                 PAD_FORMAT " is pulled down with 5.1 kohm while " PAD_FORMAT " is high: UCPD1_DBDIS in PWR_CR3 is "
                            "not set (RM 6.4.3)",
                 PAD_NAME(pad), PAD_NAME(by));
}

static void dead_battery(nh_part *p, const chip *c) {
    if (c->held)
        return;
    check_dead_battery(p, c, PB4);
    check_dead_battery(p, c, PB6);
}

static void pad_drives(nh_part *p, chip *c, int pad, nh_out drive) {
    if (c->drive[pad] == drive)
        return;
    c->drive[pad] = (uint8_t)drive;
    if (drive != PULSES) /* which timer.c starts */
        nh_drive(p, c->pin_of[pad], drive);
    if (pad == PA9 || pad == PA10)
        dead_battery(p, c);
}

static nh_out pad_wants(nh_part *p, chip *c, int pad) {
    const port *port = &c->port[pad >> 4];
    uint32_t mode = pad_mode(c, pad), bit = BIT(pad & 15);
    if (pad == NRST)
        return c->due[WAIT_RELEASE] != NEVER ? NH_LOW : NH_Z;
    if (pad_taken(c, pad)) {
        if (mode == MODE_OUT || mode == MODE_ALTERNATE)
            nh_fault(p, PAD_FORMAT " belongs to an oscillator (RM 9.3.13) or to USB, which runs, and puts nothing out",
                     PAD_NAME(pad));
        return NH_Z;
    }
    nh_out drive = NH_Z;
    if (mode == MODE_OUT)
        drive = port->odr & bit ? NH_HIGH : NH_LOW;
    else if (mode == MODE_ALTERNATE)
        drive = alternate(p, c, pad);
    return drive == NH_HIGH && (port->otyper & bit) ? NH_Z : drive;
}

/* RM 9.3.12: an analog pin has no pull-up, but may have a pull-down. */
static nh_out pad_pulls(const chip *c, int pad) {
    uint32_t pull = c->port[pad >> 4].pupdr >> 2 * (pad & 15) & 3;
    if (pad == NRST)
        return NH_HIGH;
    return pull == 1 && pad_mode(c, pad) != MODE_ANALOG ? NH_HIGH : pull == 2 ? NH_LOW : NH_Z;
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

/* Many programs, ST's own among them, write MODER first and then AFR. In between, a pin has the function 0, which
 * it may not have: that is worth a message only if it stays so. */
#define FUNCTION_GRACE (100 * NH_US)
static void functions_due(nh_part *p, chip *c, int n) {
    (void)n;
    for (int pad = 0; pad < PADS; pad++) {
        uint32_t number = pad_function(c, pad);
        bool any = !bonded(c, pad) || pad_mode(c, pad) != MODE_ALTERNATE;
        FOR_FUNCTIONS(f, pad, number)
        any = true;
        if (!any)
            nh_fault(p, PAD_FORMAT " has no alternate function %u", PAD_NAME(pad), (unsigned)number);
    }
}

static void connect(nh_part *p, chip *c, int pad, uint32_t number) {
    int known = 0, any = 0;
    FOR_FUNCTIONS(f, pad, number) {
        any++;
        const block_kind *kind = blocks[f->block].kind;
        if (f->signal == SIG_OTHER || (!kind->in && !kind->out && f->block != B_SYS))
            continue;
        known++;
        uint8_t *pads = c->pads_of[f->block][f->signal];
        if (pads[1])
            nh_fault(p, "%s is on more than two pins, " PAD_FORMAT " is not modelled", f->name, PAD_NAME(pad));
        else
            pads[pads[0] != 0] = (uint8_t)(pad + 1);
        signal_in(p, c, f);
    }
    if (!any)
        wait_time(c, WAIT_FUNCTIONS, c->now + FUNCTION_GRACE);
    else if (!known)
        nh_fault(p, "the alternate function %u of " PAD_FORMAT " is not modelled", (unsigned)number, PAD_NAME(pad));
}

/* ------------------------------------------------------------------- pads */

static uint32_t exti_ports(const chip *c, int line) {
    return c->syscfg.exticr[line >> 2] >> 4 * (line & 3) & 15;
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
        bool wakes = exti_ports(c, bit) == (uint32_t)n && ((c->exti.rtsr[0] | c->exti.ftsr[0]) & BIT(bit));
        if (mode == MODE_ALTERNATE || wakes || pad == NRST || usb_has(c, pad))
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
    /* RM 9.3.12: an analog pin reads 0. */
    bool seen = pad_mode(c, pad) != MODE_ANALOG && (c->raw[pad >> 4] >> (pad & 15) & 1);
    if (seen != sees(c, pad))
        pad_changes(p, c, pad, seen);
    if (pad == PB4 || pad == PB6)
        dead_battery(p, c);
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
    if (pad == NRST)
        nrst_edge(p, c, high);
    if (usb_has(c, pad))
        usb_line(p, c);
    if (high && (pad == PA9 || pad == PA10))
        dead_battery(p, c);
    if (pad_mode(c, pad) != MODE_ANALOG && high != sees(c, pad))
        pad_changes(p, c, pad, high);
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
    GPIO_BRR = 0x28,
};
#define LCKK BIT(16)

/* RM 9.4.1 to 9.4.4: the pins for debugging are set up after a reset, all others analog. */
static void gpio_reset(nh_part *p, chip *c, int n) {
    port *port = &c->port[n];
    if (!c->held)
        for (int bit = 0; bit < 16; bit++)
            if (pad_mode(c, 16 * n + bit) == MODE_ALTERNATE)
                disconnect(p, c, 16 * n + bit, pad_function(c, 16 * n + bit));
    uint16_t idr = port->idr;
    *port = (struct port){.moder = 0xffffffff, .idr = idr};
    if (n == 0) {
        port->moder = 0xabffffff;
        port->ospeedr = 0x0c000000;
        port->pupdr = 0x64000000;
    } else if (n == 1) {
        port->moder = 0xfffffebf;
        port->pupdr = 0x00000100;
    }
    for (int pad = 16 * n; pad < 16 * n + 16; pad++)
        if (pad_mode(c, pad) == MODE_ALTERNATE)
            connect(p, c, pad, 0);
    port_refresh(p, c, n);
}

/* RM 9.4.8: the key is to be written 1, 0, 1 and then read, while the other bits stay. After that the
 * settings of the pins named are fixed. */
enum { UNLOCKED, KEY_1, KEY_10, KEY_101, FIXED_PINS };

static uint32_t gpio_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    port *port = &c->port[n];
    uint32_t *const words[] = {&port->moder, &port->otyper, &port->ospeedr, &port->pupdr,  NULL, &port->odr,
                               NULL,         NULL,          &port->afr[0],  &port->afr[1], NULL};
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
            nh_fault(p, PAD_FORMAT " is locked by GPIOx_LCKR and keeps its settings (RM 9.3.6)",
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
    if (changed && (functions_change || word == &port->otyper))
        timers_rewired(p, c);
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
        nh_fault(p, "GPIOx_IDR can only be read (RM 9.4.5)");
        break;
    case GPIO_ODR:
        port_puts(p, c, port, merged(port->odr, value, at, bytes) & 0xffff);
        break;
    case GPIO_BSRR: /* RM 9.4.7: setting wins */
        port_puts(p, c, port, (port->odr & ~(low >> 16)) | (low & 0xffff));
        break;
    case GPIO_LCKR:
        if (bytes < 4)
            nh_fault(p, "GPIOx_LCKR takes only accesses of 32 bits while its key is written (RM 9.4.8)");
        gpio_lock(port, value);
        break;
    case GPIO_AFRL:
        gpio_configure(p, c, n, &port->afr[0], merged(port->afr[0], value, at, bytes), 0, 4);
        break;
    case GPIO_AFRH:
        gpio_configure(p, c, n, &port->afr[1], merged(port->afr[1], value, at, bytes), 8, 4);
        break;
    case GPIO_BRR:
        port_puts(p, c, port, port->odr & ~low);
        break;
    default:
        no_register(p, "a GPIO port", reg);
    }
}

static const block_kind gpio_kind = {.read = gpio_read, .write = gpio_write, .reset = gpio_reset};

/* ----------------------------------------------------------------- SYSCFG */

enum {
    SYSCFG_MEMRMP = 0x00,
    SYSCFG_CFGR1 = 0x04,
    SYSCFG_EXTICR1 = 0x08,
    SYSCFG_EXTICR4 = 0x14,
    SYSCFG_SCSR = 0x18,
    SYSCFG_CFGR2 = 0x1c,
    SYSCFG_SWPR = 0x20,
    SYSCFG_SKR = 0x24,
    VREFBUF_CSR = 0x30,
    VREFBUF_CCR = 0x34,
};

static void exti_ports_changed(nh_part *p, chip *c) {
    (void)p;
    for (int n = 0; n < PORTS; n++)
        port_sort(c, n);
}

static void syscfg_reset(nh_part *p, chip *c, int n) {
    (void)n;
    c->syscfg.cfgr1 = 0x7c000000;
    memset(c->syscfg.exticr, 0, sizeof c->syscfg.exticr);
    exti_ports_changed(p, c);
}

static uint32_t syscfg_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word == SYSCFG_CFGR1)
        value = c->syscfg.cfgr1;
    else if (word >= SYSCFG_EXTICR1 && word <= SYSCFG_EXTICR4)
        value = c->syscfg.exticr[(word - SYSCFG_EXTICR1) / 4];
    else if (word == SYSCFG_CFGR2)
        value = c->syscfg.cfgr2;
    else if (word == SYSCFG_SWPR)
        value = c->syscfg.swpr;
    else if (word == VREFBUF_CSR)
        value = 2; /* off, and its pin at high impedance, RM 23.4.1 */
    else if (word > VREFBUF_CCR)
        no_register(p, "SYSCFG", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void syscfg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    value = merged(syscfg_read(p, c, n, word, 4), value, reg & 3, bytes);
    if (word == SYSCFG_MEMRMP) {
        if (value)
            refuse(p, "another memory than the flash at address 0 (SYSCFG_MEMRMP)");
    } else if (word == SYSCFG_CFGR1) {
        if ((value ^ 0x7c000000) & 0xfc000000)
            refuse(p, "an interrupt of the floating point unit (FPU_IE in SYSCFG_CFGR1)");
        c->syscfg.cfgr1 = value & 0xfcff0300;
    } else if (word >= SYSCFG_EXTICR1 && word <= SYSCFG_EXTICR4) {
        c->syscfg.exticr[(word - SYSCFG_EXTICR1) / 4] = value & 0xffff;
        exti_ports_changed(p, c);
    } else if (word == SYSCFG_CFGR2) {
        /* No parity or ECC error, no lockup and no detector of the supply ever trips a break here. */
        c->syscfg.cfgr2 |= value & 15; /* RM 10.2.8: set by software, cleared by a reset */
    } else if (word == SYSCFG_SWPR) {
        if (value & ~c->syscfg.swpr)
            refuse(p, "write protection of the CCM SRAM (SYSCFG_SWPR)");
    } else if (word == VREFBUF_CSR) {
        if (value & 1)
            refuse(p, "the internal reference voltage buffer (ENVR in VREFBUF_CSR)");
    } else if (word == SYSCFG_SCSR || word == SYSCFG_SKR) {
        refuse(p, "erasing the CCM SRAM (SYSCFG_SCSR)");
    } else {
        no_register(p, "SYSCFG", reg);
    }
}

static const block_kind syscfg_kind = {.read = syscfg_read, .write = syscfg_write, .reset = syscfg_reset};

/* ------------------------------------------------------------------- EXTI */

enum { EXTI_IMR = 0x00, EXTI_EMR = 0x04, EXTI_RTSR = 0x08, EXTI_FTSR = 0x0c, EXTI_SWIER = 0x10, EXTI_PR = 0x14 };
/* RM table 101: lines that detect edges; the others only wake the chip from a Stop mode, which is
 * refused. The G431 has the comparators 1 to 4 (lines 21, 22, 29 and 30),
 * the G474 also 5 to 7 (31 to 33). */
#ifdef CHIP_IS_BIG
#define IRQ_COMP4 IRQ_COMP4_5_6
static const uint32_t exti_edges[2] = {0xe07bffff, 0x00000303};
#else
static const uint32_t exti_edges[2] = {0x607bffff, 0x00000300};
#endif
static const uint32_t exti_direct[2] = {0x1f840000, 0x00000c3c};

/* RM table 100, by line */
static int exti_irq(int line) {
    if (line <= 4)
        return IRQ_EXTI0 + line;
    if (line <= 15)
        return line <= 9 ? IRQ_EXTI9_5 : IRQ_EXTI15_10;
    switch (line) {
    case 16:
    case 40:
    case 41:
        return IRQ_PVD_PVM;
    case 17:
        return IRQ_RTC_ALARM;
    case 19:
        return IRQ_RTC_TAMP;
    case 20:
        return IRQ_RTC_WKUP;
    case 21:
    case 22:
    case 29:
        return IRQ_COMP1_2_3;
#ifdef CHIP_IS_BIG
    case 33:
        return IRQ_COMP7;
#endif
    default:
        return IRQ_COMP4;
    }
}

/* Lines that ask for an interrupt, and all lines that share theirs with them */
static void exti_irqs(nh_part *p, chip *c) {
    uint64_t on = 0, served = 0;
    for (int line = 0; line < 64; line++) {
        if (!(exti_edges[line >> 5] >> (line & 31) & 1))
            continue;
        uint64_t bit = 1ull << line;
        served |= bit;
        if (c->exti.pr[line >> 5] & c->exti.imr[line >> 5] & BIT(line & 31))
            on |= bit;
    }
    while (served) {
        int irq = exti_irq(__builtin_ctzll(served));
        bool asks = false;
        for (uint64_t rest = served; rest; rest &= rest - 1) {
            int line = __builtin_ctzll(rest);
            if (exti_irq(line) != irq)
                continue;
            served &= ~(1ull << line);
            asks |= on >> line & 1;
        }
        irq_line(p, c, irq, asks);
    }
}

/* RM 15.3.6: the pending bit is set only for a line whose interrupt is not masked; an event leaves
 * none. */
static void exti_happens(nh_part *p, chip *c, int line) {
    int n = line >> 5;
    uint32_t bit = BIT(line & 31);
    if (c->exti.emr[n] & bit) {
        nh_cortex_wakes(p, &arm, c);
        c->replan = true;
    }
    /* RM figure 35 shows no mask before the other peripherals; that one of the two has to be open is an
     * assumption, which holds for whoever follows ST's examples. */
    if (line < 16 && ((c->exti.emr[n] | c->exti.imr[n]) & bit))
        adc_line(p, c, line), dac_line(p, c, line);
    if (c->exti.imr[n] & bit && !(c->exti.pr[n] & bit)) {
        c->exti.pr[n] |= bit;
        exti_irqs(p, c);
    }
}

static void exti_edge(nh_part *p, chip *c, int line, bool high) {
    const uint32_t *edges = high ? c->exti.rtsr : c->exti.ftsr;
    if (edges[line >> 5] >> (line & 31) & 1)
        exti_happens(p, c, line);
}

static void exti_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(&c->exti, 0, sizeof c->exti);
    memcpy(c->exti.imr, exti_direct, sizeof exti_direct);
}

static uint32_t exti_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    int half = reg >= 0x20;
    if (reg >= 0x38 || bytes != 4 || (reg & 0x1f) > EXTI_PR) {
        no_register(p, "EXTI", reg);
        return 0;
    }
    stays(p, c, NEVER);
    switch (reg & 0x1f) {
    case EXTI_IMR:
        return c->exti.imr[half];
    case EXTI_EMR:
        return c->exti.emr[half];
    case EXTI_RTSR:
        return c->exti.rtsr[half];
    case EXTI_FTSR:
        return c->exti.ftsr[half];
    case EXTI_SWIER:
        return c->exti.pr[half];
    default:
        return c->exti.pr[half];
    }
}

static void exti_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    int half = reg >= 0x20;
    if (reg >= 0x38 || bytes != 4) {
        no_register(p, "EXTI", reg);
        return;
    }
    switch (reg & 0x1f) {
    case EXTI_IMR:
        c->exti.imr[half] = value & (exti_edges[half] | exti_direct[half]);
        break;
    case EXTI_EMR:
        c->exti.emr[half] = value & (exti_edges[half] | exti_direct[half]);
        break;
    case EXTI_RTSR:
        c->exti.rtsr[half] = value & exti_edges[half];
        exti_ports_changed(p, c);
        break;
    case EXTI_FTSR:
        c->exti.ftsr[half] = value & exti_edges[half];
        exti_ports_changed(p, c);
        break;
    case EXTI_SWIER:
        for (uint32_t rest = value & exti_edges[half]; rest; rest &= rest - 1)
            exti_happens(p, c, 32 * half + __builtin_ctz(rest));
        break;
    case EXTI_PR:
        c->exti.pr[half] &= ~value;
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
    memset(c->heard, 0, sizeof c->heard);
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
