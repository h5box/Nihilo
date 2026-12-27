/* pins.c - pads (DS 9.6, 9.11.3) with the latches that isolate them (DS 9.7), what the functions
 * bring to them (DS 9.4, 9.11.1), and their interrupts (DS 9.5). */

#define PIN_TEXT(n) TEXT(PIN_GPIO##n)
static const char *const pin_texts[PADS] = {
    PIN_TEXT(0),  PIN_TEXT(1),  PIN_TEXT(2),  PIN_TEXT(3),  PIN_TEXT(4),  PIN_TEXT(5),  PIN_TEXT(6),  PIN_TEXT(7),
    PIN_TEXT(8),  PIN_TEXT(9),  PIN_TEXT(10), PIN_TEXT(11), PIN_TEXT(12), PIN_TEXT(13), PIN_TEXT(14), PIN_TEXT(15),
    PIN_TEXT(16), PIN_TEXT(17), PIN_TEXT(18), PIN_TEXT(19), PIN_TEXT(20), PIN_TEXT(21), PIN_TEXT(22), PIN_TEXT(23),
    PIN_TEXT(24), PIN_TEXT(25), PIN_TEXT(26), PIN_TEXT(27), PIN_TEXT(28), PIN_TEXT(29)};

/* PADS_BANK0_GPIOn, DS 9.11.3 */
#define PAD_OD BIT(7)
#define PAD_IE BIT(6)
#define PAD_PUE BIT(3)
#define PAD_PDE BIT(2)
#define PAD_BITS (0xffu | PAD_ISO)
/* GPIOn_CTRL, DS 9.11.1 */
#define FUNCSEL 31u
#define FUNC_NULL 31u
#define OUTOVER(ctrl) ((ctrl) >> OUTOVER_SHIFT & 3)
#define OEOVER(ctrl) ((ctrl) >> OEOVER_SHIFT & 3)
#define INOVER(ctrl) ((ctrl) >> 16 & 3)
#define IRQOVER(ctrl) ((ctrl) >> 28 & 3)
#define OVER_OUTPUT (3u << OUTOVER_SHIFT | 3u << OEOVER_SHIFT)
#define CTRL_BITS (FUNCSEL | OVER_OUTPUT | 3u << 16 | 3u << 28)
enum { OVER_NOTHING, OVER_INVERT, OVER_LOW, OVER_HIGH };

static int pad_signal(const chip *c, int pad) {
    return function_signal(pad, c->io.ctrl[pad] & FUNCSEL);
}

static bool overridden(uint32_t over, bool was) {
    return over == OVER_NOTHING ? was : over == OVER_INVERT ? !was : over == OVER_HIGH;
}

/* The receiver of a UART that hears a line at rest, whatever the pad does */
static bool is_deaf(const chip *c, int pad) {
    int signal = pad_signal(c, pad);
    return signal < SIG_SPI0_RX && signal % 4 == 1 && INOVER(c->io.ctrl[pad]) == OVER_HIGH;
}

static uint32_t overrides(const chip *c, uint32_t seen) {
    return ((seen ^ c->pio.inverted) & ~c->pio.low) | c->pio.high;
}

/* Several pads that bring in the same signal are joined by OR, so without a pad it is 0 (DS 9.4). */
static bool signal_in(const chip *c, int signal) {
    bool high = false;
    for (uint32_t pads = c->io.with[signal]; pads; pads &= pads - 1) {
        int pad = __builtin_ctz(pads);
        high |= overridden(INOVER(c->io.ctrl[pad]), c->io.seen >> pad & 1);
    }
    return high;
}

/* ------------------------------------------------------------- what is put out */

static wire signal_out_of(const chip *c, int pad, int signal) {
    if (signal == SIG_SIO)
        return (wire){c->sio.out[0] >> pad & 1, c->sio.oe[0] >> pad & 1};
    if (signal >= SIG_NONE)
        return (wire){0};
    if (signal == SIG_USB_VBUS)
        return (wire){0};
    if (signal >= SIG_PIO0)
        return pio_out(c, signal - SIG_PIO0, pad);
    if (signal >= SIG_PWM)
        return pwm_out(c, signal - SIG_PWM);
    if (signal >= SIG_I2C0_SDA)
        return i2c_out(c, (signal - SIG_I2C0_SDA) / 2, signal % 2);
    if (signal >= SIG_SPI0_RX)
        return spi_out(c, (signal - SIG_SPI0_RX) / 4, signal % 4);
    return uart_out(c, signal / 4, signal % 4);
}

static nh_out pad_wants(const chip *c, int pad) {
    uint32_t ctrl = c->io.ctrl[pad];
    wire w = signal_out_of(c, pad, pad_signal(c, pad));
    if (!overridden(OEOVER(ctrl), w.drives) || (c->io.pad[pad] & PAD_OD))
        return NH_Z;
    return overridden(OUTOVER(ctrl), w.high) ? NH_HIGH : NH_LOW;
}

/* DS 9.6: both at once keep the level that is there. */
static nh_out pad_pulls(const chip *c, int pad) {
    switch (c->io.pad[pad] & (PAD_PUE | PAD_PDE)) {
    case PAD_PUE:
        return NH_HIGH;
    case PAD_PDE:
        return NH_LOW;
    case PAD_PUE | PAD_PDE:
        return c->raw >> pad & 1 ? NH_HIGH : NH_LOW;
    }
    return NH_Z;
}

static void pad_is(nh_part *p, chip *c, int pad, nh_out drive, nh_out pull) {
    if (c->drive[pad] != drive) {
        c->drive[pad] = (uint8_t)drive;
        nh_drive(p, c->pin_of[pad], drive);
    }
    if (c->pull[pad] != pull) {
        c->pull[pad] = (uint8_t)pull;
        nh_pull(p, c->pin_of[pad], pull);
    }
}

/* An isolated pad stays as it is. */
static void pad_out(nh_part *p, chip *c, int pad) {
    if (!(c->io.pad[pad] & PAD_ISO))
        pad_is(p, c, pad, pad_wants(c, pad), pad_pulls(c, pad));
}

static void pads_out(nh_part *p, chip *c, uint32_t pads) {
    for (; pads; pads &= pads - 1)
        pad_out(p, c, __builtin_ctz(pads));
}

static void signal_out(nh_part *p, chip *c, int signal) {
    pads_out(p, c, c->io.with[signal]);
}

/* ------------------------------------------------------------ what comes in */

enum { LEVEL_LOW, LEVEL_HIGH, EDGE_LOW, EDGE_HIGH };

/* INTR for the eight pads of one register */
static uint32_t pads_raw(const chip *c, int word) {
    uint32_t raw = c->io.edges[word];
    for (int i = 0; i < 8 && 8 * word + i < DIE_PADS; i++) {
        int pad = 8 * word + i;
        bool high = pad < PADS && (c->io.seen >> pad & 1);
        uint32_t over = IRQOVER(c->io.ctrl[pad]);
        raw |= BIT(overridden(over, high) ? LEVEL_HIGH : LEVEL_LOW) << 4 * i;
    }
    return raw;
}

static void pads_irq(nh_part *p, chip *c) {
    bool asks = false;
    for (int word = 0; word < (PADS + 7) / 8 && !asks; word++)
        asks = c->io.intf[word] || (c->io.inte[word] && (pads_raw(c, word) & c->io.inte[word]));
    irq_line(p, c, IRQ_IO_BANK0, asks);
}

static void pad_sort(chip *c, int pad) {
    int signal = pad_signal(c, pad);
    bool listens = signal < SIG_SPI0_RX ? signal % 4 == 1 || signal % 4 == 2
                   : signal >= SIG_PWM  ? signal < SIG_PIO0 && (signal == SIG_USB_VBUS || (signal - SIG_PWM) % 2)
                                        : signal >= SIG_I2C0_SDA;
    bool wakes = (c->io.inte[pad / 8] | c->io.intf[pad / 8]) >> 4 * (pad % 8) & 15;
    c->io.heard = (c->io.heard & ~BIT(pad)) | (uint32_t)(listens || wakes || c->pio.eyes >> pad & 1) << pad;
}

/* The peripheral learns that something has become of an input. */
static void signal_changes(nh_part *p, chip *c, int signal) {
    if (signal < SIG_SPI0_RX)
        uart_in(p, c, signal / 4, signal % 4);
    else if (signal < SIG_I2C0_SDA)
        spi_wire(p, c, (signal - SIG_SPI0_RX) / 4);
    else if (signal < SIG_PWM)
        i2c_in(p, c, (signal - SIG_I2C0_SDA) / 2);
    else if (signal == SIG_USB_VBUS)
        usb_wires(p, c);
    else if (signal >= SIG_PIO0)
        pio_plan(c);
    else if (signal < SIGNALS && (signal - SIG_PWM) % 2)
        pwm_in(p, c, (signal - SIG_PWM) / 2);
}

/* The latches of the edges, which work whether anybody asks for them or not */
static void pad_edge(chip *c, int pad, bool high) {
    if (IRQOVER(c->io.ctrl[pad]) >= OVER_LOW)
        return;
    high ^= IRQOVER(c->io.ctrl[pad]) == OVER_INVERT;
    c->io.edges[pad / 8] |= BIT(high ? EDGE_HIGH : EDGE_LOW) << 4 * (pad % 8);
}

static void pad_sees(nh_part *p, chip *c, int pad) {
    bool high = (c->io.pad[pad] & PAD_IE) && (c->raw >> pad & 1);
    if (high == (c->io.seen >> pad & 1))
        return;
    pads_move(c);
    c->io.seen ^= BIT(pad);
    c->pio.moved = c->cycle;
    pad_edge(c, pad, high);
    if (c->io.heard >> pad & 1) {
        pads_ask(p, c);
        if (c->pio.eyes >> pad & 1)
            pio_in(p, c);
        if (pad_signal(c, pad) < SIG_PIO0)
            signal_changes(p, c, pad_signal(c, pad));
    }
}

static void pad_level(nh_part *p, chip *c, int pad, bool high) {
    c->raw = (c->raw & ~BIT(pad)) | (uint32_t)high << pad;
    if ((c->io.pad[pad] & (PAD_PUE | PAD_PDE)) == (PAD_PUE | PAD_PDE))
        pad_out(p, c, pad);
    pad_sees(p, c, pad);
}

/* --------------------------------------------------------- registers of the pads */

#define PADS_SWCLK (4u + 4 * DIE_PADS)
#define PADS_SWD (PADS_SWCLK + 4)

/* DS 9.7: a reset of the registers does not touch ISO, which goes back with the whole chip only. */
static void pads_reset(nh_part *p, chip *c, int n) {
    (void)n;
    c->io.volts = 0;
    c->io.swclk = PAD_SWCLK_RESET;
    c->io.swd = 0x5a;
    for (int pad = 0; pad < DIE_PADS; pad++) {
        bool open = c->unlatched[pad / 32] >> pad % 32 & 1;
        c->io.pad[pad] = open ? PAD_RESET & ~PAD_ISO : PAD_RESET;
        if (pad < PADS) {
            pad_out(p, c, pad);
            pad_sees(p, c, pad);
        }
    }
}

static uint32_t *pads_word(chip *c, uint32_t reg) {
    return !reg                  ? &c->io.volts
           : reg / 4 <= DIE_PADS ? &c->io.pad[reg / 4 - 1]
           : reg == PADS_SWCLK   ? &c->io.swclk
           : reg == PADS_SWD     ? &c->io.swd
                                 : NULL;
}

static uint32_t pads_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    const uint32_t *word = pads_word(c, reg);
    stays(p, c, NEVER);
    return word ? *word : no_register(p, "PADS_BANK0", reg);
}

static void pads_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    uint32_t *word = pads_word(c, reg);
    if (!word) {
        no_register(p, "PADS_BANK0", reg);
        return;
    }
    value = put(*word, value, how) & (reg ? PAD_BITS : 1);
    if (!reg && value)
        refuse(p, "inputs for a supply of 1.8 V (VOLTAGE_SELECT)");
    *word = value;
    int pad = (int)reg / 4 - 1;
    if (!reg || pad >= DIE_PADS)
        return;
    uint32_t bit = BIT(pad % 32), *open = &c->unlatched[pad / 32];
    *open = value & PAD_ISO ? *open & ~bit : *open | bit;
    if (pad < PADS) {
        pad_out(p, c, pad);
        pad_sees(p, c, pad);
    }
}

static const block_kind pads_kind = {.read = pads_read, .write = pads_write, .reset = pads_reset};

/* SIO has changed the levels or the directions of these pads. */
static void sio_shows(nh_part *p, chip *c, uint32_t pads, bool directions) {
    if (!directions && !nh_switches_one(pads))
        return;
    for (; pads; pads &= pads - 1) {
        int pad = __builtin_ctz(pads), signal = pad_signal(c, pad);
        bool out = c->sio.oe[0] >> pad & 1;
        if (out == directions && (signal == SIG_SIO || (!out && signal == SIG_NONE)))
            nh_level_set(p, c->pin_of[pad], out);
    }
}

/* -------------------------------------------------------- registers of IO_BANK0 */

/* One register for eight pads, and one list after the other */
enum {
    IO_INTE0 = IO_INTR0 + 4 * PAD_WORDS,
    IO_INTF0 = IO_INTE0 + 4 * PAD_WORDS,
    IO_INTS0 = IO_INTF0 + 4 * PAD_WORDS,
    IO_OTHERS = IO_INTS0 + 4 * PAD_WORDS,
};

/* Of UART and SPI whole messages go to the runtime, which does not know of overrides. */
static bool crosses_whole(int signal) {
    return signal < SIG_SPI0_RX ? signal % 4 < 2 : signal < SIG_I2C0_SDA;
}

static void function_select(nh_part *p, chip *c, int pad, uint32_t ctrl) {
    int was = pad_signal(c, pad);
    uint32_t function = ctrl & FUNCSEL;
    bool other = function != (c->io.ctrl[pad] & FUNCSEL);
    if ((ctrl ^ c->io.ctrl[pad]) & (FUNCSEL | 3u << 16))
        pio_look(p, c);
    c->io.ctrl[pad] = ctrl;
    pio_overrides(p, c, pad, INOVER(ctrl));
    int now = pad_signal(c, pad);
    if (now != was) {
        if (was < SIGNALS)
            c->io.with[was] &= ~BIT(pad);
        if (now < SIGNALS)
            c->io.with[now] |= BIT(pad);
    }
    if (other && now != SIG_NONE && (now != SIG_SIO || c->sio.oe[0] >> pad & 1))
        nh_level_set(p, c->pin_of[pad], true);
    if (other && now == SIG_NONE && function != FUNC_NULL)
        nh_fault(p, "GPIO%d has no function %u (" PAD_FUNCTIONS ")", pad, (unsigned)function);
    if (other && now == SIG_OTHER)
        nh_fault(p, "the function %u of GPIO%d is not modelled", (unsigned)function, pad);
    if (crosses_whole(now) && ctrl & (OVER_OUTPUT | 3u << 16) && !(is_deaf(c, pad) && !(ctrl & OVER_OUTPUT)))
        nh_fault(p, "an override of GPIO%d (IO_CTRL = 0x%x) is not modelled while UART or SPI has the pin", pad,
                 (unsigned)ctrl);
    pad_sort(c, pad);
    pad_out(p, c, pad);
    if (was != now && was < SIGNALS)
        signal_changes(p, c, was);
    if (now < SIGNALS)
        signal_changes(p, c, now);
    pads_irq(p, c);
}

static void io_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(c->io.edges, 0, sizeof c->io.edges);
    memset(c->io.inte, 0, sizeof c->io.inte);
    memset(c->io.intf, 0, sizeof c->io.intf);
    for (int pad = 0; pad < DIE_PADS; pad++) {
        if (pad < PADS && c->io.ctrl[pad])
            function_select(p, c, pad, FUNC_NULL);
        c->io.ctrl[pad] = FUNC_NULL;
    }
    pads_irq(p, c);
}

static uint32_t io_status(const chip *c, int pad) {
    if (pad >= PADS)
        return 0;
    nh_out out = pad_wants(c, pad);
    wire w = signal_out_of(c, pad, pad_signal(c, pad));
    bool seen = c->io.seen >> pad & 1, asks = (pads_raw(c, pad / 8) & c->io.inte[pad / 8]) >> 4 * (pad % 8) & 15;
    return (overridden(OUTOVER(c->io.ctrl[pad]), w.high) ? BIT(9) : 0) | (out != NH_Z ? BIT(13) : 0) |
           (seen ? BIT(17) : 0) | (asks ? BIT(26) : 0);
}

static uint32_t io_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    if (reg < 8 * DIE_PADS)
        return reg & 4 ? c->io.ctrl[reg / 8] : io_status(c, (int)reg / 8);
    uint32_t word = (reg - IO_INTR0) / 4 % PAD_WORDS;
    if (reg >= IO_INTR0 && reg < IO_INTE0)
        return pads_raw(c, (int)word);
    if (reg >= IO_INTE0 && reg < IO_INTF0)
        return c->io.inte[word];
    if (reg >= IO_INTF0 && reg < IO_INTS0)
        return c->io.intf[word];
    if (reg >= IO_INTS0 && reg < IO_OTHERS)
        return (pads_raw(c, (int)word) & c->io.inte[word]) | c->io.intf[word];
    if (reg == IO_SUMMARY) {
        uint32_t all = 0;
        for (int pad = 0; pad < PADS; pad++) {
            uint32_t asks = (pads_raw(c, pad / 8) & c->io.inte[pad / 8]) | c->io.intf[pad / 8];
            all |= (uint32_t)((asks >> 4 * (pad % 8) & 15) != 0) << pad;
        }
        return all;
    }
    if (within(reg, IO_SUMMARY + 4, IO_INTR0) || (reg >= IO_OTHERS && reg < IO_END))
        return 0; /* those of core 1, of the state without security, and for waking from DORMANT */
    return no_register(p, "IO_BANK0", reg);
}

static void io_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg < 8 * DIE_PADS) {
        int pad = (int)reg / 8;
        if (!(reg & 4))
            return;
        value = put(c->io.ctrl[pad], value, how) & CTRL_BITS;
        if (pad < PADS)
            function_select(p, c, pad, value);
        else
            c->io.ctrl[pad] = value;
        return;
    }
    if (reg >= IO_INTR0 && reg < IO_INTE0) {
        c->io.edges[(reg - IO_INTR0) / 4] &= ~value;
    } else if (reg >= IO_INTE0 && reg < IO_INTS0) {
        uint32_t *words = reg < IO_INTF0 ? c->io.inte : c->io.intf;
        uint32_t word = (reg - (reg < IO_INTF0 ? IO_INTE0 : IO_INTF0)) / 4;
        words[word] = put(words[word], value, how);
        for (int pad = 8 * (int)word; pad < 8 * (int)word + 8 && pad < PADS; pad++)
            pad_sort(c, pad);
    } else if (reg >= IO_OTHERS && reg < IO_END) {
        if (put(0, value, how))
            refuse(p, "an interrupt of the pads for core 1, or to wake from DORMANT");
        return;
    } else if (!within(reg, IO_SUMMARY, IO_END)) {
        no_register(p, "IO_BANK0", reg);
        return;
    }
    pads_irq(p, c);
}

static const block_kind io_kind = {.read = io_read, .write = io_write, .reset = io_reset};

/* ------------------------------------------------------------------ reset */

/* When the supply comes: which pin is which pad, and their levels */
static void pads_find(nh_part *p, chip *c) {
    memset(c->pad_of, NO_PAD, sizeof c->pad_of);
    for (int pad = 0; pad < PADS; pad++) {
        int pin = atoi(pin_texts[pad]);
        c->pin_of[pad] = (uint8_t)pin;
        c->pad_of[pin] = (uint8_t)pad;
        c->raw |= (uint32_t)nh_level(p, pin) << pad;
    }
}

/* The latches go back to the values that the registers have after a reset: DS 9.7. */
static void pads_unlatch(nh_part *p, chip *c) {
    memset(c->unlatched, 0, sizeof c->unlatched);
    for (int pad = 0; pad < PADS; pad++)
        pad_is(p, c, pad, NH_Z, NH_LOW);
}
