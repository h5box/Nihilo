/* fmac.c - the accelerator for filters. RM0440 chapter 18.
 *
 * The manual does not say how the products of 30 bits behind the point come into an accumulator of 22: they
 * are cut off, each for itself, and so is the result. That is what the reference values in ST's examples
 * for the STM32G431 come to, all of them. How long a result takes is not published either: a cycle for each
 * tap and some more is an estimate. The flags change at once, not three cycles later (18.4.6). */

enum {
    FMAC_X1BUFCFG = 0,
    FMAC_X2BUFCFG = 4,
    FMAC_YBUFCFG = 8,
    FMAC_PARAM = 0xc,
    FMAC_CR = 0x10,
    FMAC_SR = 0x14,
    FMAC_WDATA = 0x18,
    FMAC_RDATA = 0x1c,
};
enum { FMAC_LOAD_X1 = 1, FMAC_LOAD_X2, FMAC_LOAD_Y, FMAC_FIR = 8, FMAC_IIR };
#define FMAC_START BIT(31)
#define FMAC_BUFFER_BITS 0x0300ffffu
#define FMAC_RIEN BIT(0)
#define FMAC_WIEN BIT(1)
#define FMAC_DMAREN BIT(8)
#define FMAC_DMAWEN BIT(9)
#define FMAC_CLIPEN BIT(15)
#define FMAC_RESET BIT(16)
#define FMAC_CR_BITS 0x831fu
#define FMAC_YEMPTY BIT(0)
#define FMAC_X1FULL BIT(1)
#define FMAC_OVFL BIT(8)
#define FMAC_UNFL BIT(9)
#define FMAC_SAT BIT(10)
#define FMAC_OVERHEAD 4 /* cycles for each result beside those of its taps, an estimate */

static uint32_t fmac_function(const chip *c) {
    return c->fmac.param & FMAC_START ? c->fmac.param >> 24 & 127 : 0;
}

static uint32_t fmac_size(uint32_t buffer) {
    return buffer >> 8 & 255;
}

/* A word of a buffer, counted round in it */
static int16_t *fmac_word(chip *c, uint32_t buffer, uint32_t at) {
    uint32_t size = fmac_size(buffer);
    return &c->fmac.memory[((buffer & 255) + (size ? at % size : 0)) & 255];
}

static uint32_t fmac_status(const chip *c) {
    uint32_t size = fmac_size(c->fmac.x1), room = size > c->fmac.held ? size - c->fmac.held : 0;
    bool full = size && room < 1u << (c->fmac.x1 >> 24), empty = c->fmac.unread < 1u << (c->fmac.y >> 24);
    return c->fmac.errors | (full ? FMAC_X1FULL : 0) | (empty ? FMAC_YEMPTY : 0);
}

/* 18.3.8. That a sample is only asked for once the filter runs is an assumption: before, it would get lost. */
static void fmac_tell(nh_part *p, chip *c) {
    uint32_t cr = c->fmac.cr, sr = fmac_status(c);
    bool wants = fmac_function(c) >= FMAC_FIR && !(sr & FMAC_X1FULL), has = !(sr & FMAC_YEMPTY);
    irq_line(p, c, IRQ_FMAC, (wants && cr & FMAC_WIEN) || (has && cr & FMAC_RIEN) || sr >> 8 & cr >> 2 & 7);
    dma_ask(p, c, DMA_FMAC_WRITE, wants && cr & FMAC_DMAWEN);
    dma_ask(p, c, DMA_FMAC_READ, has && cr & FMAC_DMAREN);
}

/* The next result is begun once there are samples for it and room. */
static void fmac_begin(chip *c) {
    uint32_t taps = c->fmac.param & 255, back = c->fmac.param >> 8 & 255, function = fmac_function(c);
    if (function < FMAC_FIR || c->fmac.runs || c->fmac.held < taps || c->fmac.unread >= fmac_size(c->fmac.y))
        return;
    c->fmac.runs = true;
    wait_cycle(c, WAIT_FMAC, c->cycle + taps + (function == FMAC_IIR ? back : 0) + FMAC_OVERHEAD);
}

static void fmac_add(chip *c, int32_t *sum, int16_t a, int16_t b) {
    int32_t next = *sum + ((int32_t)a * b >> 8);
    if (next >= 1 << 25 || next < -(1 << 25)) {
        c->fmac.errors |= FMAC_SAT;
        next += next < 0 ? 1 << 26 : -(1 << 26);
    }
    *sum = next;
}

static void fmac_due(nh_part *p, chip *c, int n) {
    (void)n;
    uint32_t param = c->fmac.param, taps = param & 255, back = param >> 8 & 255;
    int32_t sum = 0;
    for (uint32_t k = 0; k < taps; k++)
        fmac_add(c, &sum, *fmac_word(c, c->fmac.x2, k), *fmac_word(c, c->fmac.x1, c->fmac.first + taps - 1 - k));
    if (fmac_function(c) == FMAC_IIR) {
        uint32_t size = fmac_size(c->fmac.y);
        for (uint32_t k = 1; k <= back; k++)
            fmac_add(c, &sum, *fmac_word(c, c->fmac.x2, taps + k - 1),
                     *fmac_word(c, c->fmac.y, c->fmac.next + size - k));
    }
    int64_t out = (int64_t)sum * (1 << (param >> 16 & 7)) >> 7;
    if (c->fmac.cr & FMAC_CLIPEN)
        out = out > INT16_MAX ? INT16_MAX : out < INT16_MIN ? INT16_MIN : out;
    *fmac_word(c, c->fmac.y, c->fmac.next) = (int16_t)(uint16_t)out;
    c->fmac.next = (c->fmac.next + 1) % fmac_size(c->fmac.y);
    c->fmac.unread++;
    c->fmac.first = (c->fmac.first + 1) % fmac_size(c->fmac.x1);
    c->fmac.held--;
    c->fmac.runs = false;
    wait_cycle(c, WAIT_FMAC, NEVER);
    fmac_begin(c);
    fmac_tell(p, c);
}

/* RESET in FMAC_CR: pointers, flags and FMAC_PARAM */
static void fmac_restart(chip *c) {
    c->fmac.param = c->fmac.errors = 0;
    c->fmac.first = c->fmac.held = c->fmac.next = c->fmac.unread = c->fmac.loaded = 0;
    c->fmac.runs = false;
    wait_cycle(c, WAIT_FMAC, NEVER);
}

static void fmac_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(&c->fmac, 0, sizeof c->fmac);
    fmac_restart(c);
}

static bool fmac_fits(nh_part *p, const char *name, uint32_t buffer) {
    if ((buffer & 255) + fmac_size(buffer) <= 256)
        return true;
    nh_fault(p, "the buffer %s of the FMAC reaches beyond its 256 words (RM 18.3.2)", name);
    return false;
}

/* START has been set. */
static bool fmac_possible(nh_part *p, const chip *c, uint32_t param) {
    uint32_t function = param >> 24 & 127, taps = param & 255, back = param >> 8 & 255;
    uint32_t x1 = c->fmac.x1, x2 = c->fmac.x2, y = c->fmac.y;
    if (function < FMAC_LOAD_X1 || function > FMAC_IIR || (function > FMAC_LOAD_Y && function < FMAC_FIR)) {
        nh_fault(p, "FMAC_PARAM has a reserved value in FUNC, %u (RM 18.4.4)", (unsigned)function);
        return false;
    }
    if (!fmac_fits(p, "X1", x1) || !fmac_fits(p, "X2", x2) || !fmac_fits(p, "Y", y))
        return false;
    if (function < FMAC_FIR)
        return true;
    bool iir = function == FMAC_IIR;
    if (taps < 2 || taps > (iir ? 64u : 127u) || (iir && (back < 1 || back > 63))) {
        nh_fault(
            p, "a filter of the FMAC takes from 2 to %u taps forwards, and from 1 to 63 back if it is IIR (RM 18.3.6)",
            iir ? 64u : 127u);
        return false;
    }
    if (fmac_size(x1) < taps) {
        nh_fault(p, "the buffer X1 of the FMAC has room for %u samples, but its filter has %u taps (RM 18.4.1)",
                 (unsigned)fmac_size(x1), (unsigned)taps);
        return false;
    }
    if (fmac_size(y) < (iir ? back : 1)) {
        nh_fault(p, "the buffer Y of the FMAC has room for %u results, but its filter needs %u (RM 18.4.3)",
                 (unsigned)fmac_size(y), (unsigned)(iir ? back : 1));
        return false;
    }
    if ((c->fmac.cr & FMAC_DMAWEN && x1 >> 24) || (c->fmac.cr & FMAC_DMAREN && y >> 24))
        nh_fault(p, "the watermark of the FMAC has to be 1 with DMA (RM 18.4.1 and 18.4.3)");
    return true;
}

static void fmac_start(nh_part *p, chip *c, uint32_t param) {
    if (!(param & FMAC_START)) {
        if (!(c->fmac.param & FMAC_START))
            c->fmac.param = param;
        c->fmac.param &= ~FMAC_START;
        c->fmac.runs = false;
        wait_cycle(c, WAIT_FMAC, NEVER);
        return;
    }
    if (c->fmac.param & FMAC_START || !fmac_possible(p, c, param))
        return;
    c->fmac.param = param;
    c->fmac.loaded = 0;
    if (fmac_function(c) >= FMAC_FIR) {
        /* 18.3.9: the first result of an IIR filter lies behind those that it looks back at. */
        uint32_t size = fmac_size(c->fmac.y);
        c->fmac.next = fmac_function(c) == FMAC_IIR ? (param >> 8 & 255) % size : 0;
        c->fmac.unread = 0;
        fmac_begin(c);
    }
}

static void fmac_sample(chip *c, uint32_t value) {
    uint32_t function = fmac_function(c), all = c->fmac.param & 255, at = c->fmac.loaded;
    if (!function)
        return;
    if (function >= FMAC_FIR) {
        if (c->fmac.held >= fmac_size(c->fmac.x1)) {
            c->fmac.errors |= FMAC_OVFL;
            return;
        }
        *fmac_word(c, c->fmac.x1, c->fmac.first + c->fmac.held++) = (int16_t)(uint16_t)value;
        fmac_begin(c);
        return;
    }
    if (function == FMAC_LOAD_X2)
        all += c->fmac.param >> 8 & 255;
    uint32_t buffer = function == FMAC_LOAD_X1 ? c->fmac.x1 : function == FMAC_LOAD_X2 ? c->fmac.x2 : c->fmac.y;
    *fmac_word(c, buffer, at) = (int16_t)(uint16_t)value;
    if (++c->fmac.loaded < all)
        return;
    c->fmac.param &= ~FMAC_START;
    if (function == FMAC_LOAD_X1) {
        uint32_t size = fmac_size(c->fmac.x1);
        c->fmac.first = 0;
        c->fmac.held = all < size ? all : size;
    }
}

static uint32_t fmac_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = 0;
    switch (reg & ~3u) {
    case FMAC_X1BUFCFG:
        word = c->fmac.x1;
        break;
    case FMAC_X2BUFCFG:
        word = c->fmac.x2;
        break;
    case FMAC_YBUFCFG:
        word = c->fmac.y;
        break;
    case FMAC_PARAM:
        word = c->fmac.param;
        break;
    case FMAC_CR:
        word = c->fmac.cr;
        break;
    case FMAC_SR:
        stays(p, c, c->fmac.runs ? c->due[WAIT_FMAC] : NEVER);
        word = fmac_status(c);
        break;
    case FMAC_WDATA: /* write only */
        break;
    case FMAC_RDATA: {
        uint32_t size = fmac_size(c->fmac.y);
        word = (uint16_t)*fmac_word(c, c->fmac.y, c->fmac.next + size - c->fmac.unread);
        if (c->fmac.unread) {
            c->fmac.unread--;
            fmac_begin(c);
        } else {
            c->fmac.errors |= FMAC_UNFL;
        }
        fmac_tell(p, c);
        break;
    }
    default:
        no_register(p, "FMAC", reg);
        break;
    }
    return word >> 8 * (reg & 3) & lanes(bytes);
}

static void fmac_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    bool data = reg == FMAC_WDATA; /* DMA brings halves of a word, as in ST's library. */
    if (bytes != 4 && !(data && bytes == 2)) {
        nh_fault(p, "the FMAC is written by %d bytes, but only takes words (RM 18.4)", bytes);
        return;
    }
    if (c->fmac.param & FMAC_START && (reg == FMAC_X1BUFCFG || reg == FMAC_YBUFCFG)) {
        nh_fault(p, "a buffer of the FMAC can only be changed while START in FMAC_PARAM is 0 (RM 18.4.1)");
        return;
    }
    switch (reg) {
    case FMAC_X1BUFCFG:
        c->fmac.x1 = value & FMAC_BUFFER_BITS;
        break;
    case FMAC_X2BUFCFG:
        c->fmac.x2 = value & 0xffff;
        break;
    case FMAC_YBUFCFG:
        c->fmac.y = value & FMAC_BUFFER_BITS;
        break;
    case FMAC_PARAM:
        fmac_start(p, c, value);
        break;
    case FMAC_CR:
        c->fmac.cr = value & FMAC_CR_BITS;
        if (value & FMAC_RESET)
            fmac_restart(c);
        break;
    case FMAC_SR:
    case FMAC_RDATA: /* read only */
        break;
    case FMAC_WDATA:
        fmac_sample(c, value);
        break;
    default:
        no_register(p, "FMAC", reg);
        return;
    }
    fmac_tell(p, c);
}

static const block_kind fmac_kind = {.read = fmac_read, .write = fmac_write, .reset = fmac_reset};
