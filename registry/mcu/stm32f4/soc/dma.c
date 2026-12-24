/* dma.c - the DMA controllers (RM chapter 10), two with eight streams each. Streams count from 0 through both.
 *
 * A request is either a level, which the peripheral takes back once its data register has been used, or
 * something that has happened and is remembered until it is served.
 *
 * A stream has two sides with a FIFO between them. The peripheral's side moves an item when it is asked
 * for one, and counts in NDTR; the memory's side fills or empties the FIFO right after that, in no time
 * of its own. In direct mode the FIFO holds a single item. */

/* Tables 43 and 44: what a stream hears on each of its channels. Up to three share a line. */
enum { ROUTES = 8, SHARED = 3 };
#define OTHER                                                                                                          \
    { REQ_OTHER }
#define USART_TX(n)                                                                                                    \
    { REQ_USART1_TX + (n) - 1 }
#define USART_RX(n)                                                                                                    \
    { REQ_USART1_RX + (n) - 1 }
#define SPI_TX(n)                                                                                                      \
    { REQ_SPI1_TX + (n) - 1 }
#define SPI_RX(n)                                                                                                      \
    { REQ_SPI1_RX + (n) - 1 }
#define I2C_TX(n)                                                                                                      \
    { REQ_I2C1_TX + (n) - 1 }
#define I2C_RX(n)                                                                                                      \
    { REQ_I2C1_RX + (n) - 1 }
#define ONE(request)                                                                                                   \
    { REQ_##request }
#define TWO(a, b)                                                                                                      \
    { REQ_##a, REQ_##b }
#define THREE(a, b, c)                                                                                                 \
    { REQ_##a, REQ_##b, REQ_##c }
static const uint8_t routes[2 * STREAMS][ROUTES][SHARED] = {
    /* DMA1. OTHER are the second halves of I2S2 and I2S3, and the DAC. */
    {SPI_RX(3), I2C_RX(1), ONE(TIM4_CH1), OTHER, USART_RX(5), [6] = TWO(TIM5_CH3, TIM5_UP)},
    {[3] = TWO(TIM2_UP, TIM2_CH3), USART_RX(3), [6] = TWO(TIM5_CH4, TIM5_TRIG), ONE(TIM6_UP)},
    {SPI_RX(3), ONE(TIM7_UP), OTHER, I2C_RX(3), USART_RX(4), TWO(TIM3_CH4, TIM3_UP), ONE(TIM5_CH1), I2C_RX(2)},
    {SPI_RX(2), [2] = ONE(TIM4_CH2), OTHER, USART_TX(3), [6] = TWO(TIM5_CH4, TIM5_TRIG), I2C_RX(2)},
    {SPI_TX(2), ONE(TIM7_UP), OTHER, I2C_TX(3), USART_TX(4), TWO(TIM3_CH1, TIM3_TRIG), ONE(TIM5_CH2), USART_TX(3)},
    {SPI_TX(3), I2C_RX(1), OTHER, ONE(TIM2_CH1), USART_RX(2), ONE(TIM3_CH2), [7] = OTHER},
    {[1] = I2C_TX(1), ONE(TIM4_UP), TWO(TIM2_CH2, TIM2_CH4), USART_TX(2), [6] = ONE(TIM5_UP), OTHER},
    {SPI_TX(3), I2C_TX(1), ONE(TIM4_CH3), TWO(TIM2_UP, TIM2_CH4), USART_TX(5), ONE(TIM3_CH3), [7] = I2C_TX(2)},
    /* DMA2. OTHER is SDIO; the camera and the cipher are not on this chip. */
    {ONE(ADC1), [2] = ONE(ADC3), SPI_RX(1), [6] = ONE(TIM1_TRIG)},
    {[2] = ONE(ADC3), [5] = USART_RX(6), ONE(TIM1_CH1), ONE(TIM8_UP)},
    {THREE(TIM8_CH1, TIM8_CH2, TIM8_CH3), ONE(ADC2), [3] = SPI_RX(1), USART_RX(1), USART_RX(6), ONE(TIM1_CH2),
     ONE(TIM8_CH1)},
    {[1] = ONE(ADC2), [3] = SPI_TX(1), OTHER, [6] = ONE(TIM1_CH1), ONE(TIM8_CH2)},
    {ONE(ADC1), [6] = THREE(TIM1_CH4, TIM1_TRIG, TIM1_COM), ONE(TIM8_CH3)},
    {[3] = SPI_TX(1), USART_RX(1), [6] = ONE(TIM1_UP)},
    {THREE(TIM1_CH1, TIM1_CH2, TIM1_CH3), [4] = OTHER, USART_TX(6), ONE(TIM1_CH3)},
    {[4] = USART_TX(1), USART_TX(6), [7] = THREE(TIM8_CH4, TIM8_TRIG, TIM8_COM)},
};

enum { DMA_LISR = 0x00, DMA_HISR = 0x04, DMA_LIFCR = 0x08, DMA_HIFCR = 0x0c, DMA_STREAM_0 = 0x10, DMA_STRIDE = 0x18 };
enum { DMA_CR = 0x00, DMA_NDTR = 0x04, DMA_PAR = 0x08, DMA_M0AR = 0x0c, DMA_M1AR = 0x10, DMA_FCR = 0x14 };
/* CR; the enables of the interrupts are the bits of the flags below, one place lower. */
#define DMA_EN BIT(0)
#define DMA_ENABLES (15u << 1)
#define DMA_PFCTRL BIT(5)
#define DMA_CIRC BIT(8)
#define DMA_PINC BIT(9)
#define DMA_MINC BIT(10)
#define DMA_PINCOS BIT(15)
#define DMA_DBM BIT(18)
#define DMA_CT BIT(19)
enum { FROM_PERIPHERAL, TO_PERIPHERAL, FROM_MEMORY };
/* FCR */
#define DMA_DMDIS BIT(2)
#define DMA_FEIE BIT(7)
/* LISR and HISR, for each stream */
#define FEIF BIT(0)
#define DMEIF BIT(2)
#define TEIF BIT(3)
#define HTIF BIT(4)
#define TCIF BIT(5)

/* Cycles of HCLK between two items of a controller. The manual gives no number; this is an estimate: one for the
 * arbitration, then a read and a write of two cycles each. */
enum { TRANSFER = 5 };

static int direction(const stream *s) {
    return s->cr >> 6 & 3;
}
static bool through_fifo(const stream *s) {
    return s->fcr & DMA_DMDIS;
}
static uint32_t peripheral_width(const stream *s) {
    return 1u << (s->cr >> 11 & 3);
}
/* 10.3.12: in direct mode MSIZE does not matter. */
static uint32_t memory_width(const stream *s) {
    return through_fifo(s) ? 1u << (s->cr >> 13 & 3) : peripheral_width(s);
}
/* PBURST or MBURST; no bursts in direct mode */
static uint32_t beats(const stream *s, int field) {
    uint32_t code = through_fifo(s) ? s->cr >> field & 3 : 0;
    return code ? 2u << code : 1;
}
/* Bytes in the FIFO from which on it is emptied, or up to which it is filled again */
static uint32_t threshold(const stream *s) {
    return through_fifo(s) ? 4 * ((s->fcr & 3) + 1) : peripheral_width(s);
}
static uint32_t block_bytes(const stream *s) {
    return s->block * peripheral_width(s);
}

static const uint8_t *route_of(const chip *c, int i) {
    return routes[i][c->dma.stream[i].cr >> 25 & 7];
}

static bool dma_requested(const chip *c, int i) {
    const stream *s = &c->dma.stream[i];
    if (direction(s) == FROM_MEMORY)
        return true;
    const uint8_t *from = route_of(c, i);
    for (int k = 0; k < SHARED && from[k]; k++)
        if ((c->dma.asks[from[k] >> 5] | c->dma.pulses[from[k] >> 5]) >> (from[k] & 31) & 1)
            return true;
    return false;
}

/* 10.3.4: by PL, then the lower number */
static int dma_choice(const chip *c, int unit) {
    int best = -1;
    for (int i = unit * STREAMS; i < (unit + 1) * STREAMS; i++) {
        const stream *s = &c->dma.stream[i];
        if (!(s->cr & DMA_EN) || !s->left || !dma_requested(c, i))
            continue;
        if (best < 0 || (s->cr >> 16 & 3) > (c->dma.stream[best].cr >> 16 & 3))
            best = i;
    }
    return best;
}

/* Something may have to be moved. */
static void dma_look(chip *c) {
    for (int unit = 0; unit < 2; unit++)
        if (block_on(c, B_DMA1 + unit) && c->due[WAIT_DMA1 + unit] == NEVER && dma_choice(c, unit) >= 0)
            wait_cycle(c, WAIT_DMA1 + unit, c->cycle + TRANSFER);
}

static void dma_ask(nh_part *p, chip *c, int request, bool on) {
    (void)p;
    uint32_t *word = &c->dma.asks[request >> 5], bit = BIT(request & 31);
    if (on == ((*word & bit) != 0))
        return;
    *word ^= bit;
    if (on)
        dma_look(c);
}

static void dma_pulse(nh_part *p, chip *c, int request) {
    (void)p;
    c->dma.pulses[request >> 5] |= BIT(request & 31);
    dma_look(c);
}

static void dma_forget(chip *c, int request) {
    c->dma.pulses[request >> 5] &= ~BIT(request & 31);
}

static uint32_t dma_left(const chip *c, int request) {
    for (int i = 0; i < 2 * STREAMS; i++) {
        const uint8_t *from = route_of(c, i);
        for (int k = 0; k < SHARED && c->dma.stream[i].cr & DMA_EN; k++)
            if (from[k] == request)
                return c->dma.stream[i].left;
    }
    return ~0u;
}

/* ------------------------------------------------------------------ flags */

/* Where the flags of a stream lie in LISR or HISR */
static int flags_at(int i) {
    static const uint8_t at[4] = {0, 6, 16, 22};
    return at[i & 3];
}

static uint32_t *status_of(chip *c, int i) {
    return &c->dma.isr[i / STREAMS][i >> 2 & 1];
}

static uint32_t stream_flags(chip *c, int i) {
    return *status_of(c, i) >> flags_at(i) & 0x3d;
}

static void dma_raise(chip *c, int i, uint32_t flags) {
    *status_of(c, i) |= flags << flags_at(i);
}

static void dma_irqs(nh_part *p, chip *c) {
    static const uint8_t irqs[2 * STREAMS] = {IRQ_DMA1_STREAM0, IRQ_DMA1_STREAM1, IRQ_DMA1_STREAM2, IRQ_DMA1_STREAM3,
                                              IRQ_DMA1_STREAM4, IRQ_DMA1_STREAM5, IRQ_DMA1_STREAM6, IRQ_DMA1_STREAM7,
                                              IRQ_DMA2_STREAM0, IRQ_DMA2_STREAM1, IRQ_DMA2_STREAM2, IRQ_DMA2_STREAM3,
                                              IRQ_DMA2_STREAM4, IRQ_DMA2_STREAM5, IRQ_DMA2_STREAM6, IRQ_DMA2_STREAM7};
    for (int i = 0; i < 2 * STREAMS; i++) {
        const stream *s = &c->dma.stream[i];
        uint32_t enabled = (s->cr & DMA_ENABLES) << 1 | (s->fcr & DMA_FEIE ? FEIF : 0);
        irq_line(p, c, irqs[i], stream_flags(c, i) & enabled);
    }
}

/* --------------------------------------------------------------- one side */

static void fifo_put(stream *s, uint32_t value, uint32_t bytes) {
    for (uint32_t k = 0; k < bytes; k++)
        s->fifo[(s->first + s->filled++) % sizeof s->fifo] = (uint8_t)(value >> 8 * k);
}

/* What is missing in the FIFO reads as zero: 10.3.12 calls it "an undesired value". */
static uint32_t fifo_take(stream *s, uint32_t bytes) {
    uint32_t value = 0;
    for (uint32_t k = 0; k < bytes && s->filled; k++, s->filled--) {
        value |= (uint32_t)s->fifo[s->first] << 8 * k;
        s->first = (uint8_t)((s->first + 1) % sizeof s->fifo);
    }
    return value;
}

/* Both accesses may meet an error: 10.3.18. */
static uint32_t dma_fetch(nh_part *p, chip *c, uint32_t addr, uint32_t bytes) {
    c->dma.moves = true;
    uint32_t value = bus_read(p, c, addr, (int)bytes);
    c->dma.moves = false;
    return value;
}

static void dma_store(nh_part *p, chip *c, uint32_t addr, uint32_t value, uint32_t bytes) {
    c->dma.moves = true;
    bus_write(p, c, addr, value, (int)bytes);
    c->dma.moves = false;
}

/* The memory's side: its next address, in the buffer after this one if it has gone ahead that far */
static uint32_t memory_address(const stream *s, uint32_t bytes) {
    bool second = (s->cr & DMA_DBM) && ((s->cr & DMA_CT) != 0) != s->ahead;
    uint32_t addr = s->mar[second] + (s->cr & DMA_MINC ? s->stored : 0);
    return addr & ~(bytes - 1);
}

static bool goes_round(const stream *s) {
    return s->cr & (DMA_CIRC | DMA_DBM);
}

/* 10.3.6: towards a peripheral the FIFO is filled in advance, as far as there is anything to come. */
static void memory_fills(nh_part *p, chip *c, stream *s) {
    uint32_t bytes = memory_width(s), room = through_fifo(s) ? sizeof s->fifo : bytes;
    while (s->filled + bytes <= room && !c->dma.bad) {
        if (s->stored >= block_bytes(s)) {
            if (!goes_round(s) || s->ahead)
                return;
            s->stored = 0;
            s->ahead = true;
        }
        fifo_put(s, dma_fetch(p, c, memory_address(s, bytes), bytes), bytes);
        s->stored += bytes;
    }
}

static void memory_empties(nh_part *p, chip *c, stream *s, uint32_t down_to) {
    uint32_t bytes = memory_width(s);
    while (s->filled > down_to && !c->dma.bad) {
        uint32_t value = fifo_take(s, bytes);
        dma_store(p, c, memory_address(s, bytes), value, bytes);
        s->stored += bytes;
    }
}

/* The peripheral's side moves one item. */
static void peripheral_moves(nh_part *p, chip *c, stream *s) {
    uint32_t bytes = peripheral_width(s), step = bytes;
    if ((s->cr & DMA_PINCOS) && through_fifo(s) && !(s->cr >> 21 & 3))
        step = 4;
    uint32_t addr = s->par + (s->cr & DMA_PINC ? (s->block - s->left) * step : 0);
    if (direction(s) == TO_PERIPHERAL)
        dma_store(p, c, addr, fifo_take(s, bytes), bytes);
    else
        fifo_put(s, dma_fetch(p, c, addr, bytes), bytes);
    if (!c->dma.bad)
        s->left--;
}

/* ----------------------------------------------------------------- blocks */

static void stream_starts(nh_part *p, chip *c, stream *s) {
    s->block = s->left;
    s->stored = s->first = s->filled = 0;
    s->ahead = false;
    c->dma.bad = false;
    if (direction(s) == TO_PERIPHERAL)
        memory_fills(p, c, s);
}

/* An access has failed, 10.3.18: the stream is switched off. */
static bool stream_failed(chip *c, int i) {
    if (!c->dma.bad)
        return false;
    c->dma.bad = false;
    c->dma.stream[i].cr &= ~DMA_EN;
    dma_raise(c, i, TEIF);
    return true;
}

/* Every item of a block has been moved. */
static void block_over(nh_part *p, chip *c, int i) {
    stream *s = &c->dma.stream[i];
    dma_raise(c, i, TCIF);
    for (int k = 0; k < SHARED; k++)
        if (route_of(c, i)[k])
            adc_moved(p, c, route_of(c, i)[k]);
    if (!goes_round(s) || direction(s) == FROM_MEMORY) {
        s->cr &= ~DMA_EN;
        return;
    }
    s->left = s->block;
    if (s->cr & DMA_DBM)
        s->cr ^= DMA_CT;
    if (direction(s) == FROM_PERIPHERAL)
        s->stored = 0;
    else if (!s->ahead)
        s->stored = 0;
    s->ahead = false;
}

static void stream_moves(nh_part *p, chip *c, int i) {
    stream *s = &c->dma.stream[i];
    const uint8_t *from = route_of(c, i);
    for (int k = 0; direction(s) != FROM_MEMORY && k < SHARED && from[k]; k++)
        dma_forget(c, from[k]);
    c->dma.bad = false;
    for (uint32_t beat = beats(s, 21); beat && s->left && !c->dma.bad; beat--) {
        peripheral_moves(p, c, s);
        if (direction(s) != TO_PERIPHERAL && s->filled >= threshold(s))
            memory_empties(p, c, s, s->filled % (memory_width(s) * beats(s, 23)));
        else if (direction(s) == TO_PERIPHERAL && s->filled <= threshold(s))
            memory_fills(p, c, s);
        if (s->left == s->block / 2 && !c->dma.bad)
            dma_raise(c, i, HTIF);
    }
    if (!s->left && direction(s) != TO_PERIPHERAL)
        memory_empties(p, c, s, 0);
    if (stream_failed(c, i))
        return;
    if (!s->left)
        block_over(p, c, i);
    if ((s->cr & DMA_EN) && direction(s) == TO_PERIPHERAL)
        memory_fills(p, c, s);
    stream_failed(c, i);
}

static void dma_due(nh_part *p, chip *c, int unit) {
    int i = block_on(c, B_DMA1 + unit) ? dma_choice(c, unit) : -1;
    if (i >= 0)
        stream_moves(p, c, i);
    dma_irqs(p, c);
    dma_look(c);
}

/* -------------------------------------------------------------- registers */

static void dma_reset(nh_part *p, chip *c, int unit) {
    memset(c->dma.isr[unit], 0, sizeof c->dma.isr[unit]);
    for (int i = unit * STREAMS; i < (unit + 1) * STREAMS; i++)
        c->dma.stream[i] = (stream){.fcr = 0x21};
    wait_cycle(c, WAIT_DMA1 + unit, NEVER);
    dma_irqs(p, c);
}

/* Bits 5 to 3 of FCR. In direct mode they mean nothing and stay as after a reset. */
static uint32_t fifo_status(const stream *s) {
    if (!s->filled || !through_fifo(s))
        return 4;
    return s->filled == sizeof s->fifo ? 5 : s->filled / 4;
}

static uint32_t stream_word(const stream *s, uint32_t reg) {
    const uint32_t words[] = {s->cr, s->left, s->par, s->mar[0], s->mar[1], (s->fcr & 0x87) | fifo_status(s) << 3};
    return words[reg / 4];
}

static uint32_t dma_read(nh_part *p, chip *c, int unit, uint32_t reg, int bytes) {
    uint32_t word = reg & ~3u, value = 0;
    stays(p, c, NEVER);
    if (word >= DMA_STREAM_0 && word < DMA_STREAM_0 + STREAMS * DMA_STRIDE)
        value = stream_word(&c->dma.stream[unit * STREAMS + (int)((word - DMA_STREAM_0) / DMA_STRIDE)],
                            (word - DMA_STREAM_0) % DMA_STRIDE);
    else if (word <= DMA_HISR)
        value = c->dma.isr[unit][word / 4];
    else if (word > DMA_HIFCR)
        no_register(p, blocks[B_DMA1 + unit].name, reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

#define STREAM_FORMAT "stream %d of DMA%d"
#define STREAM_NAME(i) (i) % STREAMS, (i) / STREAMS + 1

/* Whether the settings fit each other. What the manual forbids without saying what comes of it is a
 * fault here, and the stream runs as it can. */
static bool stream_checks(nh_part *p, chip *c, int i) {
    stream *s = &c->dma.stream[i];
    uint32_t width = peripheral_width(s), wide = 1u << (s->cr >> 13 & 3), burst = beats(s, 23) * memory_width(s);
    int way = direction(s);
    if (way == 3 || (s->cr >> 11 & 3) == 3 || (s->cr >> 13 & 3) == 3) {
        nh_fault(p, STREAM_FORMAT " is set to a reserved direction or width (RM 10.5.5)", STREAM_NAME(i));
        return false;
    }
    if (s->cr & DMA_PFCTRL) {
        refuse(p, "a peripheral that ends a DMA transfer (PFCTRL in DMA_SxCR)");
        return false;
    }
    if (way == FROM_MEMORY && i < STREAMS) {
        nh_fault(p, "only DMA2 moves from memory to memory, not " STREAM_FORMAT " (RM 10.3.6)", STREAM_NAME(i));
        return false;
    }
    if (way == FROM_MEMORY && goes_round(s))
        nh_fault(p, STREAM_FORMAT " moves from memory to memory and cannot go round (RM 10.3.6)", STREAM_NAME(i));
    if (stream_flags(c, i))
        nh_fault(p, STREAM_FORMAT " is enabled while flags of its last transfer are still set (RM 10.5.5)",
                 STREAM_NAME(i));
    if (through_fifo(s) && wide > width && s->left % (wide / width))
        nh_fault(p, "NDTR of " STREAM_FORMAT " is %u, which is no whole number of items in memory (RM table 48)",
                 STREAM_NAME(i), (unsigned)s->left);
    if (s->par % width || s->mar[0] % memory_width(s) || ((s->cr & DMA_DBM) && s->mar[1] % memory_width(s)))
        nh_fault(p, "the addresses of " STREAM_FORMAT " do not fit its widths (RM 10.3.6)", STREAM_NAME(i));
    if (way != FROM_MEMORY && route_of(c, i)[0] == REQ_OTHER)
        refuse(p, "the peripheral that this channel of a DMA stream leads to");
    else if (way != FROM_MEMORY && !route_of(c, i)[0])
        nh_fault(p, STREAM_FORMAT " is enabled on channel %u, where nothing asks for it (RM tables 43 and 44)",
                 STREAM_NAME(i), (unsigned)(s->cr >> 25 & 7));
    if (beats(s, 23) > 1 && threshold(s) % burst) { /* table 49 */
        dma_raise(c, i, FEIF);
        return false;
    }
    return true;
}

static void write_stream_cr(nh_part *p, chip *c, int i, uint32_t value) {
    stream *s = &c->dma.stream[i];
    uint32_t old = s->cr;
    value &= 0x0fefffff;
    if (!(old & DMA_EN)) {
        s->cr = value;
        if (!(value & DMA_EN))
            return;
        if (direction(s) == FROM_MEMORY)
            s->fcr |= DMA_DMDIS;
        /* 10.5.6: a finished stream starts with the number that was written last. */
        if (!s->left)
            s->left = s->written;
        if (!stream_checks(p, c, i)) {
            s->cr &= ~DMA_EN;
            return;
        }
        stream_starts(p, c, s);
        stream_failed(c, i);
        return;
    }
    if ((old ^ value) & ~(DMA_EN | DMA_ENABLES | DMA_CT) && (value & DMA_EN))
        nh_fault(p, STREAM_FORMAT " is set up while it is enabled and keeps its settings (RM 10.5.5)", STREAM_NAME(i));
    s->cr = (old & ~DMA_ENABLES) | (value & DMA_ENABLES);
    if (value & DMA_EN)
        return;
    /* 10.3.14: what is in the FIFO still goes to memory, and TCIF says when that is over: at once here. */
    s->cr &= ~DMA_EN;
    c->dma.bad = false;
    if (direction(s) != TO_PERIPHERAL)
        memory_empties(p, c, s, 0);
    if (!stream_failed(c, i))
        dma_raise(c, i, TCIF);
}

static void write_stream(nh_part *p, chip *c, int i, uint32_t reg, uint32_t value) {
    stream *s = &c->dma.stream[i];
    if (reg == DMA_CR) {
        write_stream_cr(p, c, i, value);
        return;
    }
    if (reg == DMA_FCR && (s->cr & DMA_EN) && !((s->fcr ^ value) & 7)) {
        s->fcr = (s->fcr & ~DMA_FEIE) | (value & DMA_FEIE);
        return;
    }
    bool second = reg == DMA_M1AR;
    if ((s->cr & DMA_EN) && (s->cr & DMA_DBM) && (reg == DMA_M0AR || second)) {
        if (((s->cr & DMA_CT) != 0) == second) { /* 10.3.9: the buffer in use */
            s->cr &= ~DMA_EN;
            dma_raise(c, i, TEIF);
            return;
        }
    } else if (s->cr & DMA_EN) {
        nh_fault(p, "a register of " STREAM_FORMAT " is written while it is enabled and keeps its value (RM 10.5)",
                 STREAM_NAME(i));
        return;
    }
    if (reg == DMA_NDTR)
        s->left = s->written = value & 0xffff;
    else if (reg == DMA_PAR)
        s->par = value;
    else if (reg == DMA_FCR)
        s->fcr = value & 0x87;
    else
        s->mar[second] = value;
}

static void dma_write(nh_part *p, chip *c, int unit, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    if (word >= DMA_STREAM_0 && word < DMA_STREAM_0 + STREAMS * DMA_STRIDE) {
        int i = unit * STREAMS + (int)((word - DMA_STREAM_0) / DMA_STRIDE);
        uint32_t at = (word - DMA_STREAM_0) % DMA_STRIDE;
        write_stream(p, c, i, at, merged(stream_word(&c->dma.stream[i], at), value, reg & 3, bytes));
    } else if (word == DMA_LIFCR || word == DMA_HIFCR) {
        c->dma.isr[unit][word == DMA_HIFCR] &= ~(value << 8 * (reg & 3));
    } else {
        no_register(p, blocks[B_DMA1 + unit].name, reg);
    }
    dma_irqs(p, c);
    dma_look(c);
}

/* Time does not go on for a controller without a clock. */
static void dma_clock(nh_part *p, chip *c, int unit) {
    (void)p;
    (void)unit;
    dma_look(c);
}

static const block_kind dma_kind = {.read = dma_read, .write = dma_write, .reset = dma_reset, .clock = dma_clock};
