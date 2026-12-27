/* pins.c - pads: IO MUX and GPIO matrix (TRM chapter 5). */

static const uint8_t pin_of_pad[PADS] = {
    [0] = PIN_IO0,   [1] = PIN_IO1,   [2] = PIN_IO2,   [3] = PIN_IO3,   [4] = PIN_IO4,
    [5] = PIN_IO5,   [6] = PIN_IO6,   [7] = PIN_IO7,   [8] = PIN_IO8,   [9] = PIN_IO9,
    [10] = PIN_IO10, [18] = PIN_IO18, [19] = PIN_IO19, [20] = PIN_IO20, [21] = PIN_IO21,
};
static const uint8_t pad_of_pin[] = {
    [PIN_IO0] = 0,   [PIN_IO1] = 1,   [PIN_IO2] = 2,   [PIN_IO3] = 3,   [PIN_IO4] = 4,
    [PIN_IO5] = 5,   [PIN_IO6] = 6,   [PIN_IO7] = 7,   [PIN_IO8] = 8,   [PIN_IO9] = 9,
    [PIN_IO10] = 10, [PIN_IO18] = 18, [PIN_IO19] = 19, [PIN_IO20] = 20, [PIN_IO21] = 21,
};
#define BONDED 0x3c07ffu /* those the module leads out; 11 to 17 belong to its flash */

/* Offsets / 4 */
enum {
    GPIO_OUT = 0x04 / 4,
    GPIO_OUT_SET,
    GPIO_OUT_CLEAR,
    GPIO_ENABLE = 0x20 / 4,
    GPIO_ENABLE_SET,
    GPIO_ENABLE_CLEAR,
    GPIO_STRAP = 0x38 / 4,
    GPIO_IN = 0x3c / 4,
    GPIO_STATUS = 0x44 / 4,
    GPIO_STATUS_SET,
    GPIO_STATUS_CLEAR,
    GPIO_CPU_INT = 0x5c / 4,
    GPIO_PIN = 0x74 / 4,
    GPIO_IN_SEL = 0x154 / 4,
    GPIO_OUT_SEL = 0x554 / 4,
    MUX_PAD = 0x04 / 4,
};
#define PIN_OPEN_DRAIN BIT(2)
#define PIN_WAKEUP BIT(10)
#define PIN_INT_ENA BIT(13)
#define IN_INV BIT(5)
#define IN_MATRIX BIT(6)
#define OUT_INV BIT(8)
#define OUT_ENABLE_BIT BIT(9)
#define OUT_ENABLE_INV BIT(10)
#define FUN_WPD BIT(7)
#define FUN_WPU BIT(8)
#define FUN_IE BIT(9)
#define FUN_DRIVE (3u << 10)

#define GPIO_ALL 0x3ffffffu
static const reg gpio_regs[] = {
    {GPIO_OUT_SET, 1, ACTS, 0, GPIO_ALL, "GPIO_OUT_W1TS_REG"},
    {GPIO_OUT_CLEAR, 1, ACTS, 0, GPIO_ALL, "GPIO_OUT_W1TC_REG"},
    {GPIO_IN, 1, SHOWN, 0, 0, "GPIO_IN_REG"},
    {GPIO_OUT, 1, PLAIN, 0, GPIO_ALL, "GPIO_OUT_REG"},
    {GPIO_ENABLE, 1, PLAIN, 0, GPIO_ALL, "GPIO_ENABLE_REG"},
    {GPIO_ENABLE_SET, 1, ACTS, 0, GPIO_ALL, "GPIO_ENABLE_W1TS_REG"},
    {GPIO_ENABLE_CLEAR, 1, ACTS, 0, GPIO_ALL, "GPIO_ENABLE_W1TC_REG"},
    {GPIO_STRAP, 1, SHOWN, 0, 0, "GPIO_STRAP_REG"},
    {GPIO_STATUS, 1, PLAIN, 0, GPIO_ALL, "GPIO_STATUS_REG"},
    {GPIO_STATUS_SET, 1, ACTS, 0, GPIO_ALL, "GPIO_STATUS_W1TS_REG"},
    {GPIO_STATUS_CLEAR, 1, ACTS, 0, GPIO_ALL, "GPIO_STATUS_W1TC_REG"},
    {GPIO_CPU_INT, 1, SHOWN, 0, 0, "GPIO_PCPU_INT_REG"},
    {GPIO_PIN, 26, PLAIN, 0, PIN_OPEN_DRAIN | 7 << 7 | PIN_WAKEUP | PIN_INT_ENA, "GPIO_PINn_REG"},
    {GPIO_IN_SEL, INPUTS, PLAIN, 0, 0x7f, "GPIO_FUNCn_IN_SEL_CFG_REG"},
    {GPIO_OUT_SEL, 26, PLAIN, SIGNAL_GPIO, 0x7ff, "GPIO_FUNCn_OUT_SEL_CFG_REG"},
};
/* The strength of a pad. It is that after a reset at each that leads out, for the package gives one resistance. */
#define FUN_DRV (3u << 10)
/* What a pad does in Light-sleep instead of the rest, if SLP_SEL is set, TRM register 5.20. ESP-IDF sets it for all. */
#define SLP_OE BIT(0)
#define SLP_SEL BIT(1)
#define SLP_WPD BIT(2)
#define SLP_WPU BIT(3)
#define SLP_IE BIT(4)
#define PAD_CAN (FUN_WPD | FUN_WPU | FUN_IE | 7 << 12 | SLP_OE | SLP_SEL | SLP_WPD | SLP_WPU | SLP_IE)
static const reg mux_regs[] = {
    {MUX_PAD, PADS, PLAIN, 0x0b00, PAD_CAN, "IO_MUX_GPIOn_REG"},
};

/* What the registers of the pads hold when the program starts: DS table 2-1 in the words of the
 * registers. That IO20 and IO21 stay with the serial port of the ROM is read off its output. */
static void pads_init(chip *c) {
    static const uint16_t ie = FUN_IE, up = FUN_WPU;
    static const uint16_t at_reset[PADS] = {
        [2] = ie, [3] = ie,      [4] = ie,  [5] = ie,       [6] = ie | up,  [7] = ie,
        [8] = ie, [9] = ie | up, [10] = ie, [20] = ie | up, [21] = ie | up,
    };
    for (int pad = 0; pad < PADS; pad++) {
        bool function_1 = !(pad >= 4 && pad <= 7) && pad < 20;
        c->mux[MUX_PAD + pad] = at_reset[pad] | 2u << 10 | (uint32_t)function_1 << 12;
    }
}

/* ------------------------------------------------------------ the outputs */

typedef struct output {
    bool known, on, high;
} output;

static output uart_output(const chip *c, int n);
static void uarts_wire(nh_part *p, chip *c);
static output ledc_output(const chip *c, int n);
static output spi_output(const chip *c, uint32_t signal);
static output rmt_output(const chip *c);
static output i2s_output(void);

static output signal_output(const chip *c, uint32_t signal, int pad) {
    if (signal == SIGNAL_GPIO)
        return (output){true, c->gpio[GPIO_ENABLE] >> pad & 1, c->gpio[GPIO_OUT] >> pad & 1};
    if (signal == SIGNAL_U0TXD || signal == SIGNAL_U1TXD)
        return uart_output(c, signal == SIGNAL_U1TXD);
    if (signal - SIGNAL_LEDC < LEDC_CHANNELS)
        return ledc_output(c, (int)(signal - SIGNAL_LEDC));
    if (signal == SIGNAL_SPI_CLK || signal == SIGNAL_SPI_D)
        return spi_output(c, signal);
    if (signal - SIGNAL_I2SO_BCK < 3)
        return i2s_output();
    if (signal == SIGNAL_RMT)
        return rmt_output(c);
    if (signal == SIGNAL_TWAI) /* recessive as long as nothing is sent */
        return (output){true, true, true};
    return (output){0};
}

static uint32_t function_of(const chip *c, int pad) {
    return c->mux[MUX_PAD + pad] >> 12 & 7;
}

/* Whether the matrix has a say. IO_MUX, DS table 2-4: at some pads function 0 is something else. */
static bool pad_in_matrix(const chip *c, int pad) {
    uint32_t function = function_of(c, pad);
    return function == 1 || (function == 0 && (pad < 4 || (pad > 7 && pad < 20)));
}

/* The register of a pad with its input and pulls as they are now */
static uint32_t pad_mux(const chip *c, int pad) {
    uint32_t mux = c->mux[MUX_PAD + pad];
    if (c->dozes != DOZING || !(mux & SLP_SEL))
        return mux;
    return (mux & ~(uint32_t)(FUN_WPD | FUN_WPU | FUN_IE)) | (mux & SLP_WPD ? FUN_WPD : 0) |
           (mux & SLP_WPU ? FUN_WPU : 0) | (mux & SLP_IE ? FUN_IE : 0);
}

static nh_out pad_drives(nh_part *p, const chip *c, int pad) {
    if (!c->enabled || !(BONDED & BIT(pad)))
        return NH_Z;
    uint32_t mux = c->mux[MUX_PAD + pad];
    bool asleep = c->dozes == DOZING && mux & SLP_SEL;
    if (asleep && !(mux & SLP_OE))
        return NH_Z;
    if (!pad_in_matrix(c, pad)) {
        /* Function 0 of 4 to 7 is JTAG, which without a debugger drives nothing. */
        if (function_of(c, pad) || pad != 21)
            return NH_Z;
        return uart_output(c, 0).high ? NH_HIGH : NH_LOW;
    }
    uint32_t select = c->gpio[GPIO_OUT_SEL + pad];
    output out = signal_output(c, select & 0xff, pad);
    bool on = select & OUT_ENABLE_BIT ? c->gpio[GPIO_ENABLE] >> pad & 1 : out.on;
    if (!asleep && on == ((select & OUT_ENABLE_INV) != 0))
        return NH_Z;
    if (!out.known) {
        nh_fault(p, "signal %u of the GPIO matrix, chosen for IO%d, is not modelled", (unsigned)(select & 0xff), pad);
        return NH_Z;
    }
    if (pad_of_usb(c, pad)) {
        nh_fault(p, "IO%d is to be an output while it belongs to the USB port (USB_SERIAL_JTAG_USB_PAD_ENABLE)", pad);
        return NH_Z;
    }
    bool high = out.high != ((select & OUT_INV) != 0);
    return !high ? NH_LOW : c->gpio[GPIO_PIN + pad] & PIN_OPEN_DRAIN ? NH_Z : NH_HIGH;
}

static nh_out pad_pulls(const chip *c, int pad) {
    if (!c->enabled || !(BONDED & BIT(pad)))
        return NH_Z;
    uint32_t mux = pad_mux(c, pad);
    return mux & FUN_WPU ? NH_HIGH : mux & FUN_WPD ? NH_LOW : NH_Z;
}

/* ------------------------------------------------------------- the inputs */

/* Those that a peripheral here listens to. `direct` is the pad that function 0 connects without
 * the matrix; what the others hear as long as IN_MATRIX is 0 is not published, it is taken to
 * be high. */
typedef struct listener {
    uint8_t signal, direct;
    void (*hears)(nh_part *p, chip *c, int n, bool high);
    uint8_t n;
} listener;
enum { NO_PAD = 0xff };
static const listener listeners[] = {
    {SIGNAL_U0RXD, 20, uart_line, 0},
    {SIGNAL_U1RXD, NO_PAD, uart_line, 1},
};
enum { LISTENERS = sizeof listeners / sizeof listeners[0] };

/* The pad an input is connected to, or NO_PAD with the level it has instead. */
static int input_pad(const chip *c, const listener *l, bool *level) {
    uint32_t select = c->gpio[GPIO_IN_SEL + l->signal], from = select & 31;
    *level = true;
    if (!(select & IN_MATRIX))
        return l->direct != NO_PAD && function_of(c, l->direct) == 0 ? l->direct : NO_PAD;
    *level = from != 31; /* TRM 5.4.2: 30 is a constant 1, 31 a constant 0 */
    return from < PADS ? (int)from : NO_PAD;
}

static bool input_level(const chip *c, const listener *l) {
    bool level;
    int pad = input_pad(c, l, &level);
    if (pad != NO_PAD)
        level = c->seen >> pad & 1;
    return level != ((c->gpio[GPIO_IN_SEL + l->signal] & IN_INV) != 0);
}

static void inputs_changed(nh_part *p, chip *c) {
    for (int i = 0; i < LISTENERS; i++) {
        bool high = input_level(c, &listeners[i]);
        if (high == ((c->inputs & BIT(i)) != 0))
            continue;
        c->inputs ^= BIT(i);
        listeners[i].hears(p, c, listeners[i].n, high);
    }
}

static uint32_t gpio_asks(const chip *c) {
    uint32_t set = c->gpio[GPIO_STATUS];
    for (int pad = 0; pad < PADS; pad++)
        if (!(c->gpio[GPIO_PIN + pad] & PIN_INT_ENA))
            set &= ~BIT(pad);
    return set;
}

/* TRM register 5.13, INT_TYPE. The bit in GPIO_STATUS comes whether the interrupt is enabled or
 * not; a level sets it again as long as it lasts. */
static void gpio_look(chip *c) {
    if (c->dozes) {
        sleep_look(c);
        return;
    }
    uint32_t changed = c->seen ^ c->gpio_was;
    c->gpio_was = c->seen;
    for (int pad = 0; pad < PADS; pad++) {
        uint32_t type = c->gpio[GPIO_PIN + pad] >> 7 & 7;
        bool high = c->seen >> pad & 1, edge = changed >> pad & 1;
        if ((type == 1 && edge && high) || (type == 2 && edge && !high) || (type == 3 && edge) ||
            (type == 4 && !high) || (type == 5 && high))
            c->gpio[GPIO_STATUS] |= BIT(pad);
    }
    source(c, SOURCE_GPIO, gpio_asks(c));
}

static void seen_changed(nh_part *p, chip *c) {
    gpio_look(c);
    inputs_changed(p, c);
}

/* The digital part sees what the input cell reports while FUN_IE is set. */
static uint32_t pads_seen(const chip *c) {
    uint32_t open = 0;
    for (int pad = 0; pad < PADS; pad++)
        if (pad_mux(c, pad) & FUN_IE)
            open |= BIT(pad);
    return c->raw & open;
}

static uint32_t pads_heard(const chip *c) {
    uint32_t set = c->port.attached ? BIT(DM_PAD) | BIT(DP_PAD) : 0;
    for (int pad = 0; pad < PADS; pad++)
        if (c->gpio[GPIO_PIN + pad] >> 7 & 7)
            set |= BIT(pad);
    for (int i = 0; i < LISTENERS; i++) {
        bool level;
        int pad = input_pad(c, &listeners[i], &level);
        if (pad != NO_PAD)
            set |= BIT(pad);
    }
    return set;
}

/* ------------------------------------------------------------ the changes */

static void pad_refresh(nh_part *p, chip *c, int pad) {
    nh_out drive = pad_drives(p, c, pad), pull = pad_pulls(c, pad);
    if (c->drive[pad] != drive)
        nh_drive(p, pin_of_pad[pad], drive);
    if (c->pull[pad] != pull)
        nh_pull(p, pin_of_pad[pad], pull);
    c->drive[pad] = (uint8_t)drive;
    c->pull[pad] = (uint8_t)pull;
}

/* Another setting of anything here. */
static void pads_changed(nh_part *p, chip *c) {
    usb_wires(p, c);
    for (int pad = 0; pad < PADS; pad++)
        pad_refresh(p, c, pad);
    c->heard = pads_heard(c);
    c->seen = pads_seen(c);
    seen_changed(p, c);
    uarts_wire(p, c);
}

/* A peripheral puts out something else. */
static void signal_changed(nh_part *p, chip *c, int signal) {
    for (int pad = 0; pad < PADS; pad++) {
        bool direct = pad == 21 && signal == SIGNAL_U0TXD && function_of(c, pad) == 0;
        if (direct || (pad_in_matrix(c, pad) && (c->gpio[GPIO_OUT_SEL + pad] & 0xff) == (uint32_t)signal))
            pad_refresh(p, c, pad);
    }
}

static uint32_t gpio_reads(const chip *c, uint32_t at) {
    return at == GPIO_IN ? c->seen : at == GPIO_STRAP ? c->strapping : gpio_asks(c);
}

/* The pads whose bits differ */
static void pads_put(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    uint32_t pads = (value ^ c->gpio[at]) & (BIT(PADS) - 1);
    c->gpio[at] = value;
    for (uint32_t rest = pads & BONDED; rest; rest &= rest - 1) {
        int pad = __builtin_ctz(rest);
        bool is_on = c->gpio[GPIO_ENABLE] >> pad & 1;
        if (is_on == (at == GPIO_ENABLE) && (is_on || nh_switches_one(pads)) &&
            (c->gpio[GPIO_OUT_SEL + pad] & 0xff) == SIGNAL_GPIO)
            nh_level_set(p, pin_of_pad[pad], is_on);
    }
    for (; pads; pads &= pads - 1)
        pad_refresh(p, c, __builtin_ctz(pads));
    /* A line is turned round like this. */
    if (at == GPIO_ENABLE)
        uarts_wire(p, c);
}

/* `old`: what the register held before; of those that act it is 0 */
static void gpio_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->gpio;
    switch (at) {
    case GPIO_OUT:
    case GPIO_ENABLE:
        r[at] = old;
        pads_put(p, c, at, value);
        break;
    case GPIO_OUT_SET:
    case GPIO_ENABLE_SET:
        pads_put(p, c, at - 1, r[at - 1] | value);
        break;
    case GPIO_OUT_CLEAR:
    case GPIO_ENABLE_CLEAR:
        pads_put(p, c, at - 2, r[at - 2] & ~value);
        break;
    case GPIO_STATUS_SET:
        r[GPIO_STATUS] |= value;
        break;
    case GPIO_STATUS_CLEAR:
        r[GPIO_STATUS] &= ~value;
        break;
    default:
        if ((at - GPIO_OUT_SEL < 26 && value & OUT_INV &&
             ((value & 0xff) == SIGNAL_U0TXD || (value & 0xff) == SIGNAL_U1TXD)) ||
            ((at == GPIO_IN_SEL + SIGNAL_U0RXD || at == GPIO_IN_SEL + SIGNAL_U1RXD) && value & IN_INV))
            refuse(p, "a serial line that rests at low, turned over by the GPIO matrix");
        if (at - GPIO_OUT_SEL < PADS && BONDED >> (at - GPIO_OUT_SEL) & 1 && (value & 0xff) != SIGNAL_GPIO)
            nh_level_set(p, pin_of_pad[at - GPIO_OUT_SEL], true);
        pads_changed(p, c);
    }
    if (at >= GPIO_STATUS)
        gpio_look(c);
}

static void mux_wrote(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    int pad = (int)at - MUX_PAD;
    if ((value & (FUN_WPU | FUN_WPD)) == (FUN_WPU | FUN_WPD))
        nh_fault(p, "IO%d is pulled up and down at the same time", pad);
    if ((value >> 12 & 7) > 1)
        refuse(p, "a function of a pad above 1 in IO_MUX");
    pads_changed(p, c);
}

/* The input cell of a pad reports another level. */
static void pad_level(nh_part *p, chip *c, int pad, bool high) {
    c->raw = (c->raw & ~BIT(pad)) | (uint32_t)high << pad;
    if (c->port.attached && (pad == DM_PAD || pad == DP_PAD))
        usb_line(c);
    if (!(pad_mux(c, pad) & FUN_IE) || high == ((c->seen & BIT(pad)) != 0))
        return;
    c->seen ^= BIT(pad);
    if (c->heard & BIT(pad))
        seen_changed(p, c);
    else
        c->gpio_was = c->seen;
}

/* ------------------------------------------- pins of the runtime's ports */

/* The pin that puts out a signal of the matrix, or NH_NOWHERE */
static int pin_sends(const chip *c, uint32_t signal) {
    for (int pad = 0; pad < PADS; pad++)
        if (BONDED & BIT(pad) && pad_in_matrix(c, pad) && (c->gpio[GPIO_OUT_SEL + pad] & 0xff) == signal &&
            c->drive[pad] != NH_Z)
            return pin_of_pad[pad];
    return NH_NOWHERE;
}

/* The pin that an input of the matrix listens to */
static int pin_hears(nh_part *p, const chip *c, uint8_t signal) {
    const listener l = {.signal = signal, .direct = NO_PAD};
    bool level;
    int pad = input_pad(c, &l, &level);
    if (pad == NO_PAD || !(BONDED & BIT(pad)))
        return NH_NOWHERE;
    if (!(c->mux[MUX_PAD + pad] & FUN_IE)) {
        nh_fault(p, "signal %u of the GPIO matrix listens to IO%d, whose input is off (FUN_IE)", signal, pad);
        return NH_NOWHERE;
    }
    return pin_of_pad[pad];
}
