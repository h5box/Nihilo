/* uart.c - both UARTs, asynchronous (TRM chapter 26).
 *
 * The transmitter has an alarm for each change of its level and for the end of a frame. The
 * receiver puts a frame together from the times at which its line has changed and has one alarm,
 * in the middle of the stop bit or when the line has been quiet for long enough. */

/* Offsets / 4 */
enum {
    UART_FIFO,
    UART_RAW,
    UART_ST,
    UART_ENA,
    UART_CLR,
    UART_CLKDIV,
    UART_STATUS = 0x1c / 4,
    UART_CONF0,
    UART_CONF1,
    UART_IDLE = 0x48 / 4,
    UART_MEM = 0x60 / 4,
    UART_FSM = 0x6c / 4,
    UART_CLK = 0x78 / 4,
    UART_ID = 0x80 / 4,
};
/* Interrupts */
#define RXFIFO_FULL BIT(0)
#define TXFIFO_EMPTY BIT(1)
#define PARITY_ERR BIT(2)
#define FRM_ERR BIT(3)
#define RXFIFO_OVF BIT(4)
#define BRK_DET BIT(7)
#define RXFIFO_TOUT BIT(8)
#define TX_DONE BIT(14)
#define UART_INTS (RXFIFO_FULL | TXFIFO_EMPTY | PARITY_ERR | FRM_ERR | RXFIFO_OVF | BRK_DET | RXFIFO_TOUT | TX_DONE)
/* UART_CONF0 */
#define PARITY_ODD BIT(0)
#define PARITY_EN BIT(1)
#define RXFIFO_RST BIT(17)
#define TXFIFO_RST BIT(18)
#define RXD_INV BIT(19)
#define TXD_INV BIT(22)
#define CONF0_CLK_EN BIT(25)
#define ERR_WR_MASK BIT(26)
#define MEM_CLK_EN BIT(28)
#define CONF0_FORMAT (0x3f | RXD_INV | TXD_INV) /* what waits for REG_UPDATE */
#define CONF0_CAN (CONF0_FORMAT | RXFIFO_RST | TXFIFO_RST | CONF0_CLK_EN | ERR_WR_MASK | MEM_CLK_EN)
#define RX_TOUT_EN BIT(21)
/* UART_CLK_CONF */
#define SCLK_EN BIT(22)
#define RST_CORE BIT(23)
#define TX_SCLK_EN BIT(24)
#define RX_SCLK_EN BIT(25)
/* UART_ID */
#define UPDATE_CTRL BIT(30)
#define REG_UPDATE BIT(31)

static const reg uart_regs[] = {
    {UART_STATUS, 1, SHOWN, 0, 0, "UART_STATUS_REG"},
    {UART_FIFO, 1, SHOWN, 0, 0xff, "UART_FIFO_REG"},
    {UART_RAW, 1, PLAIN, TXFIFO_EMPTY, 0, "UART_INT_RAW_REG"},
    {UART_ST, 1, SHOWN, 0, 0, "UART_INT_ST_REG"},
    {UART_ENA, 1, PLAIN, 0, UART_INTS, "UART_INT_ENA_REG"},
    {UART_CLR, 1, ACTS, 0, ~0u, "UART_INT_CLR_REG"},
    {UART_CLKDIV, 1, PLAIN, 0x2b6, 0xf00fff, "UART_CLKDIV_REG"},
    {UART_CONF0, 1, PLAIN, 0x1000001c, CONF0_CAN, "UART_CONF0_REG"},
    {UART_CONF1, 1, PLAIN, 0xc060, 0x3ffff | RX_TOUT_EN, "UART_CONF1_REG"},
    {UART_IDLE, 1, PLAIN, 0x40100, 0x3ff << 10, "UART_IDLE_CONF_REG"},
    {UART_MEM, 1, PLAIN, 0xa0012, 0x3ff << 16, "UART_MEM_CONF_REG"},
    {UART_FSM, 1, SHOWN, 0, 0, "UART_FSM_STATUS_REG"},
    {UART_CLK, 1, PLAIN, 0x3701000, 0xff << 12 | 15 << 20 | TX_SCLK_EN | RX_SCLK_EN, "UART_CLK_CONF_REG"},
    {UART_ID, 1, PLAIN, 0x40000500, ~0u, "UART_ID_REG"},
};

static bool bit_of(const uart *u, uint32_t at, uint32_t mask) {
    return u->r[at] & mask;
}

static nh_time bits_time(const uart *u, uint32_t halves) {
    return halves * u->bit_fs / 2000;
}

static uint32_t data_bits(const uart *u) {
    return 5 + (u->conf0 >> 2 & 3);
}

/* A frame without its stop bits */
static uint32_t frame_bits(const uart *u) {
    return 1 + data_bits(u) + (u->conf0 & PARITY_EN ? 1 : 0);
}

/* TRM 26.4.7: odd parity means an odd number of ones, the parity bit among them. */
static uint32_t parity_of(const uart *u, uint32_t byte) {
    return (uint32_t)__builtin_parity(byte) ^ (u->conf0 & PARITY_ODD);
}

static output uart_output(const chip *c, int n) {
    const uart *u = &c->uarts[n];
    return (output){true, true, (u->sending ? u->high : true) != ((u->conf0 & TXD_INV) != 0)};
}

/* The fill of the FIFOs raises its interrupts again as long as it lasts. */
static void uart_irqs(chip *c, int n) {
    uart *u = &c->uarts[n];
    if (u->rx_count > (u->r[UART_CONF1] & 0x1ff))
        u->r[UART_RAW] |= RXFIFO_FULL;
    if (u->tx_count < (u->r[UART_CONF1] >> 9 & 0x1ff))
        u->r[UART_RAW] |= TXFIFO_EMPTY;
    source(c, SOURCE_UART0 + n, u->r[UART_RAW] & u->r[UART_ENA]);
}

/* ---------------------------------------------------------------- sending */

static bool uart_sends(const uart *u) {
    return u->bit_fs && bit_of(u, UART_CLK, TX_SCLK_EN) && !bit_of(u, UART_CLK, RST_CORE);
}

static void send_level(nh_part *p, chip *c, int n, bool high) {
    if (high == c->uarts[n].high)
        return;
    c->uarts[n].high = high;
    signal_changed(p, c, n ? SIGNAL_U1TXD : SIGNAL_U0TXD);
}

/* Begins the next frame if there is something to send and the last one is over. */
static void send_next(chip *c, int n) {
    uart *u = &c->uarts[n];
    if (u->sending || !u->tx_count || !uart_sends(u))
        return;
    if (c->now < u->sent_until) { /* UART_TX_IDLE_NUM bits between frames */
        wait_for(c, WAIT_SEND + n, u->sent_until);
        return;
    }
    uint32_t byte = u->tx[u->tx_first] & (BIT(data_bits(u)) - 1), stop = u->conf0 >> 4 & 3;
    u->tx_first = (u->tx_first + 1) % FIFO_BYTES;
    u->tx_count--;
    uint32_t bits = frame_bits(u);
    u->frame = byte << 1 | ~0u << bits;
    if (u->conf0 & PARITY_EN)
        u->frame |= parity_of(u, byte) << (bits - 1);
    u->halves = 2 * bits + (stop ? stop + 1 : 2);
    u->sent_from = c->now;
    u->sending = true;
    wait_for(c, WAIT_SEND + n, c->now);
}

/* A frame begins, changes its level or ends, or the gap after it does. */
static void send_due(nh_part *p, chip *c, int n) {
    uart *u = &c->uarts[n];
    if (u->sending) {
        nh_time gone = c->now - u->sent_from, length = bits_time(u, u->halves);
        if (gone >= length) {
            u->sending = false;
            u->sent_until = c->now + bits_time(u, 2 * (u->r[UART_IDLE] >> 10 & 0x3ff));
            if (!u->tx_count)
                u->r[UART_RAW] |= TX_DONE;
        } else {
            uint32_t bit = 0, bits = (u->halves + 1) / 2;
            while (bits_time(u, 2 * (bit + 1)) <= gone)
                bit++;
            bool high = u->frame >> bit & 1;
            while (bit < bits && (u->frame >> bit & 1) == high)
                bit++;
            nh_time change = bits_time(u, 2 * bit);
            send_level(p, c, n, high);
            wait_for(c, WAIT_SEND + n, u->sent_from + (change < length ? change : length));
        }
    }
    send_next(c, n);
    uart_irqs(c, n);
}

/* -------------------------------------------------------------- receiving */

static bool uart_receives(const uart *u) {
    return u->bit_fs && bit_of(u, UART_CLK, RX_SCLK_EN) && !bit_of(u, UART_CLK, RST_CORE);
}

/* The line has had its present level since the last change. Takes over all bits whose middle
 * lies before now. The manual does not say when a bit is sampled; the middle is usual. */
static void take_bits(chip *c, uart *u) {
    while (u->taken <= frame_bits(u) && c->now >= u->start + bits_time(u, 2 * u->taken + 1))
        u->got |= (uint32_t)u->line << u->taken++;
}

static void receive_plan(chip *c, int n) {
    uart *u = &c->uarts[n];
    nh_time when = NEVER;
    if (u->receiving)
        when = u->start + bits_time(u, 2 * frame_bits(u) + 1);
    else if (u->may_tell && u->rx_count && bit_of(u, UART_CONF1, RX_TOUT_EN) && uart_receives(u))
        when = u->quiet + bits_time(u, 2 * (u->r[UART_MEM] >> 16 & 0x3ff));
    wait_for(c, WAIT_RECEIVE + n, when);
}

static void uart_line(nh_part *p, chip *c, int n, bool high) {
    (void)p;
    uart *u = &c->uarts[n];
    high = high != ((u->conf0 & RXD_INV) != 0);
    if (high == u->line)
        return;
    if (uart_receives(u) && u->receiving) {
        take_bits(c, u);
        /* A start bit that does not reach its middle was none. */
        if (high && !u->taken)
            u->receiving = false;
    } else if (uart_receives(u) && !high) {
        u->receiving = true;
        u->got = u->taken = 0;
        u->start = c->now;
    }
    u->line = high;
    receive_plan(c, n);
}

/* A whole frame has been seen, up to the middle of its first stop bit. */
static void frame_received(uart *u) {
    uint32_t bits = frame_bits(u), byte = u->got >> 1 & (BIT(data_bits(u)) - 1), errors = 0;
    u->receiving = false;
    if (!(u->got >> bits & 1))
        errors |= u->got ? FRM_ERR : FRM_ERR | BRK_DET;
    else if ((u->conf0 & PARITY_EN) && (u->got >> (bits - 1) & 1) != parity_of(u, byte))
        errors |= PARITY_ERR;
    u->r[UART_RAW] |= errors;
    if (errors && bit_of(u, UART_CONF0, ERR_WR_MASK))
        return;
    if (bit_of(u, UART_CONF0, RXFIFO_RST))
        return;
    if (u->rx_count == FIFO_BYTES) {
        u->r[UART_RAW] |= RXFIFO_OVF;
        return;
    }
    u->rx[(u->rx_first + u->rx_count++) % FIFO_BYTES] = (uint8_t)byte;
    u->may_tell = true;
}

static void receive_due(chip *c, int n) {
    uart *u = &c->uarts[n];
    if (u->receiving) {
        take_bits(c, u);
        frame_received(u);
        u->quiet = c->now + bits_time(u, 1);
    } else {
        u->may_tell = false;
        u->r[UART_RAW] |= RXFIFO_TOUT;
    }
    receive_plan(c, n);
    uart_irqs(c, n);
}

/* -------------------------------------------------------------- registers */

/* The length of a bit has to be found out again. TRM 26.4.3 */
static void uart_clock(nh_part *p, chip *c, int n) {
    uart *u = &c->uarts[n];
    uint32_t conf = u->r[UART_CLK], from = conf >> 20 & 3;
    uint64_t sixteenths = (uint64_t)(u->clkdiv & 0xfff) << 4 | u->clkdiv >> 20;
    nh_time tick = from == 1 ? apb_period(c) : XTAL_PS;
    if (from == 2)
        refuse(p, "a UART with RC_FAST_CLK (UART_SCLK_SEL = 2)");
    uint64_t bit = conf & SCLK_EN && from ? tick * 1000 / 16 * ((conf >> 12 & 0xff) + 1) * sixteenths : 0;
    if (bit != u->bit_fs && u->sending)
        nh_fault(p, "the clock of UART%d changes while it is sending, which spoils the byte", n);
    u->bit_fs = bit;
    if (!bit && u->sending) {
        u->sending = false;
        wait_for(c, WAIT_SEND + n, NEVER);
    }
    receive_plan(c, n);
}

static void uart_init(chip *c, int n) {
    uart *u = &c->uarts[n];
    u->clkdiv = u->r[UART_CLKDIV];
    u->conf0 = u->r[UART_CONF0];
    u->line = true;
    u->high = true;
}

/* The line may be low already. */
static void uart_start(nh_part *p, chip *c, int n) {
    uart_clock(p, c, n);
    signal_changed(p, c, n ? SIGNAL_U1TXD : SIGNAL_U0TXD);
    uart_line(p, c, n, input_level(c, &listeners[n]));
    uart_irqs(c, n);
}

static uint32_t uart_reads(nh_part *p, chip *c, int n, uint32_t at) {
    uart *u = &c->uarts[n];
    bool rxd = u->line != ((u->conf0 & RXD_INV) != 0);
    switch (at) {
    case UART_STATUS:
        return 0x60004000 | u->rx_count | (uint32_t)rxd << 15 | (uint32_t)u->tx_count << 16 |
               (uint32_t)uart_output(c, n).high << 31;
    case UART_ST:
        return u->r[UART_RAW] & u->r[UART_ENA];
    case UART_FSM: /* only that 0 means idle is known */
        return (uint32_t)u->receiving | (uint32_t)u->sending << 4;
    }
    if (!u->rx_count) {
        nh_fault(p, "the receive FIFO of UART%d is read while it is empty", n);
        return 0;
    }
    uint32_t byte = u->rx[u->rx_first];
    u->rx_first = (u->rx_first + 1) % FIFO_BYTES;
    u->rx_count--;
    uart_irqs(c, n);
    return byte;
}

static void uart_puts(nh_part *p, chip *c, int n, uint32_t byte) {
    uart *u = &c->uarts[n];
    if (u->tx_count == FIFO_BYTES) {
        nh_fault(p, "a byte for UART%d is lost, its FIFO is full", n);
        return;
    }
    if (bit_of(u, UART_CONF0, TXFIFO_RST))
        return;
    u->tx[(u->tx_first + u->tx_count++) % FIFO_BYTES] = (uint8_t)byte;
    send_next(c, n);
}

/* TRM 26.5.1.1 */
static void uart_update(nh_part *p, chip *c, int n, uint32_t value) {
    uart *u = &c->uarts[n];
    if (!(value & REG_UPDATE))
        return;
    u->r[UART_ID] &= ~REG_UPDATE;
    if (value & UPDATE_CTRL) {
        nh_fault(p, "UART_UPDATE_CTRL has to be 0 when UART_REG_UPDATE is written (TRM 26.5.1.1)");
        return;
    }
    if (u->sending && ((u->conf0 ^ u->r[UART_CONF0]) & CONF0_FORMAT))
        nh_fault(p, "the format of UART%d changes while it is sending, which spoils the byte", n);
    u->conf0 = u->r[UART_CONF0];
    u->clkdiv = u->r[UART_CLKDIV];
    uart_start(p, c, n);
}

static void uart_wrote(nh_part *p, chip *c, int n, uint32_t at, uint32_t value) {
    uart *u = &c->uarts[n];
    switch (at) {
    case UART_FIFO:
        uart_puts(p, c, n, value);
        break;
    case UART_CLR:
        u->r[UART_RAW] &= ~value;
        break;
    case UART_CONF0:
        if (value & RXFIFO_RST)
            u->rx_first = u->rx_count = 0;
        if (value & TXFIFO_RST)
            u->tx_first = u->tx_count = 0;
        break;
    case UART_CLK:
        if (value & RST_CORE) {
            u->sending = u->receiving = u->may_tell = false;
            u->high = true;
            wait_for(c, WAIT_SEND + n, NEVER);
        }
        uart_start(p, c, n);
        send_next(c, n);
        break;
    case UART_ID:
        uart_update(p, c, n, value);
        send_next(c, n);
        break;
    }
    receive_plan(c, n);
    uart_irqs(c, n);
}
