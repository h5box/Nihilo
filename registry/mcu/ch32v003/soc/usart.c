/* usart.c - USART1, asynchronous (RM chapter 12).
 *
 * The transmitter has an alarm for each change of its level and for the end of a
 * frame. The receiver puts a frame together from the times at which the line has
 * changed and has one alarm, in the middle of the stop bit.
 *
 * Transceivers pass on whole characters, see "transfers" in nh_model.h. To one of those a character
 * goes as a message, and it makes the edges at its other end for whoever wants them. */

enum {
    USART_STATR = 0x00,
    USART_DATAR = 0x04,
    USART_BRR = 0x08,
    USART_CTLR1 = 0x0c,
    USART_CTLR2 = 0x10,
    USART_CTLR3 = 0x14,
    USART_GPR = 0x18,
};
/* STATR */
#define PE BIT(0)
#define FE BIT(1)
#define NE BIT(2)
#define ORE BIT(3)
#define IDLE BIT(4)
#define RXNE BIT(5)
#define TC BIT(6)
#define TXE BIT(7)
/* CTLR1 */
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
#define M9 BIT(12)
#define UE BIT(13)
/* CTLR3 */
#define EIE BIT(0)
#define HDSEL BIT(3)
#define DMAR BIT(6)
#define DMAT BIT(7)

static void usart_init(chip *c) {
    c->usart.statr = TXE | TC;
    c->usart.high = c->usart.line = true;
    c->usart.idle_told = true;
}

static uint32_t word_bits(const chip *c) {
    return c->usart.ctlr1 & M9 ? 9 : 8;
}

/* A frame up to its first stop bit, in cycles. */
static uint64_t frame_time(const chip *c) {
    return (uint64_t)(word_bits(c) + 2) * c->usart.brr;
}

static bool transmits(const chip *c) {
    return (c->usart.ctlr1 & (UE | TE)) == (UE | TE);
}

static bool receives(const chip *c) {
    return (c->usart.ctlr1 & (UE | RE)) == (UE | RE) && (c->apb2_on & APB2_USART);
}

/* RM 12.5: with a single wire the pin is let go while nothing is sent. */
static nh_out usart_out(const chip *c) {
    if (!transmits(c) || ((c->usart.ctlr3 & HDSEL) && !c->usart.sending))
        return NH_Z;
    return c->usart.high ? NH_HIGH : NH_LOW;
}

static void usart_irqs(chip *c) {
    uint32_t s = c->usart.statr, one = c->usart.ctlr1;
    bool on = ((one & TXEIE) && (s & TXE)) || ((one & TCIE) && (s & TC)) || ((one & RXNEIE) && (s & (RXNE | ORE))) ||
              ((one & IDLEIE) && (s & IDLE)) || ((one & PEIE) && (s & PE)) ||
              ((c->usart.ctlr3 & (EIE | DMAR)) == (EIE | DMAR) && (s & (FE | NE | ORE)));
    irq_line(c, IRQ_USART, on);
    if ((c->usart.ctlr3 & DMAT) || (c->usart.ctlr3 & DMAR))
        dma_look(c);
}

/* ---------------------------------------------------------------- sending */

static uint32_t with_parity(const chip *c, uint32_t word) {
    if (!(c->usart.ctlr1 & PCE))
        return word;
    uint32_t top = BIT(word_bits(c) - 1);
    bool odd = c->usart.ctlr1 & PS;
    word &= top - 1;
    return word | ((__builtin_parity(word) != odd) ? top : 0);
}

/* RM 12.10.5, STOP, in halves of a bit */
static uint32_t stop_halves(const chip *c) {
    static const uint8_t halves[] = {2, 1, 4, 3};
    return halves[c->usart.ctlr2 >> 12 & 3];
}

/* Sends levels, the lowest bit first; `halves` is their length in half bits. */
static void send_frame(nh_part *p, chip *c, uint32_t levels, uint32_t halves) {
    c->usart.frame = levels;
    c->usart.halves = halves;
    c->usart.frame_start = c->cycle;
    c->usart.sending = true;
    send_due(p, c);
}

#define USART_PORT NH_CHIP_PORT

static void usart_unwire(nh_part *p, chip *c) {
    static const int none[4] = {NH_NOWHERE, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE};
    if (c->usart.port)
        nh_attach(p, USART_PORT, NH_NO_PORT, none);
    c->usart.port = 0;
}

/* Sends a character or a break as a message, if a transceiver takes it. Not over a single wire or
 * from an open drain, nor with half a stop bit or below 233 baud, which no message can have. The length of a
 * bit is rounded down, so that a message is never longer than its frame here. */
static bool says(nh_part *p, chip *c, uint32_t word, uint32_t bits, uint32_t halves, uint8_t flags) {
    int pad = usart_map(c)[UART_TX];
    uint64_t bit_ps = c->usart.brr * c->period_fs / 1000;
    bool pushes = (pad_mode(c, pad) & 3) && (pad_mode(c, pad) & 12) == 8 && !pad_taken(c, pad);
    if (!pushes || (c->usart.ctlr3 & HDSEL) || (halves != 2 && halves != 4) || bit_ps > UINT32_MAX) {
        usart_unwire(p, c);
        return false;
    }
    int pin = pin_of_pad[pad];
    if (c->usart.port != pin + 1) {
        c->usart.port = pin + 1;
        nh_attach(p, USART_PORT, NH_UART, (const int[4]){pin, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE});
    }
    if (!nh_passed_on(p, USART_PORT) || !nh_can_send(p, USART_PORT))
        return false;
    nh_msg m = nh_spi_word(word, (int)bits, (uint32_t)bit_ps, flags | (halves == 4 ? NH_STOP2 : 0));
    nh_send(p, USART_PORT, &m);
    return true;
}

/* Something to send may have come, and the last frame may be over. */
static void send_next(nh_part *p, chip *c) {
    if (c->usart.sending || !transmits(c))
        return;
    uint32_t bits = word_bits(c);
    if (c->usart.preamble) { /* RM 12.2: an idle frame after TE */
        c->usart.preamble = false;
        c->usart.idles = true;
        send_frame(p, c, ~0u, 2 * bits + 4);
    } else if (!(c->usart.statr & TXE)) {
        c->usart.statr |= TXE;
        uint32_t word = with_parity(c, c->usart.tdr & (BIT(bits) - 1));
        uint32_t stop = stop_halves(c);
        bool said = says(p, c, word, bits, stop, 0);
        send_frame(p, c, said ? ~0u : word << 1 | ~0u << (bits + 1), 2 * (bits + 1) + stop);
    } else if (c->usart.ctlr1 & SBK) {
        c->usart.ctlr1 &= ~SBK;
        /* A message has nine bits and one for parity at most. */
        bool said = says(p, c, 0, bits < 9 ? bits + 1 : 9, 2, NH_BREAK | (bits < 9 ? 0 : NH_EVEN));
        send_frame(p, c, said ? ~0u : ~0u << (bits + 2), 2 * (bits + 3));
    }
}

/* A frame begins, changes its level or ends. */
static void send_due(nh_part *p, chip *c) {
    uint64_t gone = c->cycle - c->usart.frame_start, length = (uint64_t)c->usart.halves * c->usart.brr / 2;
    if (gone >= length) {
        c->usart.sending = c->usart.idles = false;
        send_next(p, c);
        if (!c->usart.sending)
            c->usart.statr |= TC;
    } else {
        uint32_t bit = (uint32_t)(gone / c->usart.brr);
        bool high = c->usart.frame >> bit & 1;
        while (bit < 31 && (c->usart.frame >> bit & 1) == high)
            bit++;
        uint64_t change = (uint64_t)bit * c->usart.brr;
        c->usart.high = high;
        wait_for(c, WAIT_SEND, c->usart.frame_start + (change < length ? change : length));
    }
    pad_refresh(p, c, usart_map(c)[UART_TX]);
    usart_irqs(c);
}

/* -------------------------------------------------------------- receiving */

/* The line has had its present level since the last change. Takes over all bits
 * whose middle lies before now. The manual does not say when a bit is sampled; as
 * in related controllers it is three times, at 7, 8 and 9 sixteenths. */
static void take_bits(chip *c) {
    uint32_t brr = c->usart.brr;
    while (c->usart.taken < word_bits(c) + 2) {
        uint64_t middle = c->usart.start + (uint64_t)c->usart.taken * brr + brr / 2;
        if (c->cycle < middle)
            return;
        c->usart.got |= (uint32_t)c->usart.line << c->usart.taken++;
    }
}

static void check_noise(chip *c) {
    uint32_t brr = c->usart.brr;
    uint64_t in_bit = (c->cycle - c->usart.start) % brr;
    if (in_bit > brr / 2 - brr / 16 && in_bit < brr / 2 + brr / 16)
        c->usart.noisy = true;
}

/* When the line will have been quiet for a whole frame, if nothing comes. */
static uint64_t idle_at(const chip *c) {
    bool waits = receives(c) && !c->usart.idle_told && !c->usart.receiving && c->usart.line;
    return waits ? c->usart.quiet + frame_time(c) : NEVER;
}

static void check_idle(chip *c) {
    if (c->cycle < idle_at(c))
        return;
    c->usart.idle_told = true;
    c->usart.statr |= IDLE;
}

static void receive_plan(chip *c) {
    uint64_t when = NEVER;
    if (c->usart.receiving)
        when = c->usart.start + frame_time(c) - (c->usart.brr + 1) / 2;
    else if (c->usart.ctlr1 & IDLEIE)
        when = idle_at(c);
    wait_for(c, WAIT_RECEIVE, when);
}

/* So often two edges have to be as far apart as the closest ones: once may be a spike. */
#define ALIKE 3

/* The closest edges of a text are one bit apart. */
static void measure_bits(chip *c) {
    uint64_t gap = c->cycle - c->usart.edge;
    uint32_t apart = gap < UINT32_MAX ? (uint32_t)gap : UINT32_MAX, near = c->usart.nearest;
    if (!near || apart < near - near / 16) {
        c->usart.nearest = apart;
        c->usart.alike = 1;
    } else if (apart <= near + near / 16) {
        c->usart.alike += c->usart.alike < ALIKE;
    }
}

/* A program that is set to another rate than its sender hears nonsense and cannot know why; whoever looks for the
 * reason should. Bits closer than its own are proof. Without single bits a text at the right rate looks slow, so that
 * counts only once a stop bit was missing. */
static void tell_rate(nh_part *p, const chip *c, bool torn) {
    /* An edge is seen up to a cycle late. */
    double own = c->usart.brr, near = c->usart.nearest;
    if (c->usart.alike == ALIKE && (near + 1 < 0.95 * own || (torn && near - 1 > 1.05 * own)))
        nh_note_once(p, "its serial input listens with %.0f baud, but what comes has %.0f baud", hclk(c) / own,
                     hclk(c) / near);
}

static void usart_line(nh_part *p, chip *c, bool high) {
    if (high == c->usart.line)
        return;
    if (!receives(c) || c->usart.brr < 16) {
        c->usart.line = high;
        c->usart.edge = c->cycle;
        return;
    }
    /* Also between two frames: at ten times the rate of the sender each ends before the next edge comes. */
    measure_bits(c);
    c->usart.edge = c->cycle;
    if (c->usart.receiving) {
        take_bits(c);
        check_noise(c);
        tell_rate(p, c, false);
        /* A start bit that does not reach its middle was none. */
        if (high && !c->usart.taken)
            c->usart.receiving = false;
    } else if (!high) {
        check_idle(c);
        c->usart.receiving = true;
        c->usart.noisy = false;
        c->usart.got = c->usart.taken = 0;
        c->usart.start = c->cycle;
    }
    c->usart.line = high;
    c->usart.quiet = c->cycle;
    receive_plan(c);
    usart_irqs(c);
}

/* A whole frame has been seen, up to the middle of its stop bit. */
static void frame_received(chip *c) {
    uint32_t bits = word_bits(c), word = c->usart.got >> 1 & (BIT(bits) - 1), flags = 0;
    c->usart.receiving = false;
    c->usart.quiet = c->cycle;
    c->usart.idle_told = false;
    if (!(c->usart.got >> (bits + 1)))
        flags |= FE;
    if (c->usart.noisy)
        flags |= NE;
    if ((c->usart.ctlr1 & PCE) && with_parity(c, word) != word)
        flags |= PE;
    if (c->usart.statr & RXNE) {
        flags |= ORE; /* RM 12.10.1: DATAR keeps the older word */
    } else {
        c->usart.rdr = word;
        flags |= RXNE;
    }
    c->usart.statr |= flags;
}

static void receive_due(nh_part *p, chip *c) {
    if (c->usart.receiving) {
        take_bits(c);
        frame_received(c);
        tell_rate(p, c, c->usart.statr & FE);
    } else {
        check_idle(c);
    }
    receive_plan(c);
    usart_irqs(c);
}

/* -------------------------------------------------------------- registers */

static void usart_reset(nh_part *p, chip *c) {
    usart_unwire(p, c);
    memset(&c->usart, 0, sizeof c->usart);
    usart_init(c);
    wait_for(c, WAIT_SEND, NEVER);
    wait_for(c, WAIT_RECEIVE, NEVER);
    pad_refresh(p, c, usart_map(c)[UART_TX]);
    usart_irqs(c);
}

static void usart_stops(nh_part *p, chip *c) {
    if (c->usart.sending || !(c->usart.statr & TXE))
        nh_fault(p, "the clock of USART1 is switched off while it is sending");
    usart_unwire(p, c);
    c->usart.sending = c->usart.receiving = false;
    wait_for(c, WAIT_SEND, NEVER);
    wait_for(c, WAIT_RECEIVE, NEVER);
}

static uint32_t usart_data(chip *c) {
    /* RM 12.10.1: IDLE and the errors go by a read of STATR and then of DATAR. */
    c->usart.statr &= ~(RXNE | (c->usart.read_flags & (PE | FE | NE | ORE | IDLE)));
    c->usart.read_flags = 0;
    usart_irqs(c);
    return c->usart.rdr;
}

static uint32_t usart_read(nh_part *p, chip *c, uint32_t reg) {
    if (reg != USART_DATAR)
        stays(p, c, reg == USART_STATR ? idle_at(c) : NEVER);
    switch (reg) {
    case USART_STATR:
        check_idle(c);
        c->usart.read_flags = c->usart.statr;
        return c->usart.statr;
    case USART_DATAR:
        return usart_data(c);
    case USART_BRR:
        return c->usart.brr;
    case USART_CTLR1:
        return c->usart.ctlr1;
    case USART_CTLR2:
        return c->usart.ctlr2;
    case USART_CTLR3:
        return c->usart.ctlr3;
    case USART_GPR:
        return c->usart.gpr;
    }
    no_register(p, "USART1", reg);
    return 0;
}

static void write_uart_ctlr1(nh_part *p, chip *c, uint32_t value) {
    uint32_t old = c->usart.ctlr1;
    if (value & RWU)
        refuse(p, "the mute mode of USART1 (RWU in USART_CTLR1)");
    if ((value & UE) && (value & (TE | RE)) && c->usart.brr < 16)
        nh_fault(p, "USART1 is switched on with USART_BRR = %u, less than 16 clocks per bit", (unsigned)c->usart.brr);
    /* An idle frame that ends early is only shorter. */
    if (c->usart.sending && !c->usart.idles && ((old ^ value) & (UE | TE | M9 | PCE)))
        nh_fault(p, "USART_CTLR1 changes while a frame is being sent, which spoils it");
    c->usart.ctlr1 = value & 0x3fff;
    if (transmits(c) && (old & (UE | TE)) != (UE | TE))
        c->usart.preamble = true;
    if (!transmits(c)) {
        c->usart.sending = c->usart.preamble = c->usart.idles = false;
        c->usart.high = true;
        usart_unwire(p, c);
        wait_for(c, WAIT_SEND, NEVER);
    }
    if (!receives(c))
        c->usart.receiving = false;
}

static void write_data(chip *c, uint32_t value) {
    if (c->usart.read_flags & TC)
        c->usart.statr &= ~TC;
    c->usart.read_flags = 0;
    c->usart.tdr = value & 0x1ff;
    c->usart.statr &= ~TXE;
}

static void usart_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    switch (reg) {
    case USART_STATR: /* writing 0 clears these, RM 12.10.1 */
        c->usart.statr &= value | ~(TC | RXNE);
        break;
    case USART_DATAR:
        write_data(c, value);
        break;
    case USART_BRR:
        if (c->usart.sending && value != c->usart.brr)
            nh_fault(p, "USART_BRR changes while a frame is being sent, which spoils it");
        c->usart.brr = value & 0xffff;
        c->usart.nearest = c->usart.alike = 0;
        break;
    case USART_CTLR1:
        write_uart_ctlr1(p, c, value);
        break;
    case USART_CTLR2:
        /* RM 12.10.5: the bits beside LINEN and CLKEN only say how, and nothing without them. */
        if (value & 0x4800)
            refuse(p, "LIN and synchronous mode of USART1 (USART_CTLR2)");
        c->usart.ctlr2 = value & 0x376f;
        break;
    case USART_CTLR3:
        /* RM 12.10.6: CTSIE, NACK and IRLP say nothing without CTSE, SCEN and IREN. */
        if (value & 0x0322)
            refuse(p, "IrDA, smart card and flow control of USART1 (USART_CTLR3)");
        c->usart.ctlr3 = value & 0x04dd;
        pins_inputs(p, c);
        break;
    case USART_GPR:
        c->usart.gpr = value & 0xffff; /* RM 12.10.7: for IrDA and smart cards alone */
        break;
    default:
        no_register(p, "USART1", reg);
    }
    send_next(p, c);
    receive_plan(c);
    pad_refresh(p, c, usart_map(c)[UART_TX]);
    usart_irqs(c);
}
