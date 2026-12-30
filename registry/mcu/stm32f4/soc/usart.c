/* usart.c - serial ports: USART1 to USART3, UART4, UART5 and USART6 (RM chapter 30).
 *
 * Asynchronous, on two wires or one, with flow control. A character is a message, so the receiver learns
 * of it when its stop bits are over, half a bit later than the manual says, IDLE comes later by a
 * character, and NF is never set. Left out and refused: synchronous mode, smart cards, IrDA, mute mode, and
 * of LIN the break of 13 bits that a master sends. */

enum {
    USART_SR = 0x00,
    USART_DR = 0x04,
    USART_BRR = 0x08,
    USART_CR1 = 0x0c,
    USART_CR2 = 0x10,
    USART_CR3 = 0x14,
    USART_GTPR = 0x18,
};
/* SR */
#define PE BIT(0)
#define FE BIT(1)
#define NF BIT(2)
#define ORE BIT(3)
#define IDLE BIT(4)
#define RXNE BIT(5)
#define TC BIT(6)
#define TXE BIT(7)
#define LBD BIT(8)
#define CTS BIT(9)
/* CR1 */
#define SBK BIT(0)
#define RWU BIT(1)
#define RE BIT(2)
#define TE BIT(3)
#define IDLEIE BIT(4)
#define RXNEIE BIT(5)
#define TCIE BIT(6)
#define TXEIE BIT(7)
#define PEIE BIT(8)
#define PS BIT(9)
#define PCE BIT(10)
#define NINE BIT(12)
#define UE BIT(13)
#define OVER8 BIT(15)
#define FRAME_BITS (NINE | SEVEN | PCE | PS)
/* CR2 */
#define STOP_TWO BIT(13)
#define LBDL BIT(5)
#define LBDIE BIT(6)
#define CLKEN BIT(11)
/* CR3 */
#define HDSEL BIT(3)
#define RTSE BIT(8)
#define CTSE BIT(9)
#define CTSIE BIT(10)
#define EIE BIT(0)
#define DMAR BIT(6)
#define DMAT BIT(7)
#define CR3_REFUSED 0x22u /* SCEN, IREN; NACK and IRLP say nothing without them */
/* A chip that has more says so before this file: the bit for frames of 7 bits, and what else its registers know, which
 * is refused. One that has less (USART_SAMPLES_16) takes sixteen samples of a bit and knows no OVER8. */
#ifndef SEVEN
#define SEVEN 0u
#define LINEN BIT(14)
#define SAY_CR2_REFUSED "a clock of a serial port (CLKEN in USART_CR2)"
#define CR2_REFUSED CLKEN
#ifdef USART_SAMPLES_16
#undef OVER8
#define OVER8 0u
#define CR1_MORE 0xc000u
#else
#define CR1_MORE 0u
#endif
#define CR2_MORE 0u
#define CR3_MORE 0u
#define SAY_CR1_MORE "a reserved bit of USART_CR1"
#define SAY_CR2_MORE "a reserved bit of USART_CR2"
#define SAY_CR3_MORE "a reserved bit of USART_CR3"
#else
#undef OVER8
#define OVER8 0u
#define LINEN 0u
#define SAY_CR2_REFUSED "LIN or a clock of a serial port (LINEN, CLKEN in USART_CR2)"
#define CR2_REFUSED (CLKEN | BIT(14))
#endif

static const uint8_t usart_blocks[USARTS] = {USART_BLOCKS};
static const uint8_t usart_irqs[USARTS] = {USART_IRQS};
#define USART_NAME blocks[usart_blocks[n]].name

/* --------------------------------------------------------------- settings */

static uint32_t word_bits(const usart *u) {
    return u->cr1 & NINE ? 9 : u->cr1 & SEVEN ? 7 : 8;
}
static uint32_t stop_bits(const usart *u) {
    return u->cr2 & STOP_TWO ? 2 : 1;
}
static bool transmits(const usart *u) {
    return (u->cr1 & (UE | TE)) == (UE | TE);
}
static bool receives(const usart *u) {
    return (u->cr1 & (UE | RE)) == (UE | RE) && u->bit_fs;
}
static nh_time bits_time(const usart *u, uint64_t bits) {
    return bits * u->bit_fs / 1000;
}

/* USARTDIV in sixteenths; with OVER8 the lowest bit of the mantissa is worth eight (RM 30.3.4). */
static uint32_t usart_divider(const usart *u) {
    return u->cr1 & OVER8 ? (u->brr & 0xfff0) | (u->brr & 7) << 1 : u->brr;
}

/* Length of a bit in femtoseconds */
static uint64_t usart_bit(const chip *c, int n) {
    const usart *u = &c->usart[n];
    int block = usart_blocks[n];
    if (!block_on(c, block))
        return 0;
    return c->rcc.hclk * bus_cycles(c, block) * usart_divider(u) / (u->cr1 & OVER8 ? 2 : 1);
}

/* ------------------------------------------------------------------ flags */

static uint32_t usart_status(const usart *u) {
    return u->flags | (u->received ? RXNE : 0) | (u->waiting ? 0 : TXE);
}

/* RM table 148. EIE only counts together with DMAR. */
static bool usart_calls(const usart *u, uint32_t s) {
    uint32_t one = u->cr1;
    return ((one & TXEIE) && (s & TXE)) || ((one & TCIE) && (s & TC)) || ((one & RXNEIE) && (s & (RXNE | ORE))) ||
           ((one & IDLEIE) && (s & IDLE)) || ((one & PEIE) && (s & PE)) || ((u->cr3 & CTSIE) && (s & CTS)) ||
           ((u->cr2 & LBDIE) && (s & LBD)) || ((u->cr3 & EIE) && (u->cr3 & DMAR) && (s & (ORE | NF | FE)));
}

/* After anything has happened */
static void usart_tell(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    bool on = (u->cr1 & UE) && usart_calls(u, usart_status(u));
    if (on != u->calls) {
        u->calls = on;
        irq_line(p, c, usart_irqs[n], on);
    }
    /* RM 30.3.13 */
    dma_ask(p, c, USART_SENDS(n), (u->cr3 & DMAT) && transmits(u) && !u->waiting);
    dma_ask(p, c, USART_RECEIVES(n), (u->cr3 & DMAR) && u->received);
    if (u->cr3 & RTSE)
        pad_out(p, c, usart_blocks[n], SIG_RTS);
}

/* ---------------------------------------------------------------- sending */

enum { TX_NOTHING, TX_IDLES, TX_FRAME, TX_BREAK };

/* RM 30.3.7: the parity takes the place of the highest bit. */
static uint32_t with_parity(const usart *u, uint32_t word) {
    if (!(u->cr1 & PCE))
        return word;
    uint32_t top = BIT(word_bits(u) - 1);
    word &= top - 1;
    return word | (__builtin_parity(word) != !!(u->cr1 & PS) ? top : 0);
}

/* The level at rest; what is sent has its own. */
static nh_out usart_out(chip *c, int n, int signal) {
    const usart *u = &c->usart[n];
    /* RM 30.3.14: high while a character waits to be read. That it is high without a receiver is an
     * assumption. */
    if (signal == SIG_RTS)
        return !(u->cr3 & RTSE) ? NH_Z : u->received || !receives(u) ? NH_HIGH : NH_LOW;
    return signal == SIG_TX && transmits(u) && !(u->cr3 & HDSEL) ? NH_HIGH : NH_Z;
}

static void send_phase(chip *c, int n, int phase, nh_time length) {
    usart *u = &c->usart[n];
    u->sends = (uint8_t)phase;
    u->on_wire = false;
    wait_time(c, WAIT_USART1_TX + n, length == NH_NEVER ? NH_NEVER : c->now + length);
}

/* A character, or a break of `bits` bits and its start bit. The runtime says when it is over, or, if
 * no pin has the signal, an alarm. */
static void send_character(nh_part *p, chip *c, int n, int phase, uint32_t word, uint32_t bits, uint8_t flags) {
    usart *u = &c->usart[n];
    nh_msg m = nh_spi_word(word, (int)bits, (uint32_t)((u->bit_fs + 500) / 1000), flags);
    if (stop_bits(u) == 2)
        m.flags |= NH_STOP2;
    u->ends = c->now + bits_time(u, 1 + bits + !!(flags & NH_EVEN) + stop_bits(u));
    if (pin_with(c, usart_blocks[n], SIG_TX) == NH_NOWHERE) {
        send_phase(c, n, phase, u->ends - c->now);
        return;
    }
    send_phase(c, n, phase, NH_NEVER);
    u->on_wire = true;
    nh_send(p, NH_CHIP_PORT + n, &m);
}

/* Between two frames: what comes next? */
static void usart_send_next(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    uint32_t bits = word_bits(u);
    if (!transmits(u) || !u->bit_fs)
        return;
    bool held = (u->cr3 & CTSE) && pad_seen(c, usart_blocks[n], SIG_CTS);
    if (u->preamble) {
        u->preamble = false;
        send_phase(c, n, TX_IDLES, bits_time(u, bits + 1 + stop_bits(u)));
    } else if (u->cr1 & SBK) {
        if (u->cr2 & LINEN)
            refuse(p, "a break of 13 bits (SBK along with LINEN)");
        /* Low for 10 or 11 bits (RM 30.3.2). Nine bits and a parity bit are the most that a message can have. */
        send_character(p, c, n, TX_BREAK, 0, 9, NH_BREAK | (bits < 9 ? 0 : NH_EVEN));
    } else if (u->waiting && !held) {
        u->waiting = false;
        send_character(p, c, n, TX_FRAME, with_parity(u, u->tx) & (BIT(bits) - 1), bits, 0);
    } else {
        if (!u->waiting && u->sends != TX_NOTHING)
            u->flags |= TC;
        send_phase(c, n, TX_NOTHING, NH_NEVER);
    }
}

/* A frame is over. */
static void usart_send_due(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    if (u->sends == TX_BREAK)
        u->cr1 &= ~SBK;
    usart_send_next(p, c, n);
    usart_tell(p, c, n);
}

/* Something new to send, or a reason not to send has gone. */
static void usart_send_look(nh_part *p, chip *c, int n) {
    if (c->usart[n].sends == TX_NOTHING)
        usart_send_next(p, c, n);
}

/* -------------------------------------------------------------- receiving */

static nh_time frame_time(const usart *u) {
    return bits_time(u, word_bits(u) + 1 + stop_bits(u));
}

/* IDLE as it stands when the line has been quiet until `end` */
static void line_quiet(usart *u, nh_time end) {
    if (u->awaits_idle && end >= u->quiet + frame_time(u)) {
        u->awaits_idle = false;
        u->flags |= IDLE;
    }
}

/* That a character has begun is only known at its end. So the flag comes later than on the chip, by the
 * length of one, and never while one is under way. */
static void usart_receive_plan(chip *c, int n) {
    const usart *u = &c->usart[n];
    wait_time(c, WAIT_USART1_RX + n, receives(u) && u->awaits_idle ? u->quiet + 2 * frame_time(u) : NH_NEVER);
}

static void usart_receive_due(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    line_quiet(u, c->now - frame_time(u));
    usart_receive_plan(c, n);
    usart_tell(p, c, n);
}

static void usart_heard(nh_part *p, chip *c, int n, const nh_msg *m) {
    usart *u = &c->usart[n];
    if (!receives(u))
        return;
    uint32_t word = nh_value(m) & (BIT(word_bits(u)) - 1);
    line_quiet(u, c->now - frame_time(u));
    u->quiet = c->now;
    u->awaits_idle = true;
    /* RM 30.3.8. How long it was a message does not say, only that a whole character and its stop bit were low: that is
     * taken for the 11 bits of LBDL as well, and the end of the break for its delimiter. */
    if (u->cr2 & LINEN && m->flags & NH_BREAK)
        u->flags |= LBD;
    if (u->received) { /* RM 30.6.1: the older word stays; of the errors of the lost one nothing is told */
        u->flags |= ORE;
    } else {
        u->received = true;
        u->rx = (uint16_t)word;
        if (m->flags & NH_BAD)
            u->flags |= FE;
        if (with_parity(u, word) != word)
            u->flags |= PE;
    }
    usart_receive_plan(c, n);
    usart_tell(p, c, n);
}

static void usart_sent(nh_part *p, chip *c, int n, const nh_msg *m) {
    const usart *u = &c->usart[n];
    if (!u->on_wire)
        return;
    if (u->cr3 & HDSEL) /* RM 30.3.10: both directions are one line inside, so it hears itself */
        usart_heard(p, c, n, m);
    usart_send_due(p, c, n);
}

/* Pins and settings that the runtime has to know */
static void usart_wire(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    int tx = pin_with(c, usart_blocks[n], SIG_TX), rx = pin_with(c, usart_blocks[n], SIG_RX);
    bool one = u->cr3 & HDSEL, any = tx != NH_NOWHERE || (rx != NH_NOWHERE && !one);
    nh_wire kind = !any ? NH_NO_PORT : one ? NH_HALF : NH_UART;
    if (talk_attach(p, c, n, kind, tx, one ? NH_NOWHERE : rx, NH_NOWHERE) && u->on_wire) {
        u->on_wire = false; /* it goes on without anybody hearing it */
        wait_time(c, WAIT_USART1_TX + n, u->ends > c->now ? u->ends : c->now);
    }
    if (!any)
        return;
    nh_msg as = nh_spi_word(0, (int)word_bits(u), (uint32_t)((u->bit_fs + 500) / 1000), 0);
    nh_listen(p, NH_CHIP_PORT + n, receives(u) && (one || rx != NH_NOWHERE) ? &as : NULL);
}

static void usart_in(nh_part *p, chip *c, int n, int signal, bool high) {
    usart *u = &c->usart[n];
    if (signal == SIG_CTS && high != u->cts) {
        u->cts = high;
        if ((u->cr3 & CTSE) && (u->cr1 & UE)) {
            u->flags |= CTS;
            usart_send_look(p, c, n);
            usart_tell(p, c, n);
        }
    }
    if (signal == SIG_TX || signal == SIG_RX)
        usart_wire(p, c, n);
}

/* -------------------------------------------------------------- registers */

static bool usart_busy(const usart *u) {
    return u->sends > TX_IDLES || u->waiting;
}

/* Nothing more is sent. What was received stays. */
static void usart_silence(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    if (u->on_wire)
        talk_cut(p, c, n);
    u->waiting = u->preamble = false;
    u->flags |= TC;
    send_phase(c, n, TX_NOTHING, NH_NEVER);
}

static void usart_pads(nh_part *p, chip *c, int n) {
    pad_out(p, c, usart_blocks[n], SIG_TX);
    pad_out(p, c, usart_blocks[n], SIG_RTS);
}

static void usart_reset(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    usart_silence(p, c, n);
    *u = (usart){.calls = u->calls, .cts = u->cts, .flags = TC};
    usart_receive_plan(c, n);
    usart_wire(p, c, n);
    usart_tell(p, c, n);
    usart_pads(p, c, n);
}

static void usart_clock(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    uint64_t bit = usart_bit(c, n);
    if (bit == u->bit_fs)
        return;
    if (usart_busy(u))
        nh_fault(p, "the clock of %s changes while it is sending, which spoils the character", USART_NAME);
    u->bit_fs = bit;
    if (!bit)
        usart_silence(p, c, n);
    usart_receive_plan(c, n);
    usart_wire(p, c, n);
    usart_tell(p, c, n);
}

/* RM 30.6.1: reading SR and then DR clears the errors and IDLE, as far as SR has shown them. */
static uint32_t usart_take(nh_part *p, chip *c, int n) {
    usart *u = &c->usart[n];
    u->received = false;
    u->flags &= ~(u->seen & (PE | FE | NF | ORE | IDLE));
    u->seen = 0;
    usart_tell(p, c, n);
    return u->rx;
}

static uint32_t usart_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    usart *u = &c->usart[n];
    const uint32_t words[] = {usart_status(u), 0, u->brr, u->cr1, u->cr2, u->cr3, u->gtpr};
    uint32_t word = reg & ~3u;
    if (word == USART_DR)
        return (reg & 3 ? 0 : usart_take(p, c, n)) & lanes(bytes);
#ifdef SAY_USART_MORE
    if (word == USART_GTPR + 4 || word == USART_GTPR + 8)
        return 0;
#endif
    if (word > USART_GTPR) {
        no_register(p, USART_NAME, reg);
        return 0;
    }
    if (word == USART_SR)
        u->seen = words[0];
    stays(p, c, NEVER);
    return words[word / 4] >> 8 * (reg & 3) & lanes(bytes);
}

static void usart_write_cr1(nh_part *p, chip *c, int n, uint32_t value) {
    usart *u = &c->usart[n];
    uint32_t old = u->cr1;
    if (value & RWU)
        refuse(p, "the mute mode of a serial port (RWU in USART_CR1)");
    if (usart_busy(u) && ((old & ~value & (UE | TE)) || ((old ^ value) & (FRAME_BITS | OVER8))))
        nh_fault(p,
                 "%s_CR1 changes while a character is being sent, which spoils it (RM " SECTION("30.3.2", "25.3.2") ")",
                 USART_NAME);
    if (value & CR1_MORE)
        refuse(p, SAY_CR1_MORE);
    u->cr1 = value & (0x3ffd | OVER8 | SEVEN);
    if (transmits(u) && (old & (UE | TE)) != (UE | TE))
        u->preamble = true;
    if (!transmits(u) && (old & (UE | TE)) == (UE | TE))
        usart_silence(p, c, n);
    if ((value & UE) && (value & (TE | RE)) && (old & (UE | TE | RE)) != (value & (UE | TE | RE)) &&
        usart_divider(u) < 16)
        nh_fault(p, "%s is switched on with USART_BRR = 0x%x, which is too small", USART_NAME, (unsigned)u->brr);
}

static void usart_write_dr(nh_part *p, chip *c, int n, uint32_t value) {
    usart *u = &c->usart[n];
    (void)c;
    if (!transmits(u)) {
        nh_fault(p, "%s_DR is written while the transmitter is off (UE, TE)", USART_NAME);
        return;
    }
    if (u->waiting)
        nh_fault(p, "%s_DR is written while TXE = 0: a character is lost (RM " SECTION("30.3.2", "25.3.2") ")",
                 USART_NAME);
    u->flags &= ~(u->seen & (TC | PE));
    u->seen = 0;
    u->tx = value & 0x1ff;
    u->waiting = true;
}

static void usart_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    usart *u = &c->usart[n];
    uint32_t at = reg & 3;
    switch (reg & ~3u) {
    case USART_SR: /* RM 30.6.1: these four go by writing 0 */
        value = merged(~0u, value, at, bytes);
        u->flags &= value | ~(CTS | LBD | TC);
        if (!(value & RXNE))
            u->received = false;
        break;
    case USART_DR:
        if (at)
            return;
        usart_write_dr(p, c, n, value);
        break;
    case USART_BRR:
        value = merged(u->brr, value, at, bytes) & 0xffff;
        if (value != u->brr && usart_busy(u))
            nh_fault(p, "%s_BRR changes while a character is being sent, which spoils it", USART_NAME);
        u->brr = value;
        break;
    case USART_CR1:
        usart_write_cr1(p, c, n, merged(u->cr1, value, at, bytes));
        break;
    case USART_CR2:
        value = merged(u->cr2, value, at, bytes);
        /* 30.6.5: LBDL and CPOL to LBCL only say how, and nothing without LINEN and CLKEN. */
        if (value & CR2_REFUSED)
            refuse(p, SAY_CR2_REFUSED);
        if (value & BIT(12))
            refuse(p, "half a stop bit, which is for smart cards (STOP in USART_CR2)");
        if (value & CR2_MORE)
            refuse(p, SAY_CR2_MORE);
        u->cr2 = value & (LINEN | STOP_TWO | 0x76f);
        break;
    case USART_CR3:
        value = merged(u->cr3, value, at, bytes);
        if (value & CR3_REFUSED)
            refuse(p, "smart cards and IrDA of a serial port (USART_CR3)");
        if (value & CR3_MORE)
            refuse(p, SAY_CR3_MORE);
        u->cr3 = value & 0xfff & ~CR3_REFUSED;
        break;
    case USART_GTPR:
        u->gtpr = 0xffff & merged(u->gtpr, value, at, bytes); /* 30.6.7: for smart cards and IrDA alone */
        return;
#ifdef SAY_USART_MORE
    case USART_GTPR + 4:
    case USART_GTPR + 8:
        if (value)
            refuse(p, SAY_USART_MORE);
        return;
#endif
    default:
        no_register(p, USART_NAME, reg);
        return;
    }
    if (u->cr2 & LINEN) {
        if (u->cr2 & STOP_TWO || u->cr3 & HDSEL)
            nh_fault(p, "%s has LINEN along with two stop bits or HDSEL (RM " SECTION("30.3.8", "25.3.8") ")",
                     USART_NAME);
        u->cr1 &= ~OVER8; /* 30.6.4: held at 0 by hardware */
    }
    u->bit_fs = usart_bit(c, n);
    usart_wire(p, c, n);
    usart_send_look(p, c, n);
    usart_receive_plan(c, n);
    usart_pads(p, c, n);
    usart_tell(p, c, n);
}

static const block_kind usart_kind = {
    .read = usart_read,
    .write = usart_write,
    .reset = usart_reset,
    .clock = usart_clock,
    .out = usart_out,
    .in = usart_in,
    /* A receiver without a pin hears nothing; a transmitter that waits for CTS without a pin waits. */
    .idle = BIT(SIG_TX) | BIT(SIG_RX) | BIT(SIG_CTS),
};
