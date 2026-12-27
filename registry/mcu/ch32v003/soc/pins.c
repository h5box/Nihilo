/* pins.c - pads: GPIO (RM 7.3), what the peripherals do with them (AFIO, RM 7.2), and the
 * detection of edges (EXTI, RM 6.4). */

#define BONDED 0xffff06u /* the pads that exist: PA1, PA2, PC0 to PC7, PD0 to PD7 */

static const uint8_t pin_of_pad[PADS] = {
    [PA1] = PIN_PA1, [PA2] = PIN_PA2, [PC0] = PIN_PC0, [PC1] = PIN_PC1, [PC2] = PIN_PC2, [PC3] = PIN_PC3,
    [PC4] = PIN_PC4, [PC5] = PIN_PC5, [PC6] = PIN_PC6, [PC7] = PIN_PC7, [PD0] = PIN_PD0, [PD1] = PIN_PD1,
    [PD2] = PIN_PD2, [PD3] = PIN_PD3, [PD4] = PIN_PD4, [PD5] = PIN_PD5, [PD6] = PIN_PD6, [PD7] = PIN_PD7,
};
static const uint8_t pad_of_pin[] = {
    [PIN_PA1] = PA1, [PIN_PA2] = PA2, [PIN_PC0] = PC0, [PIN_PC1] = PC1, [PIN_PC2] = PC2, [PIN_PC3] = PC3,
    [PIN_PC4] = PC4, [PIN_PC5] = PC5, [PIN_PC6] = PC6, [PIN_PC7] = PC7, [PIN_PD0] = PD0, [PIN_PD1] = PD1,
    [PIN_PD2] = PD2, [PIN_PD3] = PD3, [PIN_PD4] = PD4, [PIN_PD5] = PD5, [PIN_PD6] = PD6, [PIN_PD7] = PD7,
};

/* ------------------------------------------------------------- remapping */

/* AFIO_PCFR1, RM 7.3.2.1 */
#define SPI1_RM BIT(0)
#define PA1PA2_RM BIT(15)
#define ADC_ETRGINJ_RM BIT(17)
#define ADC_ETRGREG_RM BIT(18)
#define TIM1_IREMAP BIT(23)
#define SWCFG (7u << 24)
#define SWIO_OFF (4u << 24)

/* RM tables 7-7 to 7-12; the row is the value of the remapping field. */
enum { T1_ETR, T1_CH1, T1_CH2, T1_CH3, T1_CH4, T1_BKIN, T1_CH1N, T1_CH2N, T1_CH3N, T1_PADS };
static const uint8_t tim1_pads[4][T1_PADS] = {
    {PC5, PD2, PA1, PC3, PC4, PC2, PD0, PA2, PD1},
    {PC5, PC6, PC7, PC0, PD3, PC1, PC3, PC4, PD1},
    {PD4, PD2, PA1, PC3, PC4, PC2, PD0, PA2, PD1},
    {PC2, PC4, PC7, PC5, PD4, PC1, PC3, PD2, PC6},
};
static const uint8_t tim2_pads[4][4] = {
    {PD4, PD3, PC0, PD7},
    {PC5, PC2, PD2, PC1},
    {PC1, PD3, PC0, PD7},
    {PC1, PC7, PD6, PD5},
};
enum { UART_TX, UART_RX, UART_CTS, UART_RTS, UART_PADS };
static const uint8_t usart_pads[4][UART_PADS] = {
    {PD5, PD6, PD3, PC2},
    {PD0, PD1, PC3, PC2},
    {PD6, PD5, PC6, PC7},
    {PC0, PC1, PC6, PC7},
};
enum { I2C_SCL, I2C_SDA };
static const uint8_t i2c_pads[4][2] = {{PC2, PC1}, {PD1, PD0}, {PC5, PC6}, {PC5, PC6}};

static const uint8_t *tim1_map(const chip *c) {
    return tim1_pads[c->pcfr1 >> 6 & 3];
}

static const uint8_t *tim2_map(const chip *c) {
    return tim2_pads[c->pcfr1 >> 8 & 3];
}

static const uint8_t *usart_map(const chip *c) {
    return usart_pads[(c->pcfr1 >> 2 & 1) | (c->pcfr1 >> 20 & 2)];
}

static const uint8_t *i2c_map(const chip *c) {
    return i2c_pads[(c->pcfr1 >> 1 & 1) | (c->pcfr1 >> 21 & 2)];
}

/* The pad of an output of a timer, or -1. */
static int timer_pad(const chip *c, int n, int channel, bool second) {
    if (n)
        return second ? -1 : tim2_map(c)[channel];
    return second && channel == 3 ? -1 : tim1_map(c)[(second ? T1_CH1N : T1_CH1) + channel];
}

/* What the peripherals drive onto a pad in alternate mode. One that has
 * switched its output off leaves the pad alone, like TIMx with OCx_EN = 0. */
static nh_out alternate(nh_part *p, const chip *c, int pad) {
    nh_out out[8], result = NH_Z;
    int n = 0;
    for (int channel = 0; channel < 4; channel++) {
        for (int second = 0; second < 2; second++)
            if (timer_pad(c, 0, channel, second) == pad)
                out[n++] = timer_out(c, 0, channel, second);
        if (timer_pad(c, 1, channel, false) == pad)
            out[n++] = timer_out(c, 1, channel, false);
    }
    if (usart_map(c)[UART_TX] == pad)
        out[n++] = usart_out(c);
    if (i2c_map(c)[I2C_SCL] == pad || i2c_map(c)[I2C_SDA] == pad)
        out[n++] = i2c_out(c, i2c_map(c)[I2C_SCL] == pad);
    for (int i = 0; i < n; i++) {
        if (out[i] == NH_Z)
            continue;
        if (result != NH_Z)
            nh_fault(p, "two peripherals drive P%c%d at the same time", "ACD"[pad >> 3], pad & 7);
        result = out[i];
    }
    return result;
}

/* ------------------------------------------------------------------- pads */

enum { ANALOG = 0, PULLED = 8 }; /* values of a CFGLR field for inputs */

static uint32_t pad_mode(const chip *c, int pad) {
    return c->cfglr[pad >> 3] >> (4 * (pad & 7)) & 15;
}

/* SWIO and NRST keep their pads until AFIO and the option bytes free them. */
static bool pad_taken(const chip *c, int pad) {
    return pad == PD7 || (pad == PD1 && (c->pcfr1 & SWCFG) != SWIO_OFF);
}

/* The port that a line of EXTI listens to, or -1. RM 7.3.2.2 */
static int exti_port(const chip *c, int line) {
    static const int8_t ports[] = {0, -1, 1, 2};
    return ports[c->exticr >> (2 * line) & 3];
}

/* The level that the digital part sees has changed. */
static void pad_seen(nh_part *p, chip *c, int pad, bool high) {
    c->seen ^= BIT(pad);
    int line = pad & 7;
    if (exti_port(c, line) == pad >> 3)
        exti_edge(c, line, high);
    if (c->standby)
        supply_current(p, c);
    else
        pins_inputs(p, c);
}

static void pad_refresh(nh_part *p, chip *c, int pad) {
    if (!(BONDED & BIT(pad)))
        return;
    uint32_t mode = pad_mode(c, pad);
    bool high = c->outdr[pad >> 3] >> (pad & 7) & 1;
    nh_out drive = NH_Z, pull = pad == PD7 ? NH_HIGH : NH_Z;
    if (mode == PULLED && pad != PD7) {
        pull = high ? NH_HIGH : NH_LOW;
    } else if ((mode & 3) && !pad_taken(c, pad)) {
        drive = mode & 8 ? alternate(p, c, pad) : high ? NH_HIGH : NH_LOW;
        if ((mode & 4) && drive == NH_HIGH)
            drive = NH_Z;
    }
    if (c->drive[pad] != drive)
        nh_drive(p, pin_of_pad[pad], drive);
    if (c->pull[pad] != pull)
        nh_pull(p, pin_of_pad[pad], pull);
    c->drive[pad] = (uint8_t)drive;
    c->pull[pad] = (uint8_t)pull;
    /* RM 7.2.2: an analog input switches its Schmitt trigger off and reads 0. */
    bool seen = mode != ANALOG && (c->raw & BIT(pad));
    if (seen != ((c->seen & BIT(pad)) != 0))
        pad_seen(p, c, pad, seen);
}

/* The pads of a port that a peripheral drives. */
static uint32_t alternates(const chip *c, int port) {
    uint32_t fields = c->cfglr[port], set = 0;
    for (uint32_t rest = (fields | fields >> 1) & fields >> 3 & 0x11111111; rest; rest &= rest - 1)
        set |= BIT(__builtin_ctz(rest) / 4);
    return set;
}

/* Keeps at hand what follows from the modes of the pads: in `special` those of a port that do
 * more than to put out their bit of OUTDR, and whether a peripheral drives any; in `drains` those
 * that only pull down; in `digital`, bit = pad, those whose Schmitt trigger is on. */
#define PERIPHERAL BIT(8)
static void port_sort(chip *c, int port) {
    uint32_t special = alternates(c, port) ? PERIPHERAL : 0, drains = 0, digital = 0;
    for (int bit = 0; bit < 8; bit++) {
        int pad = 8 * port + bit;
        uint32_t mode = pad_mode(c, pad);
        if (!(mode & 3) || mode & 8 || pad_taken(c, pad) || !(BONDED & BIT(pad)))
            special |= BIT(bit);
        drains |= mode & 4 ? BIT(bit) : 0;
        digital |= mode != ANALOG ? BIT(bit) : 0;
    }
    c->special[port] = special;
    c->drains[port] = drains;
    c->digital = (c->digital & ~(0xffu << 8 * port)) | digital << 8 * port;
}

static void pads_refresh(nh_part *p, chip *c) {
    for (int port = 0; port < 3; port++)
        port_sort(c, port);
    for (int pad = 0; pad < PADS; pad++)
        pad_refresh(p, c, pad);
}

/* Whether a pad whose Schmitt trigger is on hangs between the levels. Each is asked, because each is named. The
 * one of the debugger does not count until the program takes it: the notes on standby of ch32fun leave it as it is and
 * measure what the datasheet says. */
static bool inputs_hang(nh_part *p, const chip *c) {
    bool any = false;
    for (int pad = 0; pad < PADS; pad++) {
        if ((BONDED & c->digital & BIT(pad)) && c->drive[pad] == NH_Z && !(pad == PD1 && pad_taken(c, pad)))
            any |= nh_hangs(p, pin_of_pad[pad]);
    }
    return any;
}

/* The input cell of a pad reports a new level. */
static void pad_level(nh_part *p, chip *c, int pad, bool high) {
    if (high == ((c->raw & BIT(pad)) != 0))
        return;
    c->raw ^= BIT(pad);
    if (pad == PD7)
        reset_pin(p, c, high);
    if (pad_mode(c, pad) != ANALOG && high != ((c->seen & BIT(pad)) != 0))
        pad_seen(p, c, pad, high);
}

/* The same for one that nobody listens to. */
static void pad_shows(chip *c, int pad, bool high) {
    c->raw = (c->raw & ~BIT(pad)) | (uint32_t)high << pad;
    c->seen = c->raw & c->digital;
}

static bool sees(const chip *c, int pad) {
    return c->seen >> pad & 1;
}

/* RM tables 7-13 and 7-14 */
static int adc_pad(const chip *c, int group) {
    if (group == REGULAR)
        return c->pcfr1 & ADC_ETRGREG_RM ? PC2 : PD3;
    return c->pcfr1 & ADC_ETRGINJ_RM ? PA2 : PD1;
}

/* RM 12.5: with a single wire, the receiver listens to TX. */
static int usart_pad(const chip *c) {
    return usart_map(c)[c->usart.ctlr3 & BIT(3) ? UART_TX : UART_RX];
}

/* Tells every peripheral the levels of its inputs. They ignore what has not
 * changed. */
static void pins_inputs(nh_part *p, chip *c) {
    const uint8_t *one = tim1_map(c), *two = tim2_map(c), *i2c = i2c_map(c);
    for (int channel = 0; channel < 4; channel++) {
        timer_input(p, c, 0, channel, sees(c, one[T1_CH1 + channel]));
        timer_input(p, c, 1, channel, sees(c, two[channel]));
    }
    timer_input(p, c, 0, 4, sees(c, one[T1_ETR]));
    timer_input(p, c, 1, 4, sees(c, two[0]));
    timer_break(p, c, sees(c, one[T1_BKIN]));
    usart_line(p, c, sees(c, usart_pad(c)));
    i2c_lines(p, c, sees(c, i2c[I2C_SCL]), sees(c, i2c[I2C_SDA]));
    adc_pin(p, c, REGULAR, sees(c, adc_pad(c, REGULAR)));
    adc_pin(p, c, INJECTED, sees(c, adc_pad(c, INJECTED)));
}

/* The pads to which a peripheral listens; what the others do only shows in GPIOx_INDR. After a
 * reset of its own the receiver takes its line to be high, and hears of the true level when any
 * pad changes. */
static uint32_t pads_heard(const chip *c) {
    const uint8_t *one = tim1_map(c), *two = tim2_map(c), *i2c = i2c_map(c);
    uint32_t set = BIT(PD7) | BIT(usart_pad(c)) | BIT(adc_pad(c, REGULAR)) | BIT(adc_pad(c, INJECTED));
    for (int i = T1_ETR; timer_clocked(c, 0) && i < T1_BKIN; i++)
        set |= BIT(one[i]);
    if (timer_may_break(c))
        set |= BIT(one[T1_BKIN]);
    for (int i = 0; timer_clocked(c, 1) && i < 4; i++)
        set |= BIT(two[i]);
    if (c->apb1_on & APB1_I2C)
        set |= BIT(i2c[I2C_SCL]) | BIT(i2c[I2C_SDA]);
    for (int line = 0; line < 8; line++)
        if (((c->rten | c->ften) & BIT(line)) && exti_port(c, line) >= 0)
            set |= BIT(8 * exti_port(c, line) + line);
    return c->usart.line == sees(c, usart_pad(c)) ? set : ~0u;
}

/* ------------------------------------------------------------------- GPIO */

enum { GPIO_CFGLR = 0x00, GPIO_INDR = 0x08, GPIO_OUTDR = 0x0c, GPIO_BSHR = 0x10, GPIO_BCR = 0x14, GPIO_LCKR = 0x18 };
#define LCKK BIT(16)

static void port_refresh(nh_part *p, chip *c, int port) {
    port_sort(c, port);
    for (int bit = 0; bit < 8; bit++)
        pad_refresh(p, c, 8 * port + bit);
}

/* A port puts out other levels. The pads of peripherals are looked at each time: the dead time of
 * an output may end in this very cycle. */
static void port_puts(nh_part *p, chip *c, int port, uint32_t levels) {
    uint32_t pads = (levels ^ c->outdr[port]) | alternates(c, port);
    for (uint32_t rest = levels ^ c->outdr[port]; rest; rest &= rest - 1) {
        int pad = 8 * port + __builtin_ctz(rest);
        uint32_t mode = pad_mode(c, pad);
        /* OUTDR also chooses the pull of an input, and programs set all of them at once. */
        if (!(mode & 3) && mode != 8 && (BONDED & BIT(pad)) && !pad_taken(c, pad))
            nh_level_set(p, pin_of_pad[pad], false);
    }
    c->outdr[port] = levels;
    for (; pads; pads &= pads - 1)
        pad_refresh(p, c, 8 * port + __builtin_ctz(pads));
}

/* The same if only pads change that do nothing else. False, and nothing is done, if others do. */
static bool port_puts_plainly(nh_part *p, chip *c, int port, uint32_t levels) {
    uint32_t pads = levels ^ c->outdr[port];
    if ((pads | PERIPHERAL) & c->special[port])
        return false;
    c->outdr[port] = levels;
    for (; pads; pads &= pads - 1) {
        int bit = __builtin_ctz(pads), pad = 8 * port + bit;
        nh_out drive = !(levels >> bit & 1) ? NH_LOW : c->drains[port] >> bit & 1 ? NH_Z : NH_HIGH;
        c->drive[pad] = (uint8_t)drive;
        nh_drive(p, pin_of_pad[pad], drive);
    }
    return true;
}

/* What OUTDR holds after a write of a register; false if that has nothing to do with it. */
static bool port_levels(const chip *c, int port, uint32_t reg, uint32_t value, uint32_t *levels) {
    uint32_t low = value & 0xff, out = c->outdr[port];
    switch (reg) {
    case GPIO_OUTDR:
        *levels = low;
        return true;
    case GPIO_BSHR: /* RM 7.3.1.4: setting wins */
        *levels = (out & ~(value >> 16)) | low;
        return true;
    case GPIO_BCR:
        *levels = out & ~low;
        return true;
    }
    return false;
}

static void gpio_clear(chip *c, int port) {
    c->cfglr[port] = 0x44444444;
    c->outdr[port] = c->lckr[port] = 0;
    c->lock_step[port] = 0;
}

static void gpio_reset(nh_part *p, chip *c, int port) {
    gpio_clear(c, port);
    port_refresh(p, c, port);
}

/* RM 7.3.1.6: the key is to be written 1, 0, 1 and read as 0 while the other
 * bits stay. After that the settings of the pins named are fixed. */
enum { UNLOCKED, KEY_1, KEY_10, KEY_101, FIXED_PINS };

static uint32_t gpio_read(nh_part *p, chip *c, int port, uint32_t reg) {
    switch (reg) {
    case GPIO_CFGLR:
        nh_core_shows(p, &c->cfglr[port], 4);
        return c->cfglr[port];
    case GPIO_INDR:
        nh_core_shows(p, (const uint8_t *)&c->seen + port, 1);
        return c->seen >> (8 * port) & 0xff;
    case GPIO_OUTDR:
        nh_core_shows(p, &c->outdr[port], 4);
        return c->outdr[port];
    case GPIO_BSHR:
    case GPIO_BCR:
        stays(p, c, NEVER);
        return 0;
    case GPIO_LCKR:
        if (c->lock_step[port] == FIXED_PINS)
            return c->lckr[port] | LCKK;
        if (c->lock_step[port] == KEY_101)
            c->lock_step[port] = FIXED_PINS;
        return c->lckr[port];
    }
    no_register(p, "a GPIO port", reg);
    return 0;
}

static void gpio_lock(chip *c, int port, uint32_t value) {
    static const uint8_t next[] = {[UNLOCKED] = KEY_1, [KEY_1] = KEY_10, [KEY_10] = KEY_101, [KEY_101] = UNLOCKED};
    uint8_t *step = &c->lock_step[port];
    if (*step == FIXED_PINS)
        return;
    bool key = value & LCKK, expected = *step != KEY_1;
    bool same = *step == UNLOCKED || (value & 0xff) == c->lckr[port];
    *step = key == expected && same ? next[*step] : UNLOCKED;
    c->lckr[port] = value & 0xff;
}

static void gpio_configure(nh_part *p, chip *c, int port, uint32_t value) {
    uint32_t old = c->cfglr[port];
    for (int bit = 0; bit < 8; bit++) {
        uint32_t field = 15u << (4 * bit), mode = value >> (4 * bit) & 15;
        int pad = 8 * port + bit;
        if (!(BONDED & BIT(pad)) || !((value ^ old) & field))
            continue;
        if (c->lock_step[port] == FIXED_PINS && (c->lckr[port] & BIT(bit))) {
            nh_fault(p, "P%c%d is locked by GPIOx_LCKR, its mode stays", "ACD"[port], bit);
            value = (value & ~field) | (old & field);
        } else if (mode == 12) {
            nh_fault(p, "P%c%d is set to the reserved input mode 11b (RM 7.3.1.1)", "ACD"[port], bit);
        } else if ((mode & 3) && pad_taken(c, pad)) {
            nh_fault(p, pad == PD7 ? "PD7 is the reset pin as shipped and cannot be an output"
                                   : "PD1 is the debug pin until AFIO_PCFR1.SWCFG is 100b and cannot be an output");
        } else if ((mode & 3) || mode == 8) {
            nh_level_set(p, pin_of_pad[pad], true);
        }
    }
    c->cfglr[port] = value;
}

static void gpio_write(nh_part *p, chip *c, int port, uint32_t reg, uint32_t value) {
    uint32_t levels;
    if (port_levels(c, port, reg, value, &levels)) {
        port_puts(p, c, port, levels);
        return;
    }
    switch (reg) {
    case GPIO_CFGLR:
        gpio_configure(p, c, port, value);
        port_refresh(p, c, port);
        break;
    case GPIO_LCKR:
        if (value & BIT(8))
            nh_fault(p, "the key of the lock is bit 16 of GPIOx_LCKR (RM 7.3.1.6), not bit 8 as in WCH's header");
        gpio_lock(c, port, value);
        break;
    default:
        no_register(p, "a GPIO port", reg);
    }
}

/* ------------------------------------------------------------------- AFIO */

enum { AFIO_PCFR1 = 0x04, AFIO_EXTICR = 0x08 };

static void afio_changed(nh_part *p, chip *c) {
    pads_refresh(p, c);
    pins_inputs(p, c);
}

static void afio_reset(nh_part *p, chip *c) {
    c->pcfr1 = c->exticr = 0;
    afio_changed(p, c);
}

static uint32_t afio_read(nh_part *p, chip *c, uint32_t reg) {
    if (reg == AFIO_PCFR1)
        return c->pcfr1;
    if (reg == AFIO_EXTICR)
        return c->exticr;
    no_register(p, "AFIO", reg);
    return 0;
}

static void afio_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    if (reg == AFIO_PCFR1) {
        if (value & PA1PA2_RM)
            refuse(p, "the crystal on PA1 and PA2 (PA1PA2_RM in AFIO_PCFR1)");
        if (value & TIM1_IREMAP)
            refuse(p, "LSI as input of TIM1_CH1 (TIM1_IREMAP in AFIO_PCFR1)");
        c->pcfr1 = value & (0x076603c6 | SPI1_RM); /* SPI1 itself is refused in soc.c */
        nh_debugger_off(p, PIN_PD1, (c->pcfr1 & SWCFG) == SWIO_OFF);
    } else if (reg == AFIO_EXTICR) {
        for (int line = 0; line < 8; line++)
            if ((value >> (2 * line) & 3) == 1)
                nh_fault(p, "EXTI%d is set to port code 01b, which RM 7.3.2.2 does not describe", line);
        c->exticr = value & 0xffff;
    } else {
        no_register(p, "AFIO", reg);
        return;
    }
    afio_changed(p, c);
}

/* ------------------------------------------------------------------- EXTI */

enum {
    EXTI_INTENR = 0x00,
    EXTI_EVENR = 0x04,
    EXTI_RTENR = 0x08,
    EXTI_FTENR = 0x0c,
    EXTI_SWIEVR = 0x10,
    EXTI_INTFR = 0x14,
};
enum { EXTI_LINES = 10, EXTI_PVD = 8, EXTI_AWU = 9 };
#define EXTI_ALL (BIT(EXTI_LINES) - 1)

static void exti_irqs(chip *c) {
    uint32_t on = c->extif & c->inten;
    irq_line(c, IRQ_EXTI, on & 0xff);
    irq_line(c, IRQ_PVD, on & BIT(EXTI_PVD));
    irq_line(c, IRQ_AWU, on & BIT(EXTI_AWU));
}

/* RM 6.4.2: a line used for events leaves no flag to clear. That a line which is
 * switched off leaves none either is an assumption. */
static void exti_edge(chip *c, int line, bool high) {
    if (!((high ? c->rten : c->ften) & BIT(line)))
        return;
    c->extif |= c->inten & BIT(line);
    if (c->even & BIT(line))
        core_event(c);
    exti_irqs(c);
}

static uint32_t exti_read(nh_part *p, chip *c, uint32_t reg) {
    stays(p, c, NEVER);
    switch (reg) {
    case EXTI_INTENR:
        return c->inten;
    case EXTI_EVENR:
        return c->even;
    case EXTI_RTENR:
        return c->rten;
    case EXTI_FTENR:
        return c->ften;
    case EXTI_SWIEVR:
        return 0;
    case EXTI_INTFR:
        return c->extif;
    }
    no_register(p, "EXTI", reg);
    return 0;
}

static void exti_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    value &= EXTI_ALL;
    switch (reg) {
    case EXTI_INTENR:
        c->inten = value;
        break;
    case EXTI_EVENR:
        c->even = value;
        break;
    case EXTI_RTENR:
        c->rten = value;
        break;
    case EXTI_FTENR:
        c->ften = value;
        break;
    case EXTI_SWIEVR:
        c->extif |= value;
        if (value & c->even)
            core_event(c);
        break;
    case EXTI_INTFR:
        c->extif &= ~value;
        break;
    default:
        no_register(p, "EXTI", reg);
    }
    exti_irqs(c);
}
