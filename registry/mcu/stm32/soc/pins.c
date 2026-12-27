/* pins.c - pads: GPIO (RM chapter 9) and the signals that alternate functions bring to them. SYSCFG
 * and the detection of edges are in exti_g4.c and exti_g0.c. */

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
/* Of an STM32G0, where some signals have other names */
#define SIG_ETR1 SIG_ETR
#define SIG_BK SIG_BKIN
#define SIG_BK2 SIG_BKIN2
#define SIG_SWDIO SIG_JTMS_SWDIO
#define SIG_SWCLK SIG_JTCK_SWCLK
#define SIG_OSC_EN SIG_OTHER
#define SIG_OSC32_EN SIG_OTHER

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
    for (const function *f = functions + c->functions_at[which]; f < functions + FUNCTIONS && f->pad == (which); f++)  \
        if (f->number == (number_))

#define PAD_FORMAT "P%c%d"
#define PAD_NAME(pad) "ABCDEFG"[(pad) >> 4], (pad) & 15

enum { MODE_IN, MODE_OUT, MODE_ALTERNATE, MODE_ANALOG };

static bool bonded(const chip *c, int pad) {
    return c->pin_of[pad] != NO_PIN;
}

static uint32_t pad_mode(const chip *c, int pad) {
    return c->port[pad >> 4].moder >> 2 * (pad & 15) & 3;
}

static uint32_t pad_function(const chip *c, int pad) {
    return c->port[pad >> 4].afr[pad >> 3 & 1] >> 4 * (pad & 7) & 15;
}

/* Those of USB, which not every chip has */
static bool pad_of_usb(const chip *c, int pad) {
#ifdef CHIP_IS_G0
    (void)c;
    (void)pad;
    return false;
#else
    return usb_has(c, pad);
#endif
}

/* The reset pin as shipped (RM 9.3.16), those of an oscillator that runs (RM 9.3.13), and those of USB. */
static bool pad_taken(const chip *c, int pad) {
    if (pad == NRST || pad_of_usb(c, pad))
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

#ifndef CHIP_IS_G0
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
#endif

static bool brings_mco(const chip *c, int pad) {
    const uint8_t *pads = c->pads_of[B_RCC][SIG_MCO];
    return pads[0] == pad + 1 || pads[1] == pad + 1;
}

static void mco_begins(nh_part *p, chip *c, int pad) {
    nh_pwm(p, c->pin_of[pad], hertz_of(c->rcc.mco), 0.5);
}

static void pad_drives(nh_part *p, chip *c, int pad, nh_out drive) {
    if (c->drive[pad] == drive)
        return;
    c->drive[pad] = (uint8_t)drive;
    if (drive != PULSES)
        nh_drive(p, c->pin_of[pad], drive);
    else if (brings_mco(c, pad))
        mco_begins(p, c, pad); /* the others are begun by timer.c */
#ifndef CHIP_IS_G0
    if (pad == PA9 || pad == PA10)
        dead_battery(p, c);
#endif
}

static nh_out pad_wants(nh_part *p, chip *c, int pad) {
    const port *port = &c->port[pad >> 4];
    uint32_t mode = pad_mode(c, pad), bit = BIT(pad & 15);
    if (pad == NRST)
        return c->due[WAIT_RELEASE] != NEVER ? NH_LOW : NH_Z;
    if (pad_taken(c, pad)) {
        if (mode == MODE_OUT || mode == MODE_ALTERNATE)
            nh_fault(p,
                     PAD_FORMAT " belongs to an oscillator (" CITE(
                         "9.3.13", "7.3.14") ") or to USB, which runs, and puts nothing out",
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

#define PULSES_MOST 1e8 /* Hz, what nh_pwm() takes */

/* The clock at MCO has come, gone or changed. */
static void mco_follows(nh_part *p, chip *c) {
    uint64_t period = mco_period(c);
    if (hertz_of(period) > PULSES_MOST) {
        refuse(p, "a clock above 100 MHz at the pin MCO (MCOPRE in RCC_CFGR divides it)");
        period = 0;
    }
    if (period == c->rcc.mco)
        return;
    bool goes_on = period && c->rcc.mco;
    c->rcc.mco = period;
    for (int i = 0; i < 2; i++) {
        int pad = c->pads_of[B_RCC][SIG_MCO][i] - 1;
        if (goes_on && pad >= 0 && c->drive[pad] == PULSES)
            mco_begins(p, c, pad);
    }
    if (!goes_on)
        pad_out(p, c, B_RCC, SIG_MCO);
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
    for (int pad = 0; pad < PADS; pad++) {
        uint32_t number = pad_function(c, pad);
        if (!bonded(c, pad) || pad_mode(c, pad) != MODE_ALTERNATE)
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
        if (mode == MODE_ALTERNATE || wakes || pad == NRST || pad_of_usb(c, pad))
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
#ifndef CHIP_IS_G0
    if (pad == PB4 || pad == PB6)
        dead_battery(p, c);
#endif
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
#ifndef CHIP_IS_G0
    if (usb_has(c, pad))
        usb_line(p, c);
    if (high && (pad == PA9 || pad == PA10))
        dead_battery(p, c);
#endif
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

/* RM 9.4.1 to 9.4.4: the pins for debugging are set up after a reset, all others analog. An STM32G0
 * has no JTAG (RM0444 7.5.1 to 7.5.4). */
static void gpio_reset(nh_part *p, chip *c, int n) {
    port *port = &c->port[n];
    if (!c->held)
        for (int bit = 0; bit < 16; bit++)
            if (pad_mode(c, 16 * n + bit) == MODE_ALTERNATE)
                disconnect(p, c, 16 * n + bit, pad_function(c, 16 * n + bit));
    uint16_t idr = port->idr;
    *port = (struct port){.moder = 0xffffffff, .idr = idr};
    bool jtag = CORE == NH_CORTEX_M4F;
    if (n == 0) {
        port->moder = jtag ? 0xabffffff : 0xebffffff;
        port->ospeedr = 0x0c000000;
        port->pupdr = jtag ? 0x64000000 : 0x24000000;
    } else if (n == 1 && jtag) {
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
    uint32_t changed = levels ^ port->odr, pads = changed & port->plain;
    int first = 16 * (int)(port - c->port);
    if (changed & ~port->plain && nh_switches_one(changed)) {
        int pad = first + __builtin_ctz(changed);
        if (bonded(c, pad) && pad_mode(c, pad) != MODE_OUT && pad_mode(c, pad) != MODE_ALTERNATE)
            nh_level_set(p, c->pin_of[pad], false);
    }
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
            nh_fault(p, PAD_FORMAT " is locked by GPIOx_LCKR and keeps its settings (" CITE("9.3.6", "7.3.7") ")",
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
    for (int bit = 0; word == &port->moder && bit < 16; bit++) {
        uint32_t mode = pad_mode(c, 16 * n + bit);
        if ((changed >> bit & 1) && (mode == MODE_OUT || mode == MODE_ALTERNATE))
            nh_level_set(p, c->pin_of[16 * n + bit], true);
    }
    /* The two wires of SWD are the function 0 of PA13 and PA14. */
    for (int pad = 13; n == 0 && functions_change && pad <= 14; pad++)
        if (changed >> pad & 1)
            nh_debugger_off(p, c->pin_of[pad], pad_mode(c, pad) != MODE_ALTERNATE || pad_function(c, pad) != 0);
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
        nh_fault(p, "GPIOx_IDR can only be read (" CITE("9.4.5", "7.5.5") ")");
        break;
    case GPIO_ODR:
        port_puts(p, c, port, merged(port->odr, value, at, bytes) & 0xffff);
        break;
    case GPIO_BSRR: /* RM 9.4.7: setting wins */
        port_puts(p, c, port, (port->odr & ~(low >> 16)) | (low & 0xffff));
        break;
    case GPIO_LCKR:
        if (bytes < 4)
            nh_fault(p,
                     "GPIOx_LCKR takes only accesses of 32 bits while its key is written (" CITE("9.4.8", "7.5.8") ")");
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

/* ------------------------------------------------------------------ reset */

/* When the supply comes: which pads the package has, and their levels */
static void pads_find(nh_part *p, chip *c) {
    memset(c->pin_of, NO_PIN, sizeof c->pin_of);
    /* The table lists one pad after the other. */
    for (int pad = 0; pad < PADS; pad++)
        c->functions_at[pad] = FUNCTIONS;
    for (int i = FUNCTIONS - 1; i >= 0; i--)
        c->functions_at[functions[i].pad] = (uint16_t)i;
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
