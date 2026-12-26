/* uart.c - UART0 and UART1, the PL011 by Arm (DS 12.1).
 *
 * A character is a message, so the receiver learns of it when its stop bits are over, half a bit later than
 * on the chip; one that it sends to itself (LBE) comes in time. Left out and refused: IrDA, breaks that it sends, and
 * LBE while a pin sends or CTS counts. */

enum {
    UARTDR = 0x00,
    UARTRSR = 0x04,
    UARTFR = 0x18,
    UARTILPR = 0x20,
    UARTIBRD = 0x24,
    UARTFBRD = 0x28,
    UARTLCR_H = 0x2c,
    UARTCR = 0x30,
    UARTIFLS = 0x34,
    UARTIMSC = 0x38,
    UARTRIS = 0x3c,
    UARTMIS = 0x40,
    UARTICR = 0x44,
    UARTDMACR = 0x48,
    UARTPERIPHID0 = 0xfe0,
};
/* In a word of the receiver, and 8 bits lower in UARTRSR */
#define DR_FE BIT(8)
#define DR_PE BIT(9)
#define DR_BE BIT(10)
#define DR_OE BIT(11)
/* UARTFR */
#define FR_CTS BIT(0)
#define FR_BUSY BIT(3)
#define FR_RXFE BIT(4)
#define FR_TXFF BIT(5)
#define FR_RXFF BIT(6)
#define FR_TXFE BIT(7)
/* UARTLCR_H */
#define LCR_BRK BIT(0)
#define LCR_PEN BIT(1)
#define LCR_EPS BIT(2)
#define LCR_STP2 BIT(3)
#define LCR_FEN BIT(4)
#define LCR_SPS BIT(7)
/* UARTCR */
#define CR_UARTEN BIT(0)
#define CR_SIREN BIT(1)
#define CR_LBE BIT(7)
#define CR_TXE BIT(8)
#define CR_RXE BIT(9)
#define CR_RTS BIT(11)
#define CR_RTSEN BIT(14)
#define CR_CTSEN BIT(15)
/* Interrupts */
#define INT_CTS BIT(1)
#define INT_RX BIT(4)
#define INT_TX BIT(5)
#define INT_RT BIT(6)
#define INT_FE BIT(7) /* then PE, BE and OE, as in a word */
#define INT_OE BIT(10)
#define INT_ALL 0x7ffu

enum { U_TX, U_RX, U_CTS, U_RTS }; /* the signals, as in chip.h */
#define UART_SIGNAL(n, which) (4 * (n) + (which))
#define UART_NAME blocks[B_UART0 + n].name

/* --------------------------------------------------------------- settings */

static uint32_t fifo_size(const uart *u) {
    return u->lcr & LCR_FEN ? UART_DEEP : 1;
}
static uint32_t data_bits(const uart *u) {
    return 5 + (u->lcr >> 5 & 3);
}
/* Without start and stop bits */
static uint32_t word_bits(const uart *u) {
    return data_bits(u) + !!(u->lcr & LCR_PEN);
}
static uint32_t stop_bits(const uart *u) {
    return u->lcr & LCR_STP2 ? 2 : 1;
}
static bool transmits(const uart *u) {
    return (u->cr & (CR_UARTEN | CR_TXE)) == (CR_UARTEN | CR_TXE);
}
static bool receives(const uart *u) {
    return (u->cr & (CR_UARTEN | CR_RXE)) == (CR_UARTEN | CR_RXE) && u->bit_fs;
}
static nh_time bits_time(const uart *u, uint64_t bits) {
    return bits * u->bit_fs / 1000;
}

/* DS 12.1.7.1: a bit is 16 * (IBRD + FBRD / 64) cycles of clk_peri. */
static uint64_t uart_bit(const chip *c, int n) {
    const uart *u = &c->uart[n];
    return block_on(c, B_UART0 + n) ? c->clk.period[CLK_PERI] * (64 * u->ibrd_now + u->fbrd_now) / 4 : 0;
}

/* Where the interrupts for the FIFOs are raised, DS 12.1.8, UARTIFLS; one without FIFOs has a level of one. */
static uint32_t fifo_level(const uart *u, int shift) {
    static const uint8_t levels[8] = {4, 8, 16, 24, 28, 28, 28, 28};
    return levels[u->ifls >> shift & 7];
}
static uint32_t tx_level(const uart *u) {
    return u->lcr & LCR_FEN ? fifo_level(u, 0) : 0;
}
static uint32_t rx_level(const uart *u) {
    return u->lcr & LCR_FEN ? fifo_level(u, 3) : 1;
}

static void fifo_add(fifo *f, uint32_t word) {
    f->word[(f->first + f->filled++) % UART_DEEP] = (uint16_t)word;
}
static uint32_t fifo_take(fifo *f) {
    uint32_t word = f->word[f->first];
    f->first = (uint8_t)((f->first + 1) % UART_DEEP);
    f->filled--;
    return word;
}

/* ------------------------------------------------------------- outside */

/* The levels at rest; what is sent has its own. Both control lines are low while they agree (DS 12.1.4). */
static wire uart_out(const chip *c, int n, int signal) {
    const uart *u = &c->uart[n];
    if (signal == U_TX)
        return (wire){true, true};
    if (signal != U_RTS)
        return (wire){0};
    return (wire){u->cr & CR_RTSEN ? u->rx.filled >= rx_level(u) : !(u->cr & CR_RTS), true};
}

static bool clear_to_send(const chip *c, int n) {
    return !signal_in(c, UART_SIGNAL(n, U_CTS));
}

/* After anything has happened */
static void uart_tell(nh_part *p, chip *c, int n) {
    uart *u = &c->uart[n];
    irq_line(p, c, IRQ_UART0 + n, u->raw & u->imsc);
    if (u->cr & CR_RTSEN)
        signal_out(p, c, UART_SIGNAL(n, U_RTS));
}

/* Pins and settings that the runtime has to know */
static void uart_wire(nh_part *p, chip *c, int n) {
    uart *u = &c->uart[n];
    int tx = pin_with(c, UART_SIGNAL(n, U_TX)), rx = pin_with(c, UART_SIGNAL(n, U_RX));
    bool any = tx != NH_NOWHERE || rx != NH_NOWHERE;
    if (talk_attach(p, c, n, any ? NH_UART : NH_NO_PORT, tx, rx, NH_NOWHERE) && u->on_wire) {
        u->on_wire = false; /* it goes on without anybody hearing it */
        wait_time(c, WAIT_UART0_TX + n, u->ends > c->now ? u->ends : c->now);
    }
    if (!any)
        return;
    nh_msg as = nh_spi_word(0, (int)word_bits(u), (uint32_t)((u->bit_fs + 500) / 1000), 0);
    bool hears = receives(u) && !(u->cr & CR_LBE) && rx != NH_NOWHERE &&
                 !is_deaf(c, __builtin_ctz(c->io.with[UART_SIGNAL(n, U_RX)]));
    nh_listen(p, NH_CHIP_PORT + n, hears ? &as : NULL);
}

/* ---------------------------------------------------------------- sending */

/* The parity is one more bit behind the data; with SPS it is the opposite of EPS (DS 12.1.8, UARTLCR_H). */
static uint32_t with_parity(const uart *u, uint32_t word) {
    uint32_t bits = data_bits(u);
    word &= BIT(bits) - 1;
    if (!(u->lcr & LCR_PEN))
        return word;
    bool even = u->lcr & LCR_EPS, one = u->lcr & LCR_SPS ? !even : __builtin_parity(word) != !even;
    return word | (uint32_t)one << bits;
}

/* Between two characters: what comes next? */
static void uart_send_next(nh_part *p, chip *c, int n) {
    uart *u = &c->uart[n];
    u->sends = false;
    u->on_wire = false;
    u->loops = false;
    wait_time(c, WAIT_UART0_TX + n, NH_NEVER);
    if (!u->tx.filled || !transmits(u) || !u->bit_fs || ((u->cr & CR_CTSEN) && !clear_to_send(c, n)))
        return;
    nh_msg m = nh_spi_word(with_parity(u, fifo_take(&u->tx)), (int)word_bits(u), (uint32_t)((u->bit_fs + 500) / 1000),
                           u->lcr & LCR_STP2 ? NH_STOP2 : 0);
    if (u->tx.filled == tx_level(u)) /* DS 12.1.6: on the way through the level, not at it */
        u->raw |= INT_TX;
    u->sends = true;
    u->ends = c->now + bits_time(u, 1 + word_bits(u) + stop_bits(u));
    if (u->cr & CR_LBE) {
        /* Heard in the middle of the first stop bit */
        u->loops = true;
        u->looped = m;
        wait_time(c, WAIT_UART0_TX + n, u->ends - bits_time(u, stop_bits(u)) + bits_time(u, 1) / 2);
    } else if (pin_with(c, UART_SIGNAL(n, U_TX)) == NH_NOWHERE) {
        wait_time(c, WAIT_UART0_TX + n, u->ends);
    } else {
        u->on_wire = true;
        nh_send(p, NH_CHIP_PORT + n, &m);
    }
}

static void uart_heard(nh_part *p, chip *c, int n, const nh_msg *m);

static void uart_send_due(nh_part *p, chip *c, int n) {
    uart *u = &c->uart[n];
    if (u->loops) {
        u->loops = false;
        wait_time(c, WAIT_UART0_TX + n, u->ends);
        uart_heard(p, c, n, &u->looped);
        return;
    }
    uart_send_next(p, c, n);
    uart_tell(p, c, n);
}

static void uart_send_look(nh_part *p, chip *c, int n) {
    if (!c->uart[n].sends)
        uart_send_next(p, c, n);
}

static void uart_sent(nh_part *p, chip *c, int n) {
    if (c->uart[n].on_wire)
        uart_send_due(p, c, n);
}

/* -------------------------------------------------------------- receiving */

/* DS 12.1.6: something waits in the FIFO, and for 32 bits nothing more has come. By the manual of the PL011 (ARM DDI
 * 0183, 3.3.10) this is only looked at, and only stands in the raw state, while its mask lets it through. A real RP2040
 * counts these bits from the opening of the mask on, and forgets it when that is shut (uart_exact_ in
 * examples/truth/records/rp2040-exact-silicon-b2.txt). */
static void uart_waits(chip *c, int n) {
    uart *u = &c->uart[n];
    wait_time(c, WAIT_UART0_RX + n, u->rx.filled && u->imsc & INT_RT ? c->now + bits_time(u, 32) : NH_NEVER);
}
static void uart_quiet_due(nh_part *p, chip *c, int n) {
    if (c->uart[n].rx.filled)
        c->uart[n].raw |= INT_RT;
    uart_tell(p, c, n);
}

static void uart_heard(nh_part *p, chip *c, int n, const nh_msg *m) {
    uart *u = &c->uart[n];
    if (!receives(u))
        return;
    uint32_t bits = BIT(word_bits(u)) - 1, word = nh_value(m) & bits, data = word & (BIT(data_bits(u)) - 1);
    if (m->flags & NH_BREAK)
        word = data = 0;
    if (with_parity(u, data) != word)
        data |= DR_PE;
    if (m->flags & (NH_BAD | NH_BREAK))
        data |= DR_FE | (word ? 0 : DR_BE);
    if (u->rx.filled >= fifo_size(u)) { /* DS 12.1.3.2.4: the word is lost, the next that fits tells it */
        u->overrun = true;
        u->raw |= INT_OE;
    } else {
        fifo_add(&u->rx, data | (u->overrun ? DR_OE : 0));
        u->overrun = false;
        u->raw |= data >> 8 << 7;
        if (u->rx.filled >= rx_level(u))
            u->raw |= INT_RX;
    }
    uart_waits(c, n);
    uart_tell(p, c, n);
}

static uint32_t uart_take(nh_part *p, chip *c, int n) {
    uart *u = &c->uart[n];
    if (!u->rx.filled) {
        nh_fault(p, "%s is read (UARTDR) while nothing has come (RXFE = 1)", UART_NAME);
        return 0;
    }
    uint32_t word = fifo_take(&u->rx);
    u->errors = word >> 8;
    if (u->rx.filled < rx_level(u))
        u->raw &= ~INT_RX;
    if (!u->rx.filled) {
        u->raw &= ~INT_RT;
        wait_time(c, WAIT_UART0_RX + n, NH_NEVER);
    }
    uart_tell(p, c, n);
    return word;
}

/* Of an input, or of the pins of any signal */
static void uart_in(nh_part *p, chip *c, int n, int signal) {
    uart *u = &c->uart[n];
    bool clear = clear_to_send(c, n);
    if (signal == U_CTS && clear != u->cleared) {
        u->cleared = clear;
        if (block_on(c, B_UART0 + n))
            u->raw |= INT_CTS;
        uart_send_look(p, c, n);
        uart_tell(p, c, n);
    }
    if (signal == U_TX || signal == U_RX)
        uart_wire(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void uart_reset(nh_part *p, chip *c, int n) {
    uart *u = &c->uart[n];
    if (u->on_wire)
        talk_attach(p, c, n, NH_NO_PORT, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE);
    /* The changes of CTS, DCD, DSR and RI stand there from the start: so a real RP2040 says. */
    *u = (uart){.cr = CR_TXE | CR_RXE, .ifls = 0x12, .raw = 15, .cleared = clear_to_send(c, n)};
    wait_time(c, WAIT_UART0_TX + n, NH_NEVER);
    wait_time(c, WAIT_UART0_RX + n, NH_NEVER);
    uart_wire(p, c, n);
    irq_line(p, c, IRQ_UART0 + n, false);
    signal_out(p, c, UART_SIGNAL(n, U_TX));
    signal_out(p, c, UART_SIGNAL(n, U_RTS));
}

static void uart_clock(nh_part *p, chip *c, int n) {
    uart *u = &c->uart[n];
    uint64_t bit = uart_bit(c, n);
    if (bit == u->bit_fs)
        return;
    if (u->sends && u->bit_fs)
        nh_fault(p, "the clock of %s changes while it is sending, which spoils the character", UART_NAME);
    u->bit_fs = bit;
    uart_wire(p, c, n);
    uart_send_look(p, c, n);
    uart_tell(p, c, n);
}

static uint32_t uart_read(nh_part *p, chip *c, int n, uint32_t reg) {
    uart *u = &c->uart[n];
    if (reg == UARTDR)
        return uart_take(p, c, n);
    stays(p, c, NEVER);
    switch (reg) {
    case UARTRSR:
        return u->errors;
    case UARTFR:
        return (clear_to_send(c, n) ? FR_CTS : 0) | (u->sends || u->tx.filled ? FR_BUSY : 0) |
               (u->rx.filled ? 0 : FR_RXFE) | (u->tx.filled >= fifo_size(u) ? FR_TXFF : 0) |
               (u->rx.filled >= fifo_size(u) ? FR_RXFF : 0) | (u->tx.filled ? 0 : FR_TXFE);
    case UARTILPR:
        return 0;
    case UARTIBRD:
        return u->ibrd;
    case UARTFBRD:
        return u->fbrd;
    case UARTLCR_H:
        return u->lcr;
    case UARTCR:
        return u->cr;
    case UARTIFLS:
        return u->ifls;
    case UARTIMSC:
        return u->imsc;
    case UARTRIS:
        return u->raw;
    case UARTMIS:
        return u->raw & u->imsc;
    case UARTICR:
        return 0;
    case UARTDMACR:
        return u->dma;
    }
    static const uint8_t names[] = {0x11, 0x10, 0x34, 0x00, 0x0d, 0xf0, 0x05, 0xb1};
    if (reg >= UARTPERIPHID0)
        return names[(reg - UARTPERIPHID0) / 4];
    return no_register(p, UART_NAME, reg);
}

static void uart_control(nh_part *p, chip *c, int n, uint32_t value) {
    uart *u = &c->uart[n];
    uint32_t was = u->cr;
    if (value & CR_SIREN)
        refuse(p, "IrDA (SIREN in UARTCR)");
    if (value & CR_LBE && (value & CR_CTSEN || pin_with(c, UART_SIGNAL(n, U_TX)) != NH_NOWHERE)) {
        refuse(p, "the loop inside a serial port (LBE in UARTCR) while a pin sends or CTS counts");
        value &= ~CR_LBE;
    }
    u->cr = value & 0xff87 & ~(CR_SIREN | 4u);
    if ((u->cr & ~was & CR_UARTEN) && (!u->ibrd_now || (u->ibrd_now == 0xffff && u->fbrd_now)))
        nh_fault(p,
                 "%s is switched on with IBRD = %u and FBRD = %u: 1 to 65535 are allowed, and they count once "
                 "UARTLCR_H is written (DS 12.1.7.1)",
                 UART_NAME, (unsigned)u->ibrd_now, (unsigned)u->fbrd_now);
    /* DS 12.1.8: the character under way is finished. */
}

static void uart_line(nh_part *p, chip *c, int n, uint32_t value) {
    uart *u = &c->uart[n];
    if (u->sends || ((u->cr & CR_UARTEN) && value != u->lcr))
        nh_fault(p, "UARTLCR_H of %s is written while it is switched on or sending (DS 12.1.8)", UART_NAME);
    if (value & LCR_BRK)
        refuse(p, "sending a break (BRK in UARTLCR_H)");
    if ((value ^ u->lcr) & LCR_FEN) { /* what was in the FIFOs is gone */
        u->tx.filled = u->rx.filled = 0;
        u->raw &= ~INT_RT;
    }
    u->lcr = value & 0xfe;
    u->ibrd_now = u->ibrd;
    u->fbrd_now = u->fbrd;
    u->bit_fs = uart_bit(c, n);
}

static void uart_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    uart *u = &c->uart[n];
    switch (reg) {
    case UARTDR:
        if (!(u->cr & CR_UARTEN))
            nh_fault(p, "%s gets a character (UARTDR) while it is switched off (UARTEN in UARTCR)", UART_NAME);
        if (u->tx.filled >= fifo_size(u)) {
            nh_fault(p, "%s gets a character (UARTDR) while there is no room (TXFF = 1): it is lost", UART_NAME);
            return;
        }
        fifo_add(&u->tx, value & 0xff);
        if (u->tx.filled > tx_level(u))
            u->raw &= ~INT_TX;
        break;
    case UARTRSR: /* DS 12.1.8: any value clears */
        u->errors = 0;
        return;
    case UARTIBRD:
        u->ibrd = put(u->ibrd, value, how) & 0xffff;
        return;
    case UARTFBRD:
        u->fbrd = put(u->fbrd, value, how) & 63;
        return;
    case UARTLCR_H:
        uart_line(p, c, n, put(u->lcr, value, how));
        break;
    case UARTCR:
        uart_control(p, c, n, put(u->cr, value, how));
        break;
    case UARTIFLS:
        u->ifls = put(u->ifls, value, how) & 63;
        break;
    case UARTIMSC:
        value = put(u->imsc, value, how) & INT_ALL;
        if ((value ^ u->imsc) & INT_RT) {
            u->imsc = value;
            u->raw &= ~INT_RT;
            uart_waits(c, n);
        }
        u->imsc = value;
        break;
    case UARTICR:
        u->raw &= ~value;
        break;
    case UARTDMACR:
        u->dma = put(u->dma, value, how) & 7;
        break;
    case UARTILPR:
        refuse(p, "IrDA (UARTILPR)");
        return;
    case UARTFR:
    case UARTRIS:
    case UARTMIS:
        return;
    default:
        uart_read(p, c, n, reg);
        return;
    }
    uart_wire(p, c, n);
    uart_send_look(p, c, n);
    signal_out(p, c, UART_SIGNAL(n, U_RTS));
    uart_tell(p, c, n);
}

static const block_kind uart_kind = {.read = uart_read, .write = uart_write, .reset = uart_reset, .clock = uart_clock};
