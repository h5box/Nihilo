/* pio.c - the blocks of programmable input and output, each with four state machines and 32 instructions (DS 11).
 *
 * What the machines do follows from their state alone until the core, the DMA or a pad changes something. So the
 * model runs a copy of that state ahead, up to the first cycle after which somebody could see a difference: a pad,
 * a line of an interrupt, a FIFO that somebody looks at. It wakes up then, and not in each cycle. A machine that
 * goes round in a loop that nobody sees is recognised by its state, which comes back.
 *
 * All blocks run together, because they see each other's flags. A machine executes in the cycle in which its
 * divider says so, and what it does can be seen from the next one on. Of these the manual does not say, and here is
 * a choice: a divider that is restarted lets the machine run at once; a forced instruction that stalls is tried
 * again with the ticks of the divider. A forced instruction acts in the cycle in which it is written, and one that
 * the machine would have executed then is put off by a tick. */

enum {
    PIO_CTRL = 0x000,
    PIO_FSTAT = 0x004,
    PIO_FDEBUG = 0x008,
    PIO_FLEVEL = 0x00c,
    PIO_TXF0 = 0x010,
    PIO_RXF0 = 0x020,
    PIO_IRQ = 0x030,
    PIO_IRQ_FORCE = 0x034,
    PIO_SYNC_BYPASS = 0x038,
    PIO_PADOUT = 0x03c,
    PIO_PADOE = 0x040,
    PIO_CFGINFO = 0x044,
    PIO_CODE = 0x048,
    PIO_MACHINES = 0x0c8, /* six registers for each */
    PIO_MACHINES_END = 0x128,
    PIO_INTE0 = PIO_INTR + 4, /* then INTF and INTS, and the same for the second line */
    PIO_END = PIO_INTR + 0x1c,
};
enum { SM_CLKDIV, SM_EXECCTRL, SM_SHIFTCTRL, SM_ADDR, SM_INSTR, SM_PINCTRL, SM_WORDS };

#define EXEC_STALLED BIT(31)
#define SIDE_EN BIT(30)
#define SIDE_PINDIR BIT(29)
#define INLINE_OUT_EN BIT(18)
#define OUT_STICKY BIT(17)
#define FJOIN_RX BIT(31)
#define FJOIN_TX BIT(30)
#define OUT_RIGHT BIT(19)
#define IN_RIGHT BIT(18)
#define AUTOPULL BIT(17)
#define AUTOPUSH BIT(16)
#define FJOIN_RX_PUT BIT(15)
#define FJOIN_RX_GET BIT(14)
#define TXSTALL(n) BIT(24 + (n))
#define TXOVER(n) BIT(16 + (n))
#define RXUNDER(n) BIT(8 + (n))
#define RXSTALL(n) BIT(n)

enum { OP_JMP, OP_WAIT, OP_IN, OP_OUT, OP_FIFO, OP_MOV, OP_IRQ, OP_SET };
/* Destinations of OUT and MOV; those that differ are where they are used. IN and MOV read the last two likewise. */
enum { TO_PINS, TO_X, TO_Y, TO_ISR = 6, TO_OSR = 7 };

#define ALL_MACHINES ((1u << MACHINES) - 1)

static uint32_t low_bits(uint32_t count) {
    return count >= 32 ? ~0u : BIT(count) - 1;
}
static uint32_t turn_left(uint32_t v, uint32_t by) {
    return v << (by & 31) | v >> (-by & 31);
}
static uint32_t turn_right(uint32_t v, uint32_t by) {
    return turn_left(v, -by);
}
static uint32_t of_five_bits(uint32_t field) {
    return field & 31 ? field & 31 : 32;
}

/* A period of its divider, in 1/256 cycles */
static uint32_t machine_period(const pio_registers *r, int i) {
    uint32_t period = r->div[i] >> 8;
    return period >> 8 ? period : BIT(24);
}
static uint32_t pull_threshold(const pio_registers *r, int i) {
    return of_five_bits(r->shift[i] >> 25);
}
static uint32_t push_threshold(const pio_registers *r, int i) {
    return of_five_bits(r->shift[i] >> 20);
}

/* DS 11.5.3: the eight words are four for each direction, or all for one; the last four may be registers. */
static uint32_t tx_deep(uint32_t shift) {
    return shift & FJOIN_RX ? 0 : shift & FJOIN_TX ? 8 : 4;
}
static uint32_t rx_deep(uint32_t shift) {
    return shift & (FJOIN_TX | FJOIN_RX_PUT | FJOIN_RX_GET) ? 0 : shift & FJOIN_RX ? 8 : 4;
}
static void tx_put(machine *m, uint32_t shift, uint32_t word) {
    m->fifo[(m->tx_first + m->tx) % tx_deep(shift)] = word;
    m->tx++;
}
static uint32_t tx_take(machine *m, uint32_t shift) {
    uint32_t word = m->fifo[m->tx_first];
    m->tx_first = (uint8_t)((m->tx_first + 1u) % tx_deep(shift));
    m->tx--;
    return word;
}
static uint32_t *rx_word(machine *m, uint32_t shift, uint32_t n) {
    return shift & FJOIN_RX ? &m->fifo[n % 8] : &m->fifo[4 + n % 4];
}
static void rx_put(machine *m, uint32_t shift, uint32_t word) {
    *rx_word(m, shift, (uint32_t)m->rx_first + m->rx) = word;
    m->rx++;
}

/* ---------------------------------------------------------- one instruction */

/* What a machine writes to its pads in a cycle */
typedef struct pio_pins {
    uint32_t mask[2], value[2]; /* the levels, and the directions */
} pio_pins;
/* What the machines do to the flags in a cycle: that a flag is set wins, DS table 1034. */
typedef struct pio_flags {
    uint8_t set[PIOS], clear[PIOS];
} pio_flags;

static void pins_write(pio_pins *w, bool directions, uint32_t base, uint32_t count, uint32_t value) {
    uint32_t mask = turn_left(low_bits(count), base);
    if (!count)
        return;
    w->mask[directions] |= mask;
    w->value[directions] = (w->value[directions] & ~mask) | (turn_left(value, base) & mask);
}

/* The levels as a block sees them: GPIOBASE, and the synchronisers with their bypass */
static uint32_t pio_sees(const chip *c, const pio_state *s, int b) {
    const pio_registers *r = &c->pio.block[b];
    return (s->in >> r->base & ~r->bypass) | (s->coming[1] >> r->base & r->bypass);
}
/* DS 11.5.6.2, and IN_COUNT */
static uint32_t pins_in(const chip *c, const pio_state *s, int b, int i) {
    const pio_registers *r = &c->pio.block[b];
    return turn_right(pio_sees(c, s, b), r->pins[i] >> 15) & low_bits(of_five_bits(r->shift[i]));
}

/* The block and the number of a flag that IRQ or WAIT names */
static uint32_t flag_named(uint32_t instr, int *b, int i) {
    uint32_t n = instr & 7;
    switch (instr >> 3 & 3) {
    case 1:
        *b = (*b + PIOS - 1) % PIOS;
        break;
    case 2:
        n = (n & 4) | ((n + (uint32_t)i) & 3);
        break;
    case 3:
        *b = (*b + 1) % PIOS;
        break;
    }
    return n;
}

static uint32_t status_of(const chip *c, const pio_state *s, int b, int i, const machine *m) {
    uint32_t exec = c->pio.block[b].exec[i], n = STATUS_N(exec);
    switch (STATUS_SEL(exec)) {
    case 0:
        return m->tx < n ? ~0u : 0;
    case 1:
        return m->rx < n ? ~0u : 0;
    }
    b = (b + (n >> 3 == 1 ? PIOS - 1 : n >> 3 == 2 ? 1 : 0)) % PIOS;
    return s->flags[b] >> (n & 7) & 1 ? ~0u : 0;
}

/* The refill between two OUT, DS 11.5.4.2 */
static bool autopull(const pio_registers *r, int i, machine *m) {
    if (!(r->shift[i] & AUTOPULL) || m->out_count < pull_threshold(r, i) || !m->tx)
        return false;
    m->out = tx_take(m, r->shift[i]);
    m->out_count = 0;
    return true;
}

static bool jumps(const chip *c, const pio_state *s, int b, int i, machine *m, uint32_t condition) {
    const pio_registers *r = &c->pio.block[b];
    switch (condition) {
    case 0:
        return true;
    case 1:
        return !m->x;
    case 2:
        return m->x--;
    case 3:
        return !m->y;
    case 4:
        return m->y--;
    case 5:
        return m->x != m->y;
    case 6:
        return pio_sees(c, s, b) >> (r->exec[i] >> 24 & 31) & 1;
    }
    return m->out_count < pull_threshold(r, i);
}

static bool wait_is_over(const chip *c, const pio_state *s, int b, int i, uint32_t instr, pio_flags *flags) {
    const pio_registers *r = &c->pio.block[b];
    uint32_t n = instr & 31, high = instr >> 7 & 1, level;
    switch (instr >> 5 & 3) {
    case 0:
        level = pio_sees(c, s, b) >> n;
        break;
    case 1:
        level = pins_in(c, s, b, i) >> n;
        break;
    case 2:
        n = flag_named(instr, &b, i);
        level = s->flags[b] >> n;
        if (high && level & 1)
            flags->clear[b] |= (uint8_t)BIT(n);
        break;
    default:
        level = pio_sees(c, s, b) >> (((r->exec[i] >> 24) + n) & 31);
    }
    return (level & 1) == high;
}

/* What IN and MOV read */
static uint32_t source_of(const chip *c, const pio_state *s, int b, int i, const machine *m, uint32_t source) {
    switch (source) {
    case TO_PINS:
        return pins_in(c, s, b, i);
    case TO_X:
        return m->x;
    case TO_Y:
        return m->y;
    case TO_ISR:
        return m->in;
    case TO_OSR:
        return m->out;
    }
    return 0;
}

static bool shift_in(const pio_registers *r, int i, machine *m, uint32_t value, uint32_t count) {
    uint32_t shift = r->shift[i], total = m->in_count + count > 32 ? 32 : m->in_count + count;
    bool pushes = shift & AUTOPUSH && total >= push_threshold(r, i);
    if (pushes && m->rx >= rx_deep(shift))
        return false;
    value &= low_bits(count);
    if (count == 32)
        m->in = value;
    else
        m->in = shift & IN_RIGHT ? m->in >> count | value << (32 - count) : m->in << count | value;
    m->in_count = (uint8_t)total;
    if (pushes) {
        rx_put(m, shift, m->in);
        m->in = m->in_count = 0;
    }
    return true;
}

static uint32_t shift_out(const pio_registers *r, int i, machine *m, uint32_t count) {
    bool right = r->shift[i] & OUT_RIGHT;
    uint32_t value = right ? m->out & low_bits(count) : m->out >> (32 - count);
    m->out = count == 32 ? 0 : right ? m->out >> count : m->out << count;
    m->out_count = (uint8_t)(m->out_count + count > 32 ? 32 : m->out_count + count);
    return value;
}

/* What an instruction has come to */
typedef struct outcome {
    bool stalls, again; /* again: nobody has to do anything for it, only the next tick */
    bool jumps, odd;
    uint8_t to;
    uint8_t pads; /* it is one that writes to the pads: 1 their levels, 2 their directions */
    bool latches;
} outcome;

/* OUT and MOV to the pads: INLINE_OUT_EN may take a write back, DS table 1064. */
static void out_pins(const pio_registers *r, int i, pio_pins *w, bool directions, uint32_t value) {
    uint32_t exec = r->exec[i];
    if (!(exec & INLINE_OUT_EN) || value >> (exec >> 19 & 31) & 1)
        pins_write(w, directions, r->pins[i] & 31, r->pins[i] >> 20 & 63, value);
}

static outcome does_out(const pio_registers *r, int i, machine *m, uint32_t instr, pio_pins *w) {
    if (r->shift[i] & AUTOPULL && m->out_count >= pull_threshold(r, i))
        return (outcome){.stalls = true, .again = autopull(r, i, m)};
    uint32_t count = of_five_bits(instr), value = shift_out(r, i, m, count);
    outcome o = {0};
    switch (instr >> 5 & 7) {
    case TO_PINS:
    case 4:
        o.pads = instr >> 5 & 4 ? 2 : 1;
        out_pins(r, i, w, o.pads == 2, value);
        break;
    case TO_X:
        m->x = value;
        break;
    case TO_Y:
        m->y = value;
        break;
    case 5:
        o.jumps = true, o.to = value & 31;
        break;
    case TO_ISR:
        m->in = value;
        m->in_count = (uint8_t)count;
        break;
    case 7:
        o.latches = true;
        m->latch = (uint16_t)value;
        break;
    }
    autopull(r, i, m);
    return o;
}

static outcome does_mov(const chip *c, const pio_state *s, int b, int i, machine *m, uint32_t instr, pio_pins *w) {
    const pio_registers *r = &c->pio.block[b];
    uint32_t source = instr & 7, how = instr >> 3 & 3;
    uint32_t value = source == 5 ? status_of(c, s, b, i, m) : source_of(c, s, b, i, m, source);
    if (source == 4 || how == 3)
        return (outcome){.odd = true};
    value = how == 1 ? ~value : how == 2 ? __builtin_bitreverse32(value) : value;
    outcome o = {0};
    switch (instr >> 5 & 7) {
    case TO_PINS:
    case 3:
        o.pads = instr >> 5 & 3 ? 2 : 1;
        out_pins(r, i, w, o.pads == 2, value);
        break;
    case TO_X:
        m->x = value;
        break;
    case TO_Y:
        m->y = value;
        break;
    case 4:
        o.latches = true;
        m->latch = (uint16_t)value;
        break;
    case 5:
        o.jumps = true, o.to = value & 31;
        break;
    case TO_ISR:
        m->in = value;
        m->in_count = 0;
        break;
    case TO_OSR:
        m->out = value;
        m->out_count = 0;
        break;
    }
    return o;
}

/* PUSH, PULL, and MOV between a shift register and the words of the RX FIFO */
static outcome does_fifo(const pio_registers *r, int i, machine *m, uint32_t instr, uint32_t *debug) {
    uint32_t shift = r->shift[i];
    bool pulls = instr & 0x80, at_threshold = instr & 0x40, blocks = instr & 0x20;
    if (instr & 0x10) {
        uint32_t n = instr & 8 ? instr & 7 : m->y;
        if (instr & 0x60 || !(shift & (pulls ? FJOIN_RX_GET : FJOIN_RX_PUT)) || (!(instr & 8) && instr & 7))
            return (outcome){.odd = true};
        if (pulls) {
            m->out = m->fifo[4 + n % 4];
            m->out_count = 0;
        } else {
            m->fifo[4 + n % 4] = m->in;
        }
        return (outcome){0};
    }
    if (instr & 0x0f)
        return (outcome){.odd = true};
    if (pulls) {
        if ((at_threshold && m->out_count < pull_threshold(r, i)) || (shift & AUTOPULL && !m->out_count))
            return (outcome){0};
        if (!m->tx && blocks) {
            *debug |= TXSTALL(i);
            return (outcome){.stalls = true};
        }
        m->out = m->tx ? tx_take(m, shift) : m->x;
        m->out_count = 0;
        return (outcome){0};
    }
    if (shift & (FJOIN_RX_PUT | FJOIN_RX_GET))
        return (outcome){.odd = true};
    if (at_threshold && m->in_count < push_threshold(r, i))
        return (outcome){0};
    if (m->rx < rx_deep(shift))
        rx_put(m, shift, m->in);
    else {
        *debug |= RXSTALL(i);
        if (blocks)
            return (outcome){.stalls = true};
    }
    m->in = m->in_count = 0;
    return (outcome){0};
}

static outcome does_irq(int b, int i, const pio_state *s, machine *m, uint32_t instr, pio_flags *flags) {
    if (instr & 0x80)
        return (outcome){.odd = true};
    bool waits = instr & 0x20;
    uint32_t n = flag_named(instr, &b, i);
    if (instr & 0x40) {
        flags->clear[b] |= (uint8_t)BIT(n);
        return (outcome){0};
    }
    if (m->raised) {
        bool there = s->flags[b] >> n & 1;
        m->raised = there;
        return (outcome){.stalls = there};
    }
    flags->set[b] |= (uint8_t)BIT(n);
    m->raised = waits;
    return (outcome){.stalls = waits, .again = waits};
}

static outcome does_set(const pio_registers *r, int i, machine *m, uint32_t instr, pio_pins *w) {
    uint32_t value = instr & 31, pins = r->pins[i];
    switch (instr >> 5 & 7) {
    case TO_PINS:
    case 4:
        pins_write(w, instr >> 5 & 4, pins >> 5 & 31, pins >> 26 & 7, value);
        return (outcome){.pads = instr >> 5 & 4 ? 2 : 1};
    case TO_X:
        m->x = value;
        return (outcome){0};
    case TO_Y:
        m->y = value;
        return (outcome){0};
    }
    return (outcome){.odd = true};
}

/* What came with version 1, DS 11.1.1: the pad of JMP as something to wait for, flags of other blocks, MOV PINDIRS, and
 * MOV between a shift register and the RX FIFO */
static bool pio_unknown(uint32_t instr) {
    uint32_t op = instr >> 13, arg = instr >> 5 & 7;
    if (PIO_VERSION)
        return false;
    return op == OP_WAIT   ? (arg & 3) == 3 || ((arg & 3) == 2 && instr & 8)
           : op == OP_IRQ  ? instr & 8
           : op == OP_MOV  ? arg == 3
           : op == OP_FIFO ? instr & 0x10
                           : 0;
}

/* Lets a machine execute its instruction, or a forced one. The result is how many ticks later comes the next one;
 * 0: it waits for something. */
static uint32_t machine_does(const chip *c, pio_state *s, int b, int i, const uint16_t *forced, pio_pins *w,
                             pio_flags *flags) {
    const pio_registers *r = &c->pio.block[b];
    machine *m = &s->machine[MACHINES_EACH * b + i];
    bool own = !forced && !m->latched, by_force = forced || m->forced;
    uint32_t instr = forced ? *forced : m->latched ? m->latch : r->code[m->pc];
    uint32_t sides = r->pins[i] >> 29, field = instr >> 8 & 31, exec = r->exec[i];
    sides = sides > 5 ? 5 : sides;
    uint32_t side = field >> (5 - sides), delay = field & low_bits(5 - sides);

    outcome o = {.odd = pio_unknown(instr)};
    pio_pins op = {0};
    switch (o.odd ? 8 : instr >> 13) {
    case OP_JMP:
        o.to = instr & 31;
        o.jumps = jumps(c, s, b, i, m, instr >> 5 & 7);
        break;
    case OP_WAIT:
        o.stalls = !wait_is_over(c, s, b, i, instr, flags);
        break;
    case OP_IN: {
        uint32_t source = instr >> 5 & 7;
        o.odd = source == 4 || source == 5;
        o.stalls = !o.odd && !shift_in(r, i, m, source_of(c, s, b, i, m, source), of_five_bits(instr));
        if (o.stalls)
            s->debug[b] |= RXSTALL(i);
        break;
    }
    case OP_OUT:
        o = does_out(r, i, m, instr, &op);
        if (o.stalls && !o.again)
            s->debug[b] |= TXSTALL(i);
        break;
    case OP_FIFO:
        o = does_fifo(r, i, m, instr, &s->debug[b]);
        break;
    case OP_MOV:
        o = does_mov(c, s, b, i, m, instr, &op);
        break;
    case OP_IRQ:
        o = does_irq(b, i, s, m, instr, flags);
        break;
    case OP_SET:
        o = does_set(r, i, m, instr, &op);
        break;
    }
    if (instr >> 13 != OP_OUT)
        autopull(r, i, m);
    if (o.odd && !s->odd)
        s->odd = BIT(31) | (uint32_t)(MACHINES_EACH * b + i) << 16 | instr;

    if (exec & OUT_STICKY && o.pads) {
        m->stuck[o.pads - 1] = op.mask[o.pads - 1];
        m->stuck[o.pads + 1] = op.value[o.pads - 1];
    }
    *w = op;
    /* DS 11.5.1: the side-set comes in the first cycle, stalled or not, and wins over the same machine's OUT and SET.
     */
    if (sides && (forced || !m->stalled) && (!(exec & SIDE_EN) || side >> (sides - 1) & 1))
        pins_write(w, exec & SIDE_PINDIR, r->pins[i] >> 10 & 31, sides - !!(exec & SIDE_EN), side);

    m->stalled = o.stalls;
    if (o.stalls) {
        if (forced)
            m->latched = m->forced = true, m->latch = *forced;
        return o.again;
    }
    m->latched = o.latches;
    m->forced = false;
    if (o.jumps)
        m->pc = o.to;
    else if (own)
        m->pc = m->pc == (exec >> 12 & 31) ? exec >> 7 & 31 : (m->pc + 1) & 31;
    return o.latches || by_force ? 1 : 1 + delay;
}

/* ------------------------------------------------------------------ cycles */

static bool machine_works(const chip *c, const pio_state *s, int n) {
    return c->pio.block[n / MACHINES_EACH].enabled >> n % MACHINES_EACH & 1 || s->machine[n].forced;
}

/* A divider goes on while its machine sleeps: where it stands now */
static void machine_wakes(const chip *c, pio_state *s, int n) {
    machine *m = &s->machine[n];
    uint64_t period = machine_period(&c->pio.block[n / MACHINES_EACH], n % MACHINES_EACH);
    uint64_t gone = (s->at - m->slept) % period * 256 % period;
    m->wait = (uint32_t)((m->wait % period + period - gone) % period + m->delay * period);
    m->delay = 0;
    s->awake |= (uint16_t)BIT(n);
}
static void machine_sleeps(const chip *c, pio_state *s, int n) {
    machine *m = &s->machine[n];
    uint32_t period = machine_period(&c->pio.block[n / MACHINES_EACH], n % MACHINES_EACH);
    m->delay = (uint8_t)(m->wait / period);
    m->wait %= period;
    m->slept = s->at;
    s->awake &= (uint16_t)~BIT(n);
}

/* Something has changed that a machine may have waited for. */
static void machines_look(const chip *c, pio_state *s) {
    for (uint32_t rest = ALL_MACHINES & ~s->awake; rest; rest &= rest - 1) {
        int n = __builtin_ctz(rest);
        if (machine_works(c, s, n))
            machine_wakes(c, s, n);
    }
}

/* DS 11.5.6.1: the machine with the highest number wins a pad; with OUT_STICKY it writes in every cycle. */
static void pins_join(const chip *c, pio_state *s, int b, const pio_pins *w, uint32_t wrote) {
    const pio_registers *r = &c->pio.block[b];
    for (int i = 0; i < MACHINES_EACH; i++) {
        const uint32_t *stuck = s->machine[MACHINES_EACH * b + i].stuck;
        uint32_t *to[2] = {&s->out[b], &s->oe[b]};
        for (int k = 0; k < 2; k++) {
            if (r->exec[i] & OUT_STICKY)
                *to[k] = (*to[k] & ~stuck[k]) | stuck[2 + k];
            if (wrote >> i & 1)
                *to[k] = (*to[k] & ~w[i].mask[k]) | w[i].value[k];
        }
    }
}

static bool flags_change(pio_state *s, const pio_flags *flags) {
    bool other = false;
    for (int b = 0; b < PIOS; b++) {
        uint8_t now = (uint8_t)((s->flags[b] & ~flags->clear[b]) | flags->set[b]);
        other |= now != s->flags[b];
        s->flags[b] = now;
    }
    return other;
}

static void pio_step(const chip *c, pio_state *s) {
    pio_pins w[MACHINES_EACH];
    pio_flags flags = {0};
    uint32_t ready = 0, tired = 0;
    for (uint32_t rest = s->awake; rest; rest &= rest - 1) {
        int n = __builtin_ctz(rest);
        if (s->machine[n].wait >= 256)
            s->machine[n].wait -= 256;
        else
            ready |= BIT(n);
    }
    s->at++;
    while (ready) {
        int b = __builtin_ctz(ready) / MACHINES_EACH;
        uint32_t some = ready >> MACHINES_EACH * b & ((1u << MACHINES_EACH) - 1);
        ready &= ~(some << MACHINES_EACH * b);
        uint32_t wrote = 0;
        for (uint32_t rest = some; rest; rest &= rest - 1) {
            int i = __builtin_ctz(rest), n = MACHINES_EACH * b + i;
            uint32_t ticks = machine_does(c, s, b, i, NULL, &w[i], &flags);
            uint32_t period = machine_period(&c->pio.block[b], i);
            s->machine[n].wait += period * (ticks ? ticks : 1) - 256;
            wrote |= (uint32_t)(w[i].mask[0] || w[i].mask[1] || c->pio.block[b].exec[i] & OUT_STICKY) << i;
            /* One that was forced and is done leaves a machine that is not enabled. */
            if (!ticks || !machine_works(c, s, n))
                tired |= BIT(n);
        }
        if (wrote)
            pins_join(c, s, b, w, wrote);
    }
    for (; tired; tired &= tired - 1)
        machine_sleeps(c, s, __builtin_ctz(tired));
    bool other = flags_change(s, &flags) || s->in != s->coming[0];
    s->in = s->coming[0];
    s->coming[0] = s->coming[1];
    if (other) {
        machines_look(c, s);
        s->stirred = true;
    }
}

/* INTR, DS table 1071 */
static uint32_t pio_raw(const chip *c, const pio_state *s, int b) {
    uint32_t raw = (uint32_t)s->flags[b] << 8 & PIO_INT_BITS;
    for (int i = 0; i < MACHINES_EACH; i++) {
        const machine *m = &s->machine[MACHINES_EACH * b + i];
        raw |= (uint32_t)(m->rx > 0) << i | (uint32_t)(m->tx < tx_deep(c->pio.block[b].shift[i])) << (4 + i);
    }
    return raw;
}

static uint32_t pio_lines(const chip *c, const pio_state *s) {
    uint32_t lines = 0;
    for (int b = 0; b < PIOS; b++) {
        const pio_registers *r = &c->pio.block[b];
        uint32_t raw = r->inte[0] | r->inte[1] ? pio_raw(c, s, b) : 0;
        for (int k = 0; k < 2; k++)
            lines |= (uint32_t)(((raw & r->inte[k]) | r->intf[k]) != 0) << (2 * b + k);
    }
    return lines;
}

/* Could somebody see that the copy is not where the machines are now? */
static bool pio_shows(const chip *c) {
    const pio_state *s = &c->pio.now, *t = &c->pio.ahead;
    if (t->odd != s->odd)
        return true;
    for (int b = 0; b < PIOS; b++)
        if (((s->out[b] ^ t->out[b]) | (s->oe[b] ^ t->oe[b])) & c->io.with[SIG_PIO0 + b] >> c->pio.block[b].base)
            return true;
    for (uint32_t rest = c->pio.minded; rest; rest &= rest - 1) {
        int n = __builtin_ctz(rest);
        if (s->machine[n].tx != t->machine[n].tx || s->machine[n].rx != t->machine[n].rx)
            return true;
    }
    if (c->pio.polled && (memcmp(s->flags, t->flags, sizeof s->flags) || memcmp(s->debug, t->debug, sizeof s->debug)))
        return true;
    return pio_lines(c, t) != c->pio.lines;
}

static bool pio_settled(const pio_state *s) {
    return s->in == s->coming[0] && s->in == s->coming[1];
}

/* Cycles in which nothing but dividers will go on. Before NEVER: no machine will do anything. */
static uint64_t pio_quiet(const pio_state *s) {
    if (!pio_settled(s))
        return 0;
    uint64_t least = NEVER;
    for (uint32_t rest = s->awake; rest; rest &= rest - 1) {
        uint32_t wait = s->machine[__builtin_ctz(rest)].wait >> 8;
        least = wait < least ? wait : least;
    }
    return least;
}
static void pio_skips(pio_state *s, uint64_t cycles) {
    for (uint32_t rest = s->awake; rest; rest &= rest - 1)
        s->machine[__builtin_ctz(rest)].wait -= (uint32_t)cycles << 8;
    s->at += cycles;
}

static void pio_run(const chip *c, pio_state *s, uint64_t until) {
    while (s->at < until) {
        uint64_t quiet = pio_quiet(s);
        if (quiet >= until - s->at) {
            pio_skips(s, until - s->at);
            return;
        }
        pio_skips(s, quiet);
        pio_step(c, s);
    }
}

/* Whether the state is the same but for the time, as far as it decides what comes */
static bool pio_same(const pio_state *s, const pio_state *t) {
    if (s->awake != t->awake || memcmp(s->flags, t->flags, sizeof s->flags) || memcmp(s->out, t->out, sizeof s->out) ||
        memcmp(s->oe, t->oe, sizeof s->oe) || memcmp(s->debug, t->debug, sizeof s->debug))
        return false;
    for (uint32_t rest = s->awake; rest; rest &= rest - 1) {
        int n = __builtin_ctz(rest);
        if (memcmp(&s->machine[n], &t->machine[n], sizeof(machine)))
            return false;
    }
    return true;
}

/* Runs the copy on. It ends where something shows, or after `patience` steps, or in a loop. */
static void pio_ahead(chip *c) {
    pio_state *s = &c->pio.ahead, *mark = &c->pio.mark;
    c->pio.loop = 0;
    c->pio.tired = false;
    memcpy(mark, s, sizeof *mark);
    for (uint32_t steps = 1, next = 8;; steps++) {
        uint64_t quiet = pio_quiet(s);
        if (quiet == NEVER) {
            c->pio.loop = 1;
            break;
        }
        pio_skips(s, quiet);
        s->stirred = false;
        pio_step(c, s);
        if (pio_shows(c))
            break;
        if (s->stirred || steps == next) {
            /* What wakes somebody up is not a loop: his divider has its own place. */
            memcpy(mark, s, sizeof *mark);
            next = 2 * steps;
        } else if (pio_settled(s) && pio_same(s, mark)) {
            c->pio.loop = s->at - mark->at;
            break;
        }
        if (steps >= c->pio.patience) {
            c->pio.tired = true;
            break;
        }
    }
    wait_cycle(c, WAIT_PIO, c->pio.loop ? NEVER : s->at);
}

/* ------------------------------------------------- the machines and the chip */

/* What the pads bring, after INOVER */
static uint32_t pio_levels(const chip *c) {
    return ((c->io.seen ^ c->pio.inverted) & ~c->pio.low) | c->pio.high;
}

/* Pads that a program could look at. Those behind them have to say when something happens there. */
static uint32_t pio_eyes(const chip *c) {
    uint32_t all = 0;
    for (int b = 0; b < PIOS; b++) {
        const pio_registers *r = &c->pio.block[b];
        uint32_t eyes = 0;
        for (int i = 0; i < MACHINES_EACH; i++) {
            const machine *m = &c->pio.now.machine[MACHINES_EACH * b + i];
            uint32_t group = turn_left(low_bits(of_five_bits(r->shift[i])), r->pins[i] >> 15);
            uint32_t jump = r->exec[i] >> 24 & 31;
            if (!machine_works(c, &c->pio.now, MACHINES_EACH * b + i))
                continue;
            for (int k = 0; k <= 32; k++) {
                uint32_t instr = k < 32 ? r->code[k] : m->latched ? m->latch : 0;
                uint32_t op = instr >> 13, arg = instr >> 5 & 7;
                if (op == OP_JMP && arg == 6)
                    eyes |= BIT(jump);
                else if (op == OP_WAIT && (arg & 3) != 2)
                    eyes |= arg & 1 ? arg & 2 ? BIT((jump + instr) & 31) : group : BIT(instr & 31);
                else if ((op == OP_IN && !arg) || (op == OP_MOV && !(instr & 7)))
                    eyes |= group;
                else if ((op == OP_OUT && arg == 7) || (op == OP_MOV && arg == 4))
                    eyes = ~0u;
            }
        }
        all |= eyes << r->base;
    }
    return all;
}

/* The copy begins again from here. */
static void pio_plan(chip *c) {
    pio_state *s = &c->pio.now;
    s->coming[1] = pio_levels(c);
    c->pio.minded = c->pio.polled ? ALL_MACHINES : 0;
    for (uint32_t busy = c->dma.busy; busy; busy &= busy - 1) {
        uint32_t request = dma_request(&c->dma.channel[__builtin_ctz(busy)]);
        if (request < DREQ_PIO_END)
            c->pio.minded |= BIT(request / 8 * MACHINES_EACH + request % 4);
    }
    memcpy(&c->pio.ahead, s, sizeof *s);
    c->pio.patience = 256;
    pio_ahead(c);
}

/* What the machines have done reaches the pads, the core and the DMA. */
static void pio_tell(nh_part *p, chip *c) {
    pio_state *s = &c->pio.now;
    if (s->odd) {
        int n = s->odd >> 16 & 15;
        nh_fault(p, "machine %d of PIO%d executes 0x%04x, an instruction that is reserved, or undefined for its FIFO",
                 n % MACHINES_EACH, n / MACHINES_EACH, (unsigned)(s->odd & 0xffff));
        s->odd = c->pio.ahead.odd = 0;
    }
    for (int b = 0; b < PIOS; b++) {
        uint32_t other = (s->out[b] ^ c->pio.out[b]) | (s->oe[b] ^ c->pio.oe[b]);
        c->pio.out[b] = s->out[b];
        c->pio.oe[b] = s->oe[b];
        pads_out(p, c, other << c->pio.block[b].base & c->io.with[SIG_PIO0 + b]);
    }
    uint32_t lines = pio_lines(c, s), other = lines ^ c->pio.lines;
    c->pio.lines = lines;
    for (; other; other &= other - 1)
        irq_line(p, c, IRQ_PIO0_0 + __builtin_ctz(other), lines >> __builtin_ctz(other) & 1);
}

/* A pad that no program looks at has moved without a word to the machines. */
static void pio_blinks(chip *c) {
    pio_state *s = &c->pio.now;
    uint32_t levels = pio_levels(c);
    if (s->coming[1] != levels && c->cycle - c->pio.moved > 2)
        s->in = s->coming[0] = s->coming[1] = levels;
}

/* Brings the machines up to now. */
static void pio_look(nh_part *p, chip *c) {
    pio_state *s = &c->pio.now, *t = &c->pio.ahead;
    if (c->cycle <= s->at)
        return;
    if (c->cycle < t->at) {
        pio_run(c, s, c->cycle);
        return;
    }
    memcpy(s, t, sizeof *s);
    if (c->pio.loop) {
        s->at = c->cycle - (c->cycle - t->at) % c->pio.loop;
        pio_run(c, s, c->cycle);
        return;
    }
    bool late = s->at < c->cycle;
    pio_run(c, s, c->cycle);
    pio_tell(p, c);
    if (c->pio.polled) {
        c->pio.polled = c->pio.asked;
        c->pio.asked = false;
        late |= !c->pio.polled;
    }
    if (late || s->coming[1] != pio_levels(c)) {
        pio_plan(c);
        return;
    }
    c->pio.patience = c->pio.tired && c->pio.patience < BIT(16) ? 2 * c->pio.patience : 256;
    pio_ahead(c);
}

static void pio_due(nh_part *p, chip *c, int n) {
    (void)n;
    pio_look(p, c);
}

/* Something of the machines, or of what they see, has become another. */
static void pio_goes_on(nh_part *p, chip *c) {
    machines_look(c, &c->pio.now);
    pio_tell(p, c);
    pio_plan(c);
}
/* The same after a register that decides which pads the programs look at */
static void pio_changed(nh_part *p, chip *c) {
    machines_look(c, &c->pio.now);
    uint32_t eyes = pio_eyes(c), other = eyes ^ c->pio.eyes;
    c->pio.eyes = eyes;
    for (other &= BIT(PADS) - 1; other; other &= other - 1)
        pad_sort(c, __builtin_ctz(other));
    pio_tell(p, c);
    pio_plan(c);
}

static void pio_in(nh_part *p, chip *c) {
    pio_look(p, c);
    uint32_t bypass = 0;
    for (int b = 0; b < PIOS; b++)
        bypass |= c->pio.block[b].bypass;
    if (bypass) {
        c->pio.now.coming[1] = pio_levels(c);
        machines_look(c, &c->pio.now);
    }
    pio_plan(c);
}

static void pio_overrides(nh_part *p, chip *c, int pad, uint32_t how) {
    uint32_t bit = BIT(pad), was = pio_levels(c);
    c->pio.inverted = how == 1 ? c->pio.inverted | bit : c->pio.inverted & ~bit;
    c->pio.low = how == 2 ? c->pio.low | bit : c->pio.low & ~bit;
    c->pio.high = how == 3 ? c->pio.high | bit : c->pio.high & ~bit;
    if (pio_levels(c) != was && c->pio.eyes & bit)
        pio_in(p, c);
}

static wire pio_out(const chip *c, int b, int pad) {
    uint32_t n = (uint32_t)pad - c->pio.block[b].base;
    return n > 31 ? (wire){0} : (wire){c->pio.now.out[b] >> n & 1, c->pio.now.oe[b] >> n & 1};
}

static uint32_t pio_credits(const chip *c, uint32_t request) {
    int b = (int)request / 8, i = (int)request % 4;
    const machine *m = &c->pio.now.machine[MACHINES_EACH * b + i];
    return request & 4 ? m->rx : tx_deep(c->pio.block[b].shift[i]) - m->tx;
}

/* --------------------------------------------------------------- registers */

static void machine_flushes(machine *m) {
    m->tx_first = m->tx = m->rx_first = m->rx = 0;
}

/* SM_RESTART, DS table 1053: not X, Y, the OSR and where the machine is */
static void machine_restarts(const chip *c, pio_state *s, int n) {
    machine *m = &s->machine[n];
    if (s->awake >> n & 1)
        machine_sleeps(c, s, n);
    m->in = m->in_count = m->delay = 0;
    m->out_count = 32;
    m->raised = m->latched = m->forced = m->stalled = false;
    memset(m->stuck, 0, sizeof m->stuck);
}

static void pio_reset(nh_part *p, chip *c, int b) {
    pio_registers *r = &c->pio.block[b];
    pio_state *s = &c->pio.now;
    pio_look(p, c);
    memset(r, 0, sizeof *r);
    s->out[b] = s->oe[b] = s->debug[b] = 0;
    s->flags[b] = 0;
    for (int i = 0; i < MACHINES_EACH; i++) {
        int n = MACHINES_EACH * b + i;
        memset(&s->machine[n], 0, sizeof(machine));
        s->machine[n].out_count = 32;
        s->machine[n].slept = s->at;
        s->awake &= (uint16_t)~BIT(n);
        r->div[i] = BIT(16);
        r->exec[i] = 0x1f000;
        r->shift[i] = OUT_RIGHT | IN_RIGHT;
        r->pins[i] = 5u << 26;
    }
    pio_changed(p, c);
}

static uint32_t pio_fstat(const chip *c, int b) {
    uint32_t v = 0;
    for (int i = 0; i < MACHINES_EACH; i++) {
        const machine *m = &c->pio.now.machine[MACHINES_EACH * b + i];
        uint32_t shift = c->pio.block[b].shift[i];
        v |= ((uint32_t)(m->rx >= rx_deep(shift)) | (uint32_t)!m->rx << 8 | (uint32_t)(m->tx >= tx_deep(shift)) << 16 |
              (uint32_t)!m->tx << 24)
             << i;
    }
    return v;
}

static uint32_t pio_flevel(const chip *c, int b) {
    uint32_t v = 0;
    for (int i = 0; i < MACHINES_EACH; i++) {
        const machine *m = &c->pio.now.machine[MACHINES_EACH * b + i];
        v |= (uint32_t)(m->tx | m->rx << 4) << 8 * i;
    }
    return v;
}

static uint32_t rxf_read(nh_part *p, chip *c, int b, int i) {
    pio_state *s = &c->pio.now;
    machine *m = &s->machine[MACHINES_EACH * b + i];
    uint32_t shift = c->pio.block[b].shift[i], word = *rx_word(m, shift, m->rx_first);
    if (m->rx) {
        m->rx_first = (uint8_t)((m->rx_first + 1u) % rx_deep(shift));
        m->rx--;
    } else {
        s->debug[b] |= RXUNDER(i);
    }
    pio_goes_on(p, c);
    return word;
}

static uint32_t machine_read(const chip *c, int b, int i, uint32_t word) {
    const pio_registers *r = &c->pio.block[b];
    const machine *m = &c->pio.now.machine[MACHINES_EACH * b + i];
    switch (word) {
    case SM_CLKDIV:
        return r->div[i];
    case SM_EXECCTRL:
        return r->exec[i] | (m->forced ? EXEC_STALLED : 0);
    case SM_SHIFTCTRL:
        return r->shift[i];
    case SM_ADDR:
        return m->pc;
    case SM_INSTR:
        return r->code[m->pc];
    }
    return r->pins[i];
}

/* The words of a FIFO that is only registers, for the side that the machine leaves to the bus */
static uint32_t *putget(nh_part *p, chip *c, int b, uint32_t reg, bool write) {
    int i = (int)(reg - PIO_PUTGET) / 16;
    uint32_t shift = c->pio.block[b].shift[i] & (FJOIN_RX_PUT | FJOIN_RX_GET);
    if (shift != (write ? FJOIN_RX_GET : FJOIN_RX_PUT)) {
        nh_fault(p, "RXF%d_PUTGET%u of PIO%d is %s, which FJOIN_RX_PUT and FJOIN_RX_GET do not allow", i,
                 (unsigned)(reg - PIO_PUTGET) / 4 % 4, b, write ? "written" : "read");
        return NULL;
    }
    return &c->pio.now.machine[MACHINES_EACH * b + i].fifo[4 + (reg - PIO_PUTGET) / 4 % 4];
}

static uint32_t pio_lists(const chip *c, int b, uint32_t reg) {
    const pio_registers *r = &c->pio.block[b];
    uint32_t word = (reg - PIO_INTE0) / 4, k = word / 3;
    return word % 3 == 0   ? r->inte[k]
           : word % 3 == 1 ? r->intf[k]
                           : (pio_raw(c, &c->pio.now, b) & r->inte[k]) | r->intf[k];
}

/* Who reads such a register often waits for something: from then on the model wakes up when it changes, so that
 * the core need not read it again before. */
static void pio_polled(nh_part *p, chip *c) {
    c->pio.asked = true;
    if (!c->pio.polled) {
        c->pio.polled = true;
        pio_plan(c);
    }
    stays(p, c, NEVER);
}

static uint32_t pio_read(nh_part *p, chip *c, int b, uint32_t reg) {
    const pio_registers *r = &c->pio.block[b];
    const pio_state *s = &c->pio.now;
    pio_look(p, c);
    if (reg >= PIO_RXF0 && reg < PIO_IRQ)
        return rxf_read(p, c, b, (int)(reg - PIO_RXF0) / 4);
    if (reg >= PIO_CODE && reg < PIO_MACHINES)
        return 0; /* only for writing */
    if (reg >= PIO_MACHINES && reg < PIO_MACHINES_END) {
        uint32_t word = (reg - PIO_MACHINES) / 4;
        return machine_read(c, b, (int)(word / SM_WORDS), word % SM_WORDS);
    }
    if (reg >= PIO_PUTGET && reg < PIO_PUTGET + 64) {
        const uint32_t *word = putget(p, c, b, reg, false);
        return word ? *word : 0;
    }
    if (reg >= PIO_TXF0 && reg < PIO_RXF0)
        return 0;
    switch (reg) {
    case PIO_CTRL:
        return r->enabled;
    case PIO_IRQ_FORCE:
        return 0;
    case PIO_SYNC_BYPASS:
        return r->bypass;
    case PIO_PADOUT:
        return s->out[b];
    case PIO_PADOE:
        return s->oe[b];
    case PIO_CFGINFO:
        return PIO_VERSION << 28 | 32 << 16 | MACHINES_EACH << 8 | 4;
    case PIO_BASE:
        return r->base;
    }
    if (reg >= PIO_END)
        return no_register(p, "PIO", reg);
    pio_polled(p, c);
    switch (reg) {
    case PIO_FSTAT:
        return pio_fstat(c, b);
    case PIO_FDEBUG:
        return s->debug[b];
    case PIO_FLEVEL:
        return pio_flevel(c, b);
    case PIO_IRQ:
        return s->flags[b];
    case PIO_INTR:
        return pio_raw(c, s, b);
    }
    return pio_lists(c, b, reg);
}

static void machines_enable(chip *c, int b, uint32_t which) {
    pio_registers *r = &c->pio.block[b];
    pio_state *s = &c->pio.now;
    uint32_t gone = r->enabled & ~which;
    r->enabled = which;
    for (; gone; gone &= gone - 1) {
        int n = MACHINES_EACH * b + __builtin_ctz(gone);
        if (s->awake >> n & 1 && !machine_works(c, s, n))
            machine_sleeps(c, s, n);
    }
}

static void dividers_restart(chip *c, int b, uint32_t which) {
    pio_state *s = &c->pio.now;
    for (; which; which &= which - 1) {
        int n = MACHINES_EACH * b + __builtin_ctz(which);
        if (s->awake >> n & 1)
            machine_sleeps(c, s, n);
        s->machine[n].wait = 0;
        s->machine[n].slept = s->at;
    }
}

/* DS table 1053 */
static void pio_control(chip *c, int b, uint32_t value) {
    for (uint32_t which = value >> 4 & 15; which; which &= which - 1)
        machine_restarts(c, &c->pio.now, MACHINES_EACH * b + __builtin_ctz(which));
    dividers_restart(c, b, value >> 8 & 15);
    machines_enable(c, b, value & 15);
    for (int k = 0; k < 2 && PIO_VERSION; k++) {
        int other = (b + (k ? 1 : PIOS - 1)) % PIOS;
        uint32_t which = value >> (k ? 20 : 16) & 15, enabled = c->pio.block[other].enabled;
        if (c->held_blocks >> (R_PIO0 + other) & 1)
            continue;
        if (value & BIT(26))
            dividers_restart(c, other, which);
        if (value & BIT(24))
            enabled |= which;
        if (value & BIT(25))
            enabled &= ~which;
        machines_enable(c, other, enabled);
    }
}

static void forced(chip *c, int b, int i, uint16_t instr) {
    pio_state *s = &c->pio.now;
    machine *m = &s->machine[MACHINES_EACH * b + i];
    int n = MACHINES_EACH * b + i;
    pio_pins w[MACHINES_EACH] = {0};
    pio_flags flags = {0};
    bool latched = m->latched && !m->forced, raised = m->raised && !m->forced;
    uint16_t latch = m->latch;
    m->raised = m->forced = false;
    machine_does(c, s, b, i, &instr, &w[i], &flags);
    /* What OUT EXEC or MOV EXEC has left for the next tick stays, unless this one needs the same place. */
    if (latched && !m->latched)
        m->latched = true, m->latch = latch;
    m->raised |= raised && !m->forced;
    pins_join(c, s, b, w, BIT(i));
    flags_change(s, &flags);
    if (s->awake >> n & 1 && m->wait < 256)
        m->wait += machine_period(&c->pio.block[b], i);
}

static void machine_write(chip *c, int b, int i, uint32_t word, uint32_t value, how how) {
    pio_registers *r = &c->pio.block[b];
    pio_state *s = &c->pio.now;
    int n = MACHINES_EACH * b + i;
    switch (word) {
    case SM_CLKDIV:
        if (s->awake >> n & 1)
            machine_sleeps(c, s, n);
        else {
            uint8_t delay = s->machine[n].delay;
            machine_wakes(c, s, n);
            machine_sleeps(c, s, n);
            s->machine[n].delay = delay;
        }
        r->div[i] = put(r->div[i], value, how) & 0xffffff00u;
        break;
    case SM_EXECCTRL:
        r->exec[i] = put(r->exec[i], value, how) & ~EXEC_STALLED;
        break;
    case SM_SHIFTCTRL: {
        uint32_t was = r->shift[i], now = put(was, value, how) & SHIFT_BITS;
        if (now & (FJOIN_RX_PUT | FJOIN_RX_GET))
            now &= ~(FJOIN_RX | FJOIN_TX);
        if ((was ^ now) & (FJOIN_RX | FJOIN_TX | FJOIN_RX_PUT | FJOIN_RX_GET))
            machine_flushes(&s->machine[n]);
        r->shift[i] = now;
        break;
    }
    case SM_INSTR:
        forced(c, b, i, (uint16_t)put(0, value, how));
        break;
    case SM_PINCTRL:
        r->pins[i] = put(r->pins[i], value, how);
        break;
    }
}

static void txf_write(chip *c, int b, int i, uint32_t word) {
    const pio_registers *r = &c->pio.block[b];
    pio_state *s = &c->pio.now;
    int n = MACHINES_EACH * b + i;
    machine *m = &s->machine[n];
    if (m->tx >= tx_deep(r->shift[i])) {
        s->debug[b] |= TXOVER(i);
        return;
    }
    tx_put(m, r->shift[i], word);
    /* The refill comes with the next tick, and an OUT one later finds it done. */
    if (s->awake >> n & 1 && m->wait >= machine_period(r, i))
        autopull(r, i, m);
}

static void pio_write(nh_part *p, chip *c, int b, uint32_t reg, uint32_t value, how how) {
    pio_registers *r = &c->pio.block[b];
    pio_state *s = &c->pio.now;
    pio_look(p, c);
    pio_blinks(c);
    if (reg >= PIO_TXF0 && reg < PIO_RXF0) {
        txf_write(c, b, (int)(reg - PIO_TXF0) / 4, put(0, value, how));
        pio_goes_on(p, c);
        return;
    } else if (reg >= PIO_CODE && reg < PIO_MACHINES) {
        uint16_t *word = &r->code[(reg - PIO_CODE) / 4];
        *word = (uint16_t)put(0, value, how);
    } else if (reg >= PIO_MACHINES && reg < PIO_MACHINES_END) {
        uint32_t word = (reg - PIO_MACHINES) / 4;
        machine_write(c, b, (int)(word / SM_WORDS), word % SM_WORDS, value, how);
    } else if (reg >= PIO_PUTGET && reg < PIO_PUTGET + 64) {
        uint32_t *word = putget(p, c, b, reg, true);
        if (word)
            *word = put(*word, value, how);
    } else if (reg >= PIO_INTE0 && reg < PIO_END) {
        uint32_t word = (reg - PIO_INTE0) / 4;
        uint32_t *list = word % 3 ? &r->intf[word / 3] : &r->inte[word / 3];
        if (word % 3 < 2)
            *list = put(*list, value, how) & PIO_INT_BITS;
    } else {
        switch (reg) {
        case PIO_CTRL:
            pio_control(c, b, put(r->enabled, value, how));
            break;
        case PIO_FDEBUG:
            s->debug[b] &= ~value;
            break;
        case PIO_IRQ:
            s->flags[b] &= (uint8_t)~value;
            break;
        case PIO_IRQ_FORCE:
            s->flags[b] |= (uint8_t)put(0, value, how);
            break;
        case PIO_SYNC_BYPASS:
            r->bypass = put(r->bypass, value, how);
            break;
        case PIO_BASE:
            r->base = put(r->base, value, how) & 16;
            pads_out(p, c, c->io.with[SIG_PIO0 + b]);
            break;
        default:
            if (reg >= PIO_END)
                no_register(p, "PIO", reg);
        }
    }
    pio_changed(p, c);
}

static const block_kind pio_kind = {.read = pio_read, .write = pio_write, .reset = pio_reset};
