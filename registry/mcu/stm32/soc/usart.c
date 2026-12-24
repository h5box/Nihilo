/* usart.c - serial ports: USART1 to USART3 and UART4 (RM chapter 40), LPUART1 (RM chapter 41).
 *
 * Asynchronous, on two wires or one, with FIFOs, flow control and driver enable. They run by time and
 * not by cycles of HCLK, because their clock may be another one. The transmitter has an alarm for
 * each change of its level and for the end of a frame. The receiver puts a frame together from the
 * times at which the line has changed and has one alarm. Left out and refused: synchronous mode,
 * smart cards, IrDA, LIN, mute mode, measuring the baud rate and waking up from Stop. */

enum {
    USART_CR1 = 0x00,
    USART_CR2 = 0x04,
    USART_CR3 = 0x08,
    USART_BRR = 0x0c,
    USART_GTPR = 0x10,
    USART_RTOR = 0x14,
    USART_RQR = 0x18,
    USART_ISR = 0x1c,
    USART_ICR = 0x20,
    USART_RDR = 0x24,
    USART_TDR = 0x28,
    USART_PRESC = 0x2c,
};
/* CR1 */
#define UE BIT(0)
#define UESM BIT(1)
#define RE BIT(2)
#define TE BIT(3)
#define IDLEIE BIT(4)
#define RXNEIE BIT(5)
#define TCIE BIT(6)
#define TXEIE BIT(7)
#define PEIE BIT(8)
#define PS BIT(9)
#define PCE BIT(10)
#define M0 BIT(12)
#define MME BIT(13)
#define CMIE BIT(14)
#define OVER8 BIT(15)
#define RTOIE BIT(26)
#define EOBIE BIT(27)
#define M1 BIT(28)
#define FIFOEN BIT(29)
#define TXFEIE BIT(30)
#define RXFFIE BIT(31)
#define CR1_FIXED (PS | PCE | BIT(11) | M0 | OVER8 | 0x03ff0000u | M1 | FIFOEN) /* only while UE = 0 */
/* CR2 */
#define CR2_REFUSED 0x00704f69u /* SLVEN, DIS_NSS, LBDL, LBDIE, the clock output, LINEN, ABREN, ABRMOD */
#define STOP_HALF BIT(12)
#define STOP_TWO BIT(13)
#define SWAP BIT(15)
#define RXINV BIT(16)
#define TXINV BIT(17)
#define DATAINV BIT(18)
#define MSBFIRST BIT(19)
#define RTOEN BIT(23)
#define CR2_FIXED 0x000ff000u
/* CR3 */
#define EIE BIT(0)
#define HDSEL BIT(3)
#define DMAR BIT(6)
#define DMAT BIT(7)
#define RTSE BIT(8)
#define CTSE BIT(9)
#define CTSIE BIT(10)
#define ONEBIT BIT(11)
#define OVRDIS BIT(12)
#define DEM BIT(14)
#define DEP BIT(15)
#define TXFTIE BIT(23)
#define RXFTIE BIT(28)
#define CR3_REFUSED 0x017e2036u /* smart cards, IrDA, DDRE, waking up */
#define CR3_FIXED (HDSEL | RTSE | CTSE | ONEBIT | OVRDIS | DEM | DEP)
/* RQR */
#define SBKRQ BIT(1)
#define RXFRQ BIT(3)
#define TXFRQ BIT(4)
/* ISR */
#define PE BIT(0)
#define FE BIT(1)
#define NE BIT(2)
#define ORE BIT(3)
#define IDLE BIT(4)
#define RXNE BIT(5)
#define TC BIT(6)
#define TXE BIT(7)
#define CTSIF BIT(9)
#define CTS BIT(10)
#define RTOF BIT(11)
#define BUSY BIT(16)
#define CMF BIT(17)
#define SBKF BIT(18)
#define TEACK BIT(21)
#define REACK BIT(22)
#define TXFE BIT(23)
#define RXFF BIT(24)
#define RXFT BIT(26)
#define TXFT BIT(27)

enum { LPUART = 4 }; /* its number among the serial ports */
static const uint8_t usart_blocks[USARTS] = {B_USART1, B_USART2, B_USART3, B_UART4, B_LPUART1};
static const uint8_t usart_irqs[USARTS] = {IRQ_USART1, IRQ_USART2, IRQ_USART3, IRQ_UART4, IRQ_LPUART1};
/* Requests to the DMA for receiving; those for sending follow them (RM table 93). */
static const uint8_t usart_requests[USARTS] = {DMA_USART1_RX, DMA_USART2_RX, DMA_USART3_RX, DMA_UART4_RX,
                                               DMA_LPUART1_RX};
#define USART_NAME blocks[usart_blocks[n]].name

static void usart_send_next(nh_part *p, chip *c, int n);

/* --------------------------------------------------------------- settings */

static uint32_t word_bits(const usart *u) {
    return u->cr1 & M1 ? 7 : u->cr1 & M0 ? 9 : 8;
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
static int tx_signal(const usart *u) {
    return u->cr2 & SWAP ? SIG_RX : SIG_TX;
}
/* RM 40.5.15: with one wire the pin for sending is the one for listening as well. */
static int rx_signal(const usart *u) {
    return !(u->cr3 & HDSEL) == !(u->cr2 & SWAP) ? SIG_RX : SIG_TX;
}

static nh_time bits_time(const usart *u, uint64_t bits) {
    return bits * u->bit_fs / 1000;
}
/* A sixteenth or eighth of a bit */
static uint64_t sample_fs(const usart *u) {
    return u->bit_fs / (u->cr1 & OVER8 ? 8 : 16);
}

/* Length of a bit in femtoseconds, RM 40.5.7 and 41.4.7. LPUART makes bits of whole cycles that are
 * right on the average; here each has the average length. */
static uint64_t usart_bit(const chip *c, int n) {
    static const uint16_t dividers[16] = {1,  2,  4,   6,   8,   10,  12,  16,
                                          32, 64, 128, 256, 256, 256, 256, 256}; /* RM 40.8.14 */
    const usart *u = &c->comms.usart[n];
    if (!block_on(c, usart_blocks[n]))
        return 0;
    uint64_t clock = kernel_fs(c, usart_blocks[n]) * dividers[u->presc];
    if (n == LPUART)
        return clock * u->brr / 256;
    if (u->cr1 & OVER8)
        return clock * ((u->brr & 0xfff0) | (u->brr & 7) << 1) / 2;
    return clock * u->brr;
}

/* ------------------------------------------------------------------ flags */

/* RM 40.8.4: eighths of the FIFO, 7 stands for a reserved value */
static uint32_t threshold(uint32_t code) {
    static const uint8_t characters[] = {1, 2, 4, 6, 7, 8, 8, 8};
    return characters[code];
}

static uint32_t usart_status(const chip *c, int n) {
    const usart *u = &c->comms.usart[n];
    uint32_t s = u->flags;
    if (u->rx_count)
        s |= RXNE;
    if (u->receiving)
        s |= BUSY;
    if (u->breaks)
        s |= SBKF;
    if (transmits(u))
        s |= TEACK;
    if ((u->cr1 & (UE | RE)) == (UE | RE))
        s |= REACK;
    if (!pad_seen(c, usart_blocks[n], SIG_CTS) && (u->cr1 & UE))
        s |= CTS;
    if (!(u->cr1 & FIFOEN))
        return s | (u->tx_count ? 0 : TXE);
    if (u->tx_count < USART_FIFO)
        s |= TXE;
    if (!u->tx_count)
        s |= TXFE;
    if (USART_FIFO - u->tx_count >= threshold(u->cr3 >> 29))
        s |= TXFT;
    if (u->rx_count >= threshold(u->cr3 >> 25 & 7))
        s |= RXFT;
    if (u->rx_count > USART_FIFO)
        s |= RXFF;
    return s;
}

/* RM table 378 */
static bool usart_calls(const usart *u, uint32_t s) {
    static const struct {
        uint32_t enable, flags;
    } one[] = {{IDLEIE, IDLE}, {RXNEIE, RXNE | ORE}, {TCIE, TC},     {TXEIE, TXE},  {PEIE, PE},
               {CMIE, CMF},    {RTOIE, RTOF},        {TXFEIE, TXFE}, {RXFFIE, RXFF}},
      three[] = {{EIE, FE | NE | ORE}, {CTSIE, CTSIF}, {TXFTIE, TXFT}, {RXFTIE, RXFT}};
    for (size_t i = 0; i < sizeof one / sizeof *one; i++)
        if ((u->cr1 & one[i].enable) && (s & one[i].flags))
            return true;
    for (size_t i = 0; i < sizeof three / sizeof *three; i++)
        if ((u->cr3 & three[i].enable) && (s & three[i].flags))
            return true;
    return false;
}

/* After anything has happened */
static void usart_tell(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    uint32_t s = usart_status(c, n), enabled = u->cr1 & UE;
    bool on = enabled && usart_calls(u, s);
    dma_ask(p, c, usart_requests[n], enabled && (u->cr3 & DMAR) && (s & RXNE));
    dma_ask(p, c, usart_requests[n] + 1, enabled && (u->cr3 & DMAT) && (s & TXE));
    if (on != u->calls) {
        u->calls = on;
        irq_line(p, c, usart_irqs[n], on);
    }
    if (u->cr3 & (RTSE | DEM))
        pad_out(p, c, usart_blocks[n], SIG_RTS);
}

/* ---------------------------------------------------------------- sending */

/* TX_LEAD and TX_TAIL: the driver of the bus is on before the first and after the last frame. */
enum { TX_NOTHING, TX_LEAD, TX_IDLES, TX_FRAME, TX_BREAK, TX_TAIL };

static nh_out level_of(bool high) {
    return high ? NH_HIGH : NH_LOW;
}

static nh_out usart_out(chip *c, int n, int signal) {
    const usart *u = &c->comms.usart[n];
    if (signal == SIG_RTS) {
        if (u->cr3 & DEM)
            return level_of((u->sends >= TX_LEAD && u->sends != TX_IDLES) != !!(u->cr3 & DEP));
        /* RM 40.5.20: high when the next character would find no room, and also without a receiver, of
         * which the manual says nothing. */
        bool full = u->rx_count > (u->cr1 & FIFOEN ? USART_FIFO - 1 : 0);
        return u->cr3 & RTSE ? level_of(full || !receives(u)) : NH_Z;
    }
    if (signal != tx_signal(u) || !transmits(u))
        return NH_Z;
    if ((u->cr3 & HDSEL) && u->sends != TX_FRAME && u->sends != TX_BREAK)
        return NH_Z;
    return level_of(u->high != !!(u->cr2 & TXINV));
}

/* RM 40.5.12: the parity takes the place of the highest bit. */
static uint32_t with_parity(const usart *u, uint32_t word) {
    if (!(u->cr1 & PCE))
        return word;
    uint32_t top = BIT(word_bits(u) - 1);
    word &= top - 1;
    return word | (__builtin_parity(word) != !!(u->cr1 & PS) ? top : 0);
}

/* A character as it goes over the wire, first bit lowest, and back */
static uint32_t on_wire(const usart *u, uint32_t word) {
    uint32_t bits = word_bits(u), turned = 0;
    if (u->cr2 & DATAINV)
        word = ~word;
    word &= BIT(bits) - 1;
    if (!(u->cr2 & MSBFIRST))
        return word;
    for (uint32_t i = 0; i < bits; i++)
        turned |= (word >> i & 1) << (bits - 1 - i);
    return turned;
}

/* The time in which the driver of the bus is on before (DEAT) and after (DEDT) a message:
 * RM 40.5.20 in samples, 41.4.13 in cycles. */
static nh_time driver_time(const chip *c, int n, int field) {
    const usart *u = &c->comms.usart[n];
    uint64_t count = u->cr1 >> field & 31;
    if (n != LPUART)
        return count * sample_fs(u) / 1000;
    uint32_t factor = u->brr >> 11 & 0x3ff;
    return (1 + count * (factor ? factor : 1)) * kernel_fs(c, B_LPUART1) / 1000;
}

/* The level changes or a phase ends. */
static void usart_send_plan(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    nh_time when = NH_NEVER;
    if (u->sends == TX_LEAD || u->sends == TX_TAIL) {
        when = u->began + driver_time(c, n, u->sends == TX_LEAD ? 21 : 16);
    } else if (u->sends != TX_NOTHING) {
        uint32_t bit = u->sent;
        while (++bit < u->length && (u->frame >> bit & 1) == (u->frame >> u->sent & 1))
            ;
        u->sent = (uint8_t)bit;
        when = u->began + bits_time(u, bit);
    }
    wait_time(c, WAIT_USART1_TX + n, when);
    pad_out(p, c, usart_blocks[n], tx_signal(u));
}

static void send_phase(nh_part *p, chip *c, int n, int phase, uint32_t frame, uint32_t length) {
    usart *u = &c->comms.usart[n];
    u->sends = (uint8_t)phase;
    u->frame = frame;
    u->length = (uint8_t)length;
    u->sent = 0;
    u->began = c->now;
    u->high = frame & 1;
    usart_send_plan(p, c, n);
}

/* Between two frames: what comes next? */
static void usart_send_next(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    uint32_t bits = word_bits(u), stop = stop_bits(u);
    if (!transmits(u) || !u->bit_fs)
        return;
    bool held = (u->cr3 & CTSE) && pad_seen(c, usart_blocks[n], SIG_CTS);
    bool more = u->breaks || (u->tx_count && !held);
    if (u->preamble) {
        u->preamble = false;
        send_phase(p, c, n, TX_IDLES, ~0u, bits + 1 + stop);
    } else if (more && (u->cr3 & DEM) && (u->sends == TX_NOTHING || u->sends == TX_IDLES)) {
        send_phase(p, c, n, TX_LEAD, ~0u, 1);
    } else if (u->breaks) {
        send_phase(p, c, n, TX_BREAK, ~0u << (bits + 2), bits + 4);
    } else if (more) {
        uint32_t word = on_wire(u, with_parity(u, u->tx[0]));
        memmove(u->tx, u->tx + 1, sizeof u->tx - sizeof *u->tx);
        u->tx_count--;
        send_phase(p, c, n, TX_FRAME, word << 1 | ~0u << (bits + 1), bits + 1 + stop);
    } else {
        if (!u->tx_count)
            u->flags |= TC;
        bool tail = (u->cr3 & DEM) && u->sends >= TX_FRAME && u->sends != TX_TAIL;
        send_phase(p, c, n, tail ? TX_TAIL : TX_NOTHING, ~0u, 1);
    }
}

static void usart_send_due(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    if (u->sends == TX_TAIL) {
        u->sends = TX_NOTHING;
        usart_send_next(p, c, n);
    } else if (u->sends == TX_LEAD || u->sent >= u->length) {
        usart_send_next(p, c, n);
    } else {
        u->high = u->frame >> u->sent & 1;
        if (u->sends == TX_BREAK)
            u->breaks = false; /* RM 40.8.9, SBKF: during its stop bits */
        usart_send_plan(p, c, n);
    }
    usart_tell(p, c, n);
}

/* Something new to send, or a reason not to send has gone. */
static void usart_send_look(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    if (u->sends == TX_NOTHING && (u->tx_count || u->breaks || u->preamble))
        usart_send_next(p, c, n);
}

/* -------------------------------------------------------------- receiving */

/* The line has had its present level since the last change. Takes over all bits whose middle lies
 * before now. The three samples of a bit lie around its middle (RM figures 570 and 571). */
static void take_bits(const chip *c, usart *u) {
    while (u->taken < word_bits(u) + 2) {
        if (c->now < u->started + bits_time(u, u->taken) + u->bit_fs / 2000)
            return;
        u->got |= (uint32_t)u->line << u->taken++;
    }
}

/* A change between two of the samples of a bit */
static bool between_samples(const chip *c, const usart *u) {
    uint64_t in_bit = (c->now - u->started) * 1000 % u->bit_fs, middle = u->bit_fs / 2;
    return in_bit > middle - sample_fs(u) && in_bit < middle + sample_fs(u);
}

/* When the character under way is over, or when the line will have been quiet for so long that a flag
 * tells. */
static void usart_receive_plan(chip *c, int n) {
    const usart *u = &c->comms.usart[n];
    nh_time when = NH_NEVER;
    if (receives(u) && u->receiving) {
        /* RM 40.5.6: after the samples of the stop bit; with two of them at the end of the first */
        when = u->started + bits_time(u, word_bits(u) + 1);
        when += (u->cr2 & STOP_TWO ? u->bit_fs : u->bit_fs / 2 + 2 * sample_fs(u)) / 1000;
    } else if (receives(u) && u->line) {
        if (u->awaits_idle)
            when = u->quiet + bits_time(u, word_bits(u) + 1 + stop_bits(u));
        nh_time limit = u->quiet + bits_time(u, u->rtor & 0xffffff) + 2 * sample_fs(u) / 1000;
        if (u->awaits_limit && (u->cr2 & RTOEN) && limit < when)
            when = limit;
    }
    wait_time(c, WAIT_USART1_RX + n, when);
}

/* The oldest character shows its errors. */
static void show_errors(usart *u) {
    if (u->rx_count)
        u->flags |= u->rx[0] >> 16;
}

static void character_received(chip *c, int n) {
    usart *u = &c->comms.usart[n];
    uint32_t bits = word_bits(u), errors = 0, room = u->cr1 & FIFOEN ? USART_FIFO + 1 : 1;
    uint32_t word = on_wire(u, u->got >> 1);
    u->receiving = false;
    /* The quiet begins with the end of the stop bits, RM 40.5.16. */
    u->quiet = u->started + bits_time(u, bits + 1 + stop_bits(u));
    u->awaits_idle = u->awaits_limit = true;
    if (!(u->got >> (bits + 1)))
        errors |= FE;
    if (u->noisy && !(u->cr3 & ONEBIT))
        errors |= NE;
    if ((u->cr1 & PCE) && with_parity(u, word) != word)
        errors |= PE;
    /* RM 40.5.6: "any data received during overrun is lost". Taken at its word: until ORE is cleared. */
    if (u->rx_count == room && (u->cr3 & OVRDIS))
        u->rx_count--;
    if (u->rx_count == room || (u->flags & ORE)) {
        u->flags |= ORE;
        return;
    }
    u->rx[u->rx_count++] = word | errors << 16;
    if (u->rx_count == 1)
        show_errors(u);
    if (word == u->cr2 >> 24)
        u->flags |= CMF;
}

static void usart_receive_due(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    if (u->receiving) {
        take_bits(c, u);
        character_received(c, n);
    } else {
        if (u->awaits_idle && c->now >= u->quiet + bits_time(u, word_bits(u) + 1 + stop_bits(u))) {
            u->awaits_idle = false;
            u->flags |= IDLE;
        }
        if (u->awaits_limit && (u->cr2 & RTOEN) && c->now > u->quiet + bits_time(u, u->rtor & 0xffffff)) {
            u->awaits_limit = false;
            u->flags |= RTOF;
        }
    }
    usart_receive_plan(c, n);
    usart_tell(p, c, n);
}

static void usart_line(nh_part *p, chip *c, int n, bool high) {
    usart *u = &c->comms.usart[n];
    if (high == u->line)
        return;
    if (!receives(u)) {
        u->line = high;
        return;
    }
    if (u->receiving) {
        take_bits(c, u);
        u->noisy |= between_samples(c, u);
        if (high && !u->taken) { /* RM 40.5.6: no start bit, for LPUART RM 41.4.6 */
            u->receiving = false;
            if (n == LPUART)
                u->flags |= NE;
        } else if (!high && u->taken == word_bits(u) + 2) {
            character_received(c, n); /* the other side sends fewer stop bits */
        }
    }
    if (!u->receiving && !high) {
        u->receiving = true;
        u->noisy = false;
        u->got = u->taken = 0;
        u->started = c->now;
    }
    u->line = high;
    usart_receive_plan(c, n);
    usart_tell(p, c, n);
}

static void usart_in(nh_part *p, chip *c, int n, int signal, bool high) {
    usart *u = &c->comms.usart[n];
    if (signal == SIG_CTS && (u->cr3 & CTSE) && (u->cr1 & UE) && high != u->cts) {
        u->flags |= CTSIF;
        usart_send_look(p, c, n);
        usart_tell(p, c, n);
    }
    if (signal == SIG_CTS)
        u->cts = high;
    if (signal == rx_signal(u))
        usart_line(p, c, n, high != !!(u->cr2 & RXINV));
}

/* -------------------------------------------------------------- registers */

/* Whatever is under way ends; the settings stay. */
static void usart_quiet(chip *c, int n) {
    usart *u = &c->comms.usart[n];
    u->flags = TC;
    u->tx_count = u->rx_count = 0;
    u->sends = TX_NOTHING;
    u->high = true;
    u->preamble = u->breaks = u->receiving = u->awaits_idle = u->awaits_limit = false;
    wait_time(c, WAIT_USART1_TX + n, NH_NEVER);
    wait_time(c, WAIT_USART1_RX + n, NH_NEVER);
}

static void usart_reset(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    bool called = u->calls;
    *u = (usart){.line = true, .calls = called};
    usart_quiet(c, n);
    usart_tell(p, c, n);
    pad_out(p, c, usart_blocks[n], SIG_TX);
    pad_out(p, c, usart_blocks[n], SIG_RX);
    pad_out(p, c, usart_blocks[n], SIG_RTS);
}

static bool usart_busy(const usart *u) {
    return (u->sends > TX_IDLES && u->sends != TX_TAIL) || u->tx_count;
}

static void usart_clock(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    uint64_t bit = usart_bit(c, n);
    if (bit == u->bit_fs)
        return;
    if (usart_busy(u))
        nh_fault(p, "the clock of %s changes while it is sending, which spoils the character", USART_NAME);
    u->bit_fs = bit;
    if (!bit) {
        usart_quiet(c, n);
        usart_tell(p, c, n);
    }
}

static uint32_t usart_take(nh_part *p, chip *c, int n) {
    usart *u = &c->comms.usart[n];
    uint32_t word = u->rx_count ? u->rx[0] & 0xffff : u->last;
    if (u->rx_count) {
        u->rx_count--;
        u->last = (uint16_t)word;
        memmove(u->rx, u->rx + 1, sizeof u->rx - sizeof *u->rx);
        show_errors(u);
        usart_tell(p, c, n);
    }
    return word;
}

static uint32_t usart_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    const usart *u = &c->comms.usart[n];
    uint32_t value = 0;
    if ((reg & ~3u) == USART_RDR)
        return (reg & 3 ? 0 : usart_take(p, c, n)) & lanes(bytes);
    stays(p, c, NEVER);
    switch (reg & ~3u) {
    case USART_CR1:
        value = u->cr1;
        break;
    case USART_CR2:
        value = u->cr2;
        break;
    case USART_CR3:
        value = u->cr3;
        break;
    case USART_BRR:
        value = u->brr;
        break;
    case USART_RTOR:
        value = u->rtor;
        break;
    case USART_ISR:
        value = usart_status(c, n);
        break;
    case USART_PRESC:
        value = u->presc;
        break;
    case USART_GTPR:
    case USART_RQR:
    case USART_ICR:
    case USART_TDR:
        break;
    default:
        no_register(p, USART_NAME, reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

/* Bits that can only be written while UE = 0 keep their value. */
static uint32_t usart_fixed(nh_part *p, const usart *u, int n, const char *reg, uint32_t old, uint32_t value,
                            uint32_t mask) {
    if (!(u->cr1 & UE) || !((old ^ value) & mask))
        return value;
    nh_fault(p, "bits 0x%08x of %s_%s can only be written while UE = 0 (RM 40.8)", (unsigned)((old ^ value) & mask),
             USART_NAME, reg);
    return (value & ~mask) | (old & mask);
}

static void usart_check_rate(nh_part *p, const chip *c, int n) {
    const usart *u = &c->comms.usart[n];
    uint32_t divider = u->cr1 & OVER8 ? (u->brr & 0xfff0) | (u->brr & 7) << 1 : u->brr;
    if (divider < (n == LPUART ? 0x300 : 16))
        nh_fault(p, "%s is switched on with %s_BRR = 0x%x, which is too small", USART_NAME, USART_NAME,
                 (unsigned)u->brr);
    if (!kernel_fs(c, usart_blocks[n]))
        nh_fault(p, "%s is switched on, but the clock that RCC_CCIPR selects for it does not run", USART_NAME);
}

static void usart_write_cr1(nh_part *p, chip *c, int n, uint32_t value) {
    usart *u = &c->comms.usart[n];
    uint32_t old = u->cr1;
    if (value & (UESM | MME | EOBIE) || (n == LPUART && value & (OVER8 | RTOIE)))
        refuse(p, "mute mode, waking up from Stop or a block of a smart card (UESM, MME, EOBIE of a serial port)");
    value = usart_fixed(p, u, n, "CR1", old, value, CR1_FIXED) & ~(UESM | MME | EOBIE);
    if ((old & ~value & (UE | TE)) && usart_busy(u))
        nh_fault(p, "%s is switched off while it is sending, which spoils the character (RM 40.5.5)", USART_NAME);
    u->cr1 = value;
    if (!(old & UE) && (value & UE))
        usart_check_rate(p, c, n);
    u->bit_fs = usart_bit(c, n);
    if ((old & UE) && !(value & UE))
        usart_quiet(c, n);
    if ((old & TE) && !(value & TE)) {
        u->sends = TX_NOTHING;
        u->high = true;
        u->preamble = false;
        u->flags |= TC;
        wait_time(c, WAIT_USART1_TX + n, NH_NEVER);
    }
    bool sent = (old & (UE | TE)) == (UE | TE), listened = (old & (UE | RE)) == (UE | RE);
    if (transmits(u) && !sent)
        u->preamble = true;
    if (!receives(u))
        u->receiving = u->awaits_idle = u->awaits_limit = false;
    else if (!listened)
        u->line = pad_seen(c, usart_blocks[n], rx_signal(u)) != !!(u->cr2 & RXINV);
}

static void usart_write_cr3(nh_part *p, chip *c, int n, uint32_t value) {
    usart *u = &c->comms.usart[n];
    if (value & CR3_REFUSED)
        refuse(p, "smart cards, IrDA, waking up or DDRE of a serial port (USART_CR3)");
    if ((value & OVRDIS) && (u->cr1 & FIFOEN))
        refuse(p, "OVRDIS of a serial port together with FIFOEN");
    u->cr3 = usart_fixed(p, u, n, "CR3", u->cr3, value, CR3_FIXED) & ~CR3_REFUSED;
    u->cts = pad_seen(c, usart_blocks[n], SIG_CTS);
}

static void usart_write_tdr(nh_part *p, chip *c, int n, uint32_t value) {
    usart *u = &c->comms.usart[n];
    if (!transmits(u)) {
        nh_fault(p, "%s_TDR is written while the transmitter is off (UE, TE)", USART_NAME);
        return;
    }
    uint32_t room = u->cr1 & FIFOEN ? USART_FIFO : 1;
    if (u->tx_count == room) {
        nh_fault(p, "%s_TDR is written while TXE/TXFNF = 0: a character is lost (RM 40.8.13)", USART_NAME);
        u->tx_count--;
    }
    u->tx[u->tx_count++] = value & 0x1ff;
    u->flags &= ~TC;
}

static void usart_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    usart *u = &c->comms.usart[n];
    uint32_t at = reg & 3, low = value << 8 * at;
    switch (reg & ~3u) {
    case USART_CR1:
        usart_write_cr1(p, c, n, merged(u->cr1, value, at, bytes));
        break;
    case USART_CR2:
        value = merged(u->cr2, value, at, bytes);
        if (value & CR2_REFUSED || (n == LPUART && value & RTOEN))
            refuse(p, "LIN, a clock, measuring the baud rate or a time limit of LPUART (USART_CR2)");
        if (value & STOP_HALF)
            refuse(p, "half a stop bit, which is for smart cards (STOP in USART_CR2)");
        if ((value & MSBFIRST) && (u->cr1 & PCE))
            refuse(p, "MSBFIRST of a serial port together with parity");
        u->cr2 = usart_fixed(p, u, n, "CR2", u->cr2, value, CR2_FIXED | (u->cr1 & RE ? 0xff000000u : 0)) &
                 ~(CR2_REFUSED | STOP_HALF);
        break;
    case USART_CR3:
        usart_write_cr3(p, c, n, merged(u->cr3, value, at, bytes));
        break;
    case USART_BRR:
        value = merged(u->brr, value, at, bytes) & (n == LPUART ? 0xfffff : 0xffff);
        u->brr = usart_fixed(p, u, n, "BRR", u->brr, value, ~0u);
        break;
    case USART_RTOR:
        u->rtor = merged(u->rtor, value, at, bytes);
        break;
    case USART_RQR:
        if (low & ~(SBKRQ | RXFRQ | TXFRQ))
            refuse(p, "MMRQ or ABRRQ in USART_RQR");
        if ((low & SBKRQ) && transmits(u))
            u->breaks = true;
        if (low & RXFRQ)
            u->rx_count = 0;
        if (low & TXFRQ)
            u->tx_count = 0;
        break;
    case USART_ICR:
        u->flags &= ~(low & (PE | FE | NE | ORE | IDLE | TC | CTSIF | RTOF | CMF));
        break;
    case USART_TDR:
        usart_write_tdr(p, c, n, value);
        break;
    case USART_PRESC:
        value = merged(u->presc, value, at, bytes) & 15;
        u->presc = (uint8_t)usart_fixed(p, u, n, "PRESC", u->presc, value, ~0u);
        break;
    case USART_GTPR:
        if (value)
            refuse(p, "USART_GTPR, which is for smart cards and IrDA");
        break;
    default:
        no_register(p, USART_NAME, reg);
        return;
    }
    u->bit_fs = usart_bit(c, n);
    usart_send_look(p, c, n);
    usart_receive_plan(c, n);
    pad_out(p, c, usart_blocks[n], SIG_TX);
    pad_out(p, c, usart_blocks[n], SIG_RX);
    pad_out(p, c, usart_blocks[n], SIG_RTS);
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
