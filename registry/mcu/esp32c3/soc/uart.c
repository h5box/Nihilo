/* uart.c - both UARTs, asynchronous (TRM chapter 26).
 *
 * A character is a message. So the receiver learns of it when its stop bit is over, half a bit later than from
 * samples in the middle; a time-out comes later by the length of a character, for one may be under way; and the
 * receiver never shows that it is busy. Of 1.5 stop bits the half belongs to the gap behind the frame. Lines that rest
 * at low are refused. */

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
    UART_FLOW = 0x34 / 4,
    UART_SLEEP = 0x38 / 4,
    UART_IDLE = 0x48 / 4,
    UART_RS485,
    UART_AT_CMD,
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
/* A line that wakes the chip. It never comes: the only sleep that is modelled has no UART among its wakers. */
#define WAKEUP BIT(19)
#define UART_INTS                                                                                                      \
    (WAKEUP | RXFIFO_FULL | TXFIFO_EMPTY | PARITY_ERR | FRM_ERR | RXFIFO_OVF | BRK_DET | RXFIFO_TOUT | TX_DONE)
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
    {UART_FLOW, 1, PLAIN, 0, 0, "UART_FLOW_CONF_REG"},
    {UART_SLEEP, 1, PLAIN, 0xf0, 0x3ff, "UART_SLEEP_CONF_REG"},
    {UART_RS485, 1, PLAIN, 0, 0, "UART_RS485_CONF_REG"},
    /* A character that raises an interrupt when it comes several times: the interrupt is refused. */
    {UART_AT_CMD, 2, PLAIN, 0x901, 0xffff, "UART_AT_CMD_PRECNT_REG and ..._POSTCNT_REG"},
    {UART_AT_CMD + 2, 1, PLAIN, 0xb, 0xffff, "UART_AT_CMD_GAPTOUT_REG"},
    {UART_AT_CMD + 3, 1, PLAIN, 0x32b, 0xffff, "UART_AT_CMD_CHAR_REG"},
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

/* What a message carries: the parity bit is the highest */
static uint32_t word_bits(const uart *u) {
    return data_bits(u) + (u->conf0 & PARITY_EN ? 1 : 0);
}
/* TRM register 26.6: 1, 1.5 or 2 */
static uint32_t half_stops(const uart *u) {
    uint32_t stop = u->conf0 >> 4 & 3;
    return stop ? stop + 1 : 2;
}
static nh_msg uart_word(const uart *u, uint32_t word) {
    return nh_spi_word(word, (int)word_bits(u), (uint32_t)((u->bit_fs + 500) / 1000),
                       half_stops(u) == 4 ? NH_STOP2 : 0);
}

/* TRM 26.4.7: odd parity means an odd number of ones, the parity bit among them. */
static uint32_t parity_of(const uart *u, uint32_t byte) {
    return (uint32_t)__builtin_parity(byte) ^ (u->conf0 & PARITY_ODD);
}

/* The level at rest; the runtime makes the others. */
static output uart_output(const chip *c, int n) {
    (void)c, (void)n;
    return (output){true, true, true};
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

/* The pad that puts out what is sent, the first if there are several, or NO_PAD */
static int tx_pad(const chip *c, int n) {
    for (int pad = 0; pad < PADS; pad++) {
        bool direct = pad == 21 && !n && function_of(c, pad) == 0;
        uint32_t signal = c->gpio[GPIO_OUT_SEL + pad] & 0xff;
        if (BONDED & BIT(pad) &&
            (direct || (pad_in_matrix(c, pad) && signal == (n ? (uint32_t)SIGNAL_U1TXD : (uint32_t)SIGNAL_U0TXD))))
            return pad;
    }
    return NO_PAD;
}
static int rx_pad(const chip *c, int n) {
    bool level;
    int pad = input_pad(c, &listeners[n], &level);
    return pad != NO_PAD && BONDED & BIT(pad) && c->mux[MUX_PAD + pad] & FUN_IE ? pad : NO_PAD;
}
static bool uart_receives(const uart *u) {
    return u->bit_fs && bit_of(u, UART_CLK, RX_SCLK_EN) && !bit_of(u, UART_CLK, RST_CORE);
}

/* What is under way goes on without anybody hearing it. */
static void uart_cut(nh_part *p, chip *c, int n) {
    static const int none[4] = {NH_NOWHERE, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE};
    uart *u = &c->uarts[n];
    if (u->kind)
        nh_attach(p, UART_PORT + n, NH_NO_PORT, none);
    u->kind = NH_NO_PORT;
    u->listens = (nh_msg){0};
    if (u->on_wire)
        wait_for(c, WAIT_SEND + n, u->ends > c->now ? u->ends : c->now);
    u->on_wire = false;
}

/* Tells the runtime the pads and what the receiver is set to. A pad for both is one wire; so is one that is left alone
 * when the program takes the other away, as it does to turn a line round. */
static void uart_wire(nh_part *p, chip *c, int n) {
    uart *u = &c->uarts[n];
    int tx = tx_pad(c, n), rx = rx_pad(c, n), alone = tx == NO_PAD ? rx : rx == NO_PAD ? tx : tx == rx ? tx : NO_PAD;
    nh_wire kind = tx == NO_PAD && rx == NO_PAD ? NH_NO_PORT : alone != NO_PAD ? NH_HALF : NH_UART;
    int first = alone != NO_PAD ? alone : tx, second = alone != NO_PAD ? NO_PAD : rx;
    bool drives = tx != NO_PAD && c->drive[tx] != NH_Z;
    if (kind != u->kind || (kind && (first != u->pads[0] || second != u->pads[1])) || (u->on_wire && !drives)) {
        uart_cut(p, c, n);
        if (kind) {
            const int pins[4] = {pin_of_pad[first], second == NO_PAD ? NH_NOWHERE : pin_of_pad[second], NH_NOWHERE,
                                 NH_NOWHERE};
            nh_attach(p, UART_PORT + n, kind, pins);
            nh_listen(p, UART_PORT + n, NULL);
        }
        u->kind = kind;
        u->pads[0] = (uint8_t)first, u->pads[1] = (uint8_t)second;
    }
    if (!kind)
        return;
    nh_msg as = rx != NO_PAD && uart_receives(u) && !c->dozes ? uart_word(u, 0) : (nh_msg){0};
    if (as.bit_ps) /* examples/truth/fifth: a start bit that is already there counts from here */
        as.flags |= NH_FROM_LOW;
    if (as.bit_ps == u->listens.bit_ps && as.bits == u->listens.bits && as.flags == u->listens.flags)
        return;
    u->listens = as;
    nh_listen(p, UART_PORT + n, as.bit_ps ? &as : NULL);
}
static void uarts_wire(nh_part *p, chip *c) {
    uart_wire(p, c, 0);
    uart_wire(p, c, 1);
}

/* Begins the next frame if there is something to send and the last one is over. */
static void send_next(nh_part *p, chip *c, int n) {
    uart *u = &c->uarts[n];
    if (u->sending || !u->tx_count || !uart_sends(u))
        return;
    if (c->now < u->sent_until) { /* UART_TX_IDLE_NUM bits between frames */
        wait_for(c, WAIT_SEND + n, u->sent_until);
        return;
    }
    uint32_t word = u->tx[u->tx_first] & (BIT(data_bits(u)) - 1);
    if (u->conf0 & PARITY_EN)
        word |= parity_of(u, word) << data_bits(u);
    u->tx_first = (u->tx_first + 1) % FIFO_BYTES;
    u->tx_count--;
    u->sending = true;
    u->ends = c->now + bits_time(u, 2 * (1 + word_bits(u)) + (half_stops(u) & ~1u));
    int pad = tx_pad(c, n);
    u->on_wire = pad != NO_PAD && c->drive[pad] != NH_Z && u->kind;
    nh_msg m = uart_word(u, word);
    if (u->on_wire)
        nh_send(p, UART_PORT + n, &m); /* and uart_sent() */
    wait_for(c, WAIT_SEND + n, u->on_wire ? NEVER : u->ends);
}

/* A frame ends, or the gap after it does. */
static void send_due(nh_part *p, chip *c, int n) {
    uart *u = &c->uarts[n];
    if (u->sending) {
        u->sending = u->on_wire = false;
        u->sent_until = c->now + bits_time(u, 2 * (u->r[UART_IDLE] >> 10 & 0x3ff) + (half_stops(u) & 1));
        if (!u->tx_count)
            u->r[UART_RAW] |= TX_DONE;
    }
    send_next(p, c, n);
    uart_irqs(c, n);
}

/* -------------------------------------------------------------- receiving */

/* From the end of a character on. A real chip of revision 0.4 told of a single one half a bit earlier than
 * its threshold says, at every rate (examples/truth/records/fourth-revision-0.4.txt). */
static nh_time silence(const uart *u) {
    nh_time wanted = bits_time(u, 2 * (u->r[UART_MEM] >> 16 & 0x3ff)), early = bits_time(u, 1);
    return wanted > early ? wanted - early : 0;
}
static nh_time frame_time(const uart *u) {
    return bits_time(u, 2 * (1 + word_bits(u)) + (half_stops(u) & ~1u));
}
static bool awaits_silence(const uart *u) {
    return u->may_tell && u->rx_count && bit_of(u, UART_CONF1, RX_TOUT_EN) && uart_receives(u);
}

static void receive_plan(chip *c, int n) {
    const uart *u = &c->uarts[n];
    wait_for(c, WAIT_RECEIVE + n, awaits_silence(u) ? u->quiet + silence(u) : NEVER);
}

static void receive_due(chip *c, int n) {
    uart *u = &c->uarts[n];
    u->may_tell = false;
    u->r[UART_RAW] |= RXFIFO_TOUT;
    uart_irqs(c, n);
}

static void uart_line(nh_part *p, chip *c, int n, bool high) {
    (void)p;
    c->uarts[n].line = high;
}

static void take_character(uart *u, const nh_msg *m) {
    uint32_t word = nh_value(m), byte = word & (BIT(data_bits(u)) - 1), errors = 0;
    if (m->flags & NH_BAD)
        errors |= m->flags & NH_BREAK ? FRM_ERR | BRK_DET : FRM_ERR;
    else if ((u->conf0 & PARITY_EN) && (word >> data_bits(u) & 1) != parity_of(u, byte))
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

static void uart_heard(chip *c, int n, const nh_msg *m) {
    uart *u = &c->uarts[n];
    if (!uart_receives(u) || c->dozes)
        return;
    /* The line was quiet for long enough before this one began. */
    if (awaits_silence(u) && c->now >= u->quiet + silence(u) + frame_time(u))
        u->r[UART_RAW] |= RXFIFO_TOUT;
    take_character(u, m);
    u->quiet = c->now;
    receive_plan(c, n);
    uart_irqs(c, n);
}

/* On one wire the receiver hears its own transmitter, if the program lets it. */
static void uart_sent(nh_part *p, chip *c, int n, const nh_msg *m) {
    const uart *u = &c->uarts[n];
    if (!u->on_wire)
        return;
    if (u->kind == NH_HALF && rx_pad(c, n) != NO_PAD)
        uart_heard(c, n, m);
    send_due(p, c, n);
}

/* -------------------------------------------------------------- registers */

/* What is being sent breaks off. */
static void uart_quiet(nh_part *p, chip *c, int n) {
    uart *u = &c->uarts[n];
    if (u->on_wire)
        uart_cut(p, c, n);
    u->sending = u->on_wire = u->may_tell = false;
    wait_for(c, WAIT_SEND + n, NEVER);
}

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
    if (!bit && u->sending)
        uart_quiet(p, c, n);
    receive_plan(c, n);
    uart_wire(p, c, n);
}

static void uart_init(chip *c, int n) {
    uart *u = &c->uarts[n];
    u->clkdiv = u->r[UART_CLKDIV];
    u->conf0 = u->r[UART_CONF0];
    u->line = true;
}

/* The line may be low already. */
static void uart_start(nh_part *p, chip *c, int n) {
    uart_clock(p, c, n);
    uart_line(p, c, n, input_level(c, &listeners[n]));
    uart_irqs(c, n);
}

static uint32_t uart_reads(nh_part *p, chip *c, int n, uint32_t at) {
    uart *u = &c->uarts[n];
    switch (at) {
    case UART_STATUS:
        return 0x60004000 | u->rx_count | (uint32_t)u->line << 15 | (uint32_t)u->tx_count << 16 |
               (uint32_t)uart_output(c, n).high << 31;
    case UART_ST:
        return u->r[UART_RAW] & u->r[UART_ENA];
    case UART_FSM: /* only that 0 means idle is known */
        return (uint32_t)u->sending << 4;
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
    send_next(p, c, n);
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
    if (u->r[UART_CONF0] & (RXD_INV | TXD_INV))
        refuse(p, "a serial line that rests at low (UART_RXD_INV, UART_TXD_INV)");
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
        if (value & RST_CORE)
            uart_quiet(p, c, n);
        uart_start(p, c, n);
        send_next(p, c, n);
        break;
    case UART_ID:
        uart_update(p, c, n, value);
        send_next(p, c, n);
        break;
    }
    receive_plan(c, n);
    uart_irqs(c, n);
}
