/* coprocessor.c - what the Cortex-M33 has beside it: the way to the pins without the bus (DS 3.6.1) and the unit for
 * double precision (DS 3.6.2). The one for redundancy (DS 3.6.3) is missing.
 *
 * The datasheet says what each instruction of the unit is for and which registers it writes. How the numbers lie
 * in there follows from the sequences of the maker's SDK (hardware_dcp, dcp_canned.inc.S), which only calculate
 * right if the mantissa of an operand is Q62, a product Q60 and so on. Not published, and chosen here:
 *  - the two tables for 1/y and 1/sqrt(x). These have eight bits, enough for every sequence that rounds
 *    correctly to do so; the last bits of those called `fast` may differ from the chip.
 *  - the exponent of a number in single precision, which has the bias of double precision here, and where
 *    REFD shows the state of the comparison. Only one who looks into saved registers would notice.
 *  - what a NaN is converted to: 0 as an integer, and as a number the NaN that Arm calls the default one.
 */

#define DOUBLE_BIAS 1023
#define SINGLE_REBIAS (DOUBLE_BIAS - 127)
enum { IS_NAN = 1, IS_INF = 2, IS_ZERO = 4, IS_MINUS = 8 }; /* bits 28 to 31 of RXVD, REFD */
enum { SAME, LESS, MORE };

/* 2^52 + 2^32: added to an integer of 32 bits this has its last bit in a fixed place. */
#define ALIGNER ((1ull << 52) + (1ull << 32))

/* DS 3.6.2.1: subnormal numbers count as zeros, which the SDK relies on. */
static unpacked unpack(bool minus, uint32_t exponent, uint32_t most, uint64_t fraction, uint32_t rebias) {
    unpacked x = {.flags = minus ? IS_MINUS : 0};
    if (!exponent) {
        x.flags |= IS_ZERO;
        return x;
    }
    if (exponent == most)
        x.flags |= fraction ? IS_NAN : IS_INF;
    x.exponent = (int32_t)(exponent + (exponent == most && rebias ? 2047 - most : rebias));
    x.mantissa = 1ull << 62 | fraction;
    return x;
}
static unpacked unpack_double(uint64_t v) {
    return unpack(v >> 63, v >> 52 & 0x7ff, 0x7ff, (v & 0xfffffffffffffull) << 10, 0);
}
static unpacked unpack_single(uint32_t v) {
    return unpack(v >> 31, v >> 23 & 0xff, 0xff, (uint64_t)(v & 0x7fffff) << 39, SINGLE_REBIAS);
}
static unpacked unpack_integer(uint64_t v) {
    return (unpacked){.mantissa = v << 10, .exponent = DOUBLE_BIAS + 52};
}

/* A shift that remembers in the last bit whether something fell out */
static uint64_t jam(uint64_t v, unsigned by) {
    return by ? v >> by | (v << (64 - by) != 0) : v;
}

static void compare(doubler *d) {
    const unpacked *x = &d->x, *y = &d->y;
    int32_t apart = x->exponent - y->exponent;
    d->order = apart                        ? (apart < 0 ? LESS : MORE)
               : x->mantissa == y->mantissa ? SAME
               : x->mantissa < y->mantissa  ? LESS
                                            : MORE;
    apart = apart < 0 ? -apart : apart;
    d->shift = (uint8_t)(apart > 63 ? 63 : apart);
}

static void add(doubler *d, bool subtract) {
    const unpacked *more = d->order == LESS ? &d->y : &d->x, *less = d->order == LESS ? &d->x : &d->y;
    uint64_t small = jam(less->mantissa, d->shift);
    bool differ = ((d->x.flags ^ d->y.flags) & IS_MINUS) != 0;
    uint64_t sum = differ != subtract ? more->mantissa - small : more->mantissa + small;
    d->x.exponent = more->exponent;
    d->x.mantissa = sum;
}

static void normalise(unpacked *x) {
    if (!x->mantissa)
        return;
    int by = __builtin_clzll(x->mantissa) - 1;
    x->mantissa = by < 0 ? jam(x->mantissa, 1) : x->mantissa << by;
    x->exponent -= by;
}

/* To the nearest, and between two to the even one; `last` is the last bit that stays. */
static void round_at(unpacked *x, int last) {
    normalise(x);
    uint64_t unit = 1ull << last, rest = x->mantissa & (unit - 1);
    x->mantissa -= rest;
    if (rest > unit / 2 || (rest == unit / 2 && x->mantissa & unit))
        x->mantissa += unit;
    normalise(x);
}

/* The sum with ALIGNER to an integer. What is cut off goes towards the zero of the number that was added. */
static void round_integer(unpacked *x, bool nearest) {
    normalise(x);
    int last = 62 - (x->exponent - DOUBLE_BIAS);
    if (last <= 0 || last > 62)
        return;
    if (nearest) {
        round_at(x, last);
        return;
    }
    uint64_t rest = x->mantissa & ((1ull << last) - 1);
    x->mantissa -= rest;
    if (rest && x->flags & IS_MINUS)
        x->mantissa += 1ull << last;
    normalise(x);
}

static uint32_t to_integer(const doubler *d, bool is_signed) {
    const unpacked *x = &d->x;
    int64_t least = is_signed ? INT32_MIN : 0, most = is_signed ? INT32_MAX : UINT32_MAX, v;
    bool minus = x->flags & IS_MINUS;
    int e = x->exponent - DOUBLE_BIAS;
    if (x->flags & IS_NAN)
        return 0;
    if (e > 61) {
        v = minus ? least : most;
    } else {
        v = e < 0 ? 0 : (int64_t)(x->mantissa >> (62 - e));
        v = (minus && d->order == MORE ? -v : v) - (int64_t)ALIGNER;
    }
    return (uint32_t)(v < least ? least : v > most ? most : v);
}

/* What kind of result an operation has, by the kinds of its operands; the rest is in x. */
typedef enum { ADDITION, SUBTRACTION, PRODUCT, QUOTIENT, ROOT, ITSELF } operation;
static uint32_t result_flags(const doubler *d, operation o) {
    uint32_t x = d->x.flags, y = d->y.flags, zero = d->x.mantissa ? 0 : IS_ZERO;
    if (o >= ROOT) {
        bool wrong = o == ROOT && x & IS_MINUS && !(x & (IS_ZERO | IS_NAN));
        return wrong ? IS_NAN : x | zero;
    }
    if ((x | y) & IS_NAN)
        return IS_NAN;
    if (o == PRODUCT || o == QUOTIENT) { /* the instruction before has made the sign of x that of the result */
        uint32_t by = o == PRODUCT ? y : (y & IS_INF ? IS_ZERO : 0) | (y & IS_ZERO ? IS_INF : 0);
        uint32_t kind = (x | by) & (IS_INF | IS_ZERO);
        return kind == (IS_INF | IS_ZERO) ? IS_NAN : (x & IS_MINUS) | kind;
    }
    y ^= o == SUBTRACTION ? IS_MINUS : 0;
    bool same = !((x ^ y) & IS_MINUS);
    if (x & y & IS_INF && !same)
        return IS_NAN;
    if (x & IS_INF || y & IS_INF)
        return (x & IS_INF ? x : y) & (IS_INF | IS_MINUS);
    if (zero)
        return IS_ZERO | (same ? x & IS_MINUS : 0);
    return (d->order == LESS ? y : x) & IS_MINUS;
}

/* Too small a number becomes 0 and too large a one infinite. */
static uint64_t pack(const doubler *d, operation o, int32_t rebias, int32_t most, int places) {
    uint32_t flags = result_flags(d, o);
    int32_t e = d->x.exponent - rebias;
    uint64_t minus = (uint64_t)(flags >> 3 & 1) * ((uint64_t)most + 1) << places;
    if (flags & IS_NAN)
        return (2 * (uint64_t)most + 1) << (places - 1);
    if (flags & IS_ZERO || (e <= 0 && !(flags & IS_INF)))
        return minus;
    if (flags & IS_INF || e >= most)
        return minus | (uint64_t)most << places;
    return minus | (uint64_t)e << places | (d->x.mantissa >> (62 - places) & ((1ull << places) - 1));
}
static uint64_t pack_double(const doubler *d, operation o) {
    return pack(d, o, 0, 0x7ff, 52);
}
static uint32_t pack_single(const doubler *d, operation o) {
    return (uint32_t)pack(d, o, SINGLE_REBIAS, 0xff, 23);
}

/* Z, C and V as after a comparison of floating-point numbers, and in N whether the unit is engaged */
static uint32_t comparison(const doubler *d) {
    uint32_t x = d->x.flags, y = d->y.flags, zcv;
    bool minus = x & IS_MINUS;
    if ((x | y) & IS_NAN)
        zcv = 1;
    else if (x & y & IS_ZERO)
        zcv = 6;
    else if ((x ^ y) & IS_MINUS)
        zcv = minus ? 0 : 2;
    else
        zcv = d->order == SAME ? 6 : (d->order == MORE) != minus ? 2 : 0;
    return (uint32_t)d->engaged << 31 | zcv << 28;
}

/* About 2^31 / Y, for the Y between 1 and 2 of a mantissa, and 2^31 / sqrt(X) for X between 1 and 4 */
static uint32_t reciprocal(uint64_t mantissa) {
    uint32_t piece = mantissa >> 55 & 127;
    return (uint32_t)((1ull << 39) / (257 + 2 * piece));
}
static uint32_t reciprocal_root(uint64_t mantissa) {
    double middle = ((double)(mantissa >> 56) + 0.5) / 64;
    return (uint32_t)(0x80000000u / sqrt(middle < 1 ? 1 : middle));
}

/* Mantissa of a product, quotient or root that the core has calculated; `more` goes to the exponent. */
static void combine(doubler *d, uint64_t mantissa, int32_t exponent) {
    d->x.mantissa = mantissa;
    d->x.exponent = exponent;
    d->x.flags ^= d->y.flags & IS_MINUS;
}

/* DS table 115 */
static bool doubler_does(doubler *d, uint32_t what) {
    d->engaged = true;
    switch (what) { /* opc1, CRm, opc2 */
    case 0x000:
        *d = (doubler){0};
        return true;
    case 0x010:
        compare(d);
        return true;
    case 0x110:
    case 0x111:
        add(d, what & 1);
        return true;
    case 0x210:
        /* Half the exponent, for which it has to be even without its bias */
        d->x.mantissa <<= !(d->x.exponent & 1);
        d->x.exponent = (d->x.exponent + 1) >> 1;
        return true;
    case 0x820:
        normalise(&d->x);
        return true;
    case 0x821:
        round_at(&d->x, 62 - 23);
        return true;
    case 0x801:
        round_at(&d->x, 62 - 52);
        return true;
    case 0x802:
    case 0x803:
        round_integer(&d->x, what & 1);
        return true;
    }
    return false;
}

/* DS table 114 */
static bool doubler_takes(doubler *d, uint32_t what, uint32_t low, uint32_t high) {
    uint64_t both = (uint64_t)high << 32 | low;
    unpacked *x = &d->x, *y = &d->y;
    d->engaged = true;
    switch (what) { /* opc1, CRm */
    case 0x00:
        x->mantissa = both;
        return true;
    case 0x01:
        y->mantissa = both;
        return true;
    case 0x02:
        *x = (unpacked){x->mantissa, (int32_t)(low << 18) >> 18, low >> 28};
        *y = (unpacked){y->mantissa, (int32_t)(high << 18) >> 18, high >> 28};
        d->shift = low >> 14 & 63;
        d->order = low >> 20 & 3;
        d->engaged = low >> 22 & 1;
        return true;
    case 0x10:
        *x = unpack_double(both);
        return true;
    case 0x11:
        *y = unpack_double(both);
        return true;
    case 0x12:
        *x = unpack_single(low);
        *y = unpack_single(high);
        return true;
    case 0x20:
        x->mantissa = (x->mantissa & ~1ull) | (both != 0);
        return true;
    case 0x30: /* Q60 of a product, as for 0xa0 */
        combine(d, both | (x->mantissa & 1), x->exponent + y->exponent - DOUBLE_BIAS + 2);
        return true;
    case 0xa0:
        combine(d, both, x->exponent + y->exponent - DOUBLE_BIAS + 2);
        return true;
    case 0x40: /* Q57 of a quotient */
        combine(d, both, x->exponent - y->exponent + DOUBLE_BIAS + 5);
        return true;
    case 0xb0: /* Q61 */
        combine(d, both, x->exponent - y->exponent + DOUBLE_BIAS + 1);
        return true;
    case 0x50: /* Q60 of a root */
    case 0xc0: /* Q61 */
        x->mantissa = both;
        x->exponent += DOUBLE_BIAS - 512 + (what == 0x50 ? 2 : 1);
        return true;
    case 0x60:
        *x = unpack_integer(ALIGNER + low);
        *y = unpack_integer(ALIGNER);
        return true;
    case 0x70:
        *x = unpack_integer(ALIGNER + (uint64_t)(int32_t)low);
        *y = unpack_integer(ALIGNER);
        return true;
    case 0x80:
        *x = unpack_double(both);
        *y = unpack_integer(ALIGNER);
        return true;
    case 0x92:
        *x = unpack_single(low);
        *y = unpack_integer(ALIGNER);
        return true;
    }
    return false;
}

/* DS table 116: `ends` for those that finish a sequence, unless they only peek */
static bool doubler_gives(doubler *d, uint32_t what, uint64_t *v, bool *ends) {
    const unpacked *x = &d->x, *y = &d->y;
    uint32_t opc1 = what >> 4;
    *ends = false;
    switch (what & 15) { /* CRm */
    case 4:
        *v = x->mantissa >> opc1;
        return true;
    case 5:
        *v = y->mantissa >> opc1;
        return true;
    case 0:
        *ends = true;
        if (!(opc1 & 1) || opc1 > 11)
            return false;
        *v = pack_double(d, (operation)(opc1 / 2));
        return true;
    }
    switch (what) { /* opc1, CRm */
    case 0x08:
        *v = x->mantissa;
        return true;
    case 0x09:
        *ends = true;
        *v = y->mantissa;
        return true;
    case 0x0a:
        *v = (x->exponent & 0x3fff) | (uint32_t)d->shift << 14 | (uint32_t)d->order << 20 | (uint32_t)d->engaged << 22 |
             x->flags << 28 | (uint64_t)((uint32_t)(y->exponent & 0x3fff) | y->flags << 28) << 32;
        return true;
    case 0x11:
        *v = x->mantissa >> 32 | y->mantissa >> 32 << 32;
        return true;
    case 0x21:
        *v = reciprocal(y->mantissa) | y->mantissa >> 31 << 32;
        return true;
    case 0x41:
        *v = reciprocal_root(x->mantissa) | x->mantissa >> 32 << 32;
        return true;
    }
    return false;
}
static bool doubler_gives_one(const doubler *d, uint32_t what, uint32_t *v) {
    switch (what) { /* CRm, opc2 */
    case 0x00:      /* the version, in the lower bits, is not published */
        *v = d->x.flags << 28;
        return true;
    case 0x01:
        *v = comparison(d);
        return true;
    case 0x30:
    case 0x31:
        *v = to_integer(d, what == 0x30);
        return true;
    }
    if (what < 0x20 || what > 0x25)
        return false;
    *v = pack_single(d, (operation)(what & 7));
    return true;
}

/* ------------------------------------------------------------------ pins */

/* DS 3.6.1.6: opc1 chooses between OUT and what sets, clears and flips it, CRm the register. Each does what
 * the same access to SIO would do. */
static uint32_t pins_register(uint32_t crm, uint32_t kind) {
    static const uint8_t order[4] = {0, 3, 1, 2}; /* as they lie in SIO: value, set, clear, XOR */
    return (crm & 4 ? GPIO_OE : GPIO_OUT) + 8 * order[kind] + 4 * (crm & 1);
}
static bool pins_take(nh_part *p, chip *c, uint32_t opc1, uint32_t crm, bool pair, uint32_t low, uint32_t high) {
    uint32_t kind = opc1 & 3, reg = pins_register(crm, kind);
    if (crm & ~5u || (pair && crm & 1))
        return false;
    if (opc1 < 4) {
        sio_write(p, c, 0, reg, low, PUT);
        if (pair)
            sio_write(p, c, 0, reg + 4, high, PUT);
        return true;
    }
    if (crm & 1 || opc1 > 11)
        return false;
    if (opc1 >= 8) { /* one register, by its number */
        if (high > 1)
            return false;
        sio_write(p, c, 0, reg + 4 * high, low, PUT);
        return true;
    }
    if (!kind) {
        if (!pair)
            return false;
        reg = pins_register(crm, high & 1 ? 2 : 3);
        high = 1;
    }
    if (low > 63)
        nh_note(p, "an instruction for pin %u, which does not exist", (unsigned)low);
    else if (!pair || high & 1)
        sio_write(p, c, 0, reg + 4 * (low >> 5), BIT(low & 31), PUT);
    return true;
}
static bool pins_give(nh_part *p, chip *c, uint32_t opc1, uint32_t crm, bool pair, uint64_t *v) {
    uint32_t reg = crm & 8 ? GPIO_IN : crm & 4 ? GPIO_OE : GPIO_OUT;
    if (opc1 || crm & 2 || crm > 9 || (pair && crm & 1))
        return false;
    *v = sio_read(p, c, 0, reg + 4 * (crm & 1));
    if (pair)
        *v |= (uint64_t)sio_read(p, c, 0, reg + 4) << 32;
    return true;
}

/* ------------------------------------------------------- the instructions */

/* DS 3.6.2: number 5 is the unit of the state that is not secure, for one who saves its registers. */
enum { PINS_PORT = 0, DOUBLES_PORT = 4, OTHER_DOUBLES_PORT = 5 };

static bool coprocessor_does(nh_part *p, void *state, uint32_t w) {
    chip *c = state;
    uint32_t *r = c->core.cpu.x, which = w >> 8 & 7, t = w >> 12 & 15, t2 = w >> 16 & 15, crm = w & 15;
    doubler *d = &c->doubler[which == OTHER_DOUBLES_PORT];
    bool pair = !(w >> 25 & 1), gives = w >> 20 & 1, second = w >> 28 & 1, ends = false, known;
    uint32_t opc1 = pair ? w >> 4 & 15 : w >> 21 & 7, opc2 = w >> 5 & 7;
    uint64_t v = 0;
    c->replan = true;
    if (second && !(gives && which != PINS_PORT)) /* only reading has a second form, which peeks */
        return false;
    if (!pair && !(w >> 4 & 1)) /* CDP has four bits here, and names registers that nobody uses */
        return which != PINS_PORT && !(w & 0xff000) && doubler_does(d, (w >> 20 & 15) << 8 | crm << 4 | opc2);
    if (!pair && t2)
        return false;
    if (which == PINS_PORT && !pair && opc2)
        return false;
    if (!gives) {
        if (which == PINS_PORT)
            return pins_take(p, c, opc1, crm, pair, r[t], pair ? r[t2] : 0);
        return pair && doubler_takes(d, opc1 << 4 | crm, r[t], r[t2]);
    }
    if (which == PINS_PORT) {
        known = pins_give(p, c, opc1, crm, pair, &v);
    } else if (pair) {
        known = doubler_gives(d, opc1 << 4 | crm, &v, &ends);
    } else {
        uint32_t one = 0;
        known = !opc1 && doubler_gives_one(d, crm << 4 | opc2, &one);
        v = one;
        ends = true;
    }
    if (!known)
        return false;
    d->engaged = d->engaged && !(ends && !second);
    if (t == 15)
        nh_cortex_flags(c, (uint32_t)v);
    else
        r[t] = (uint32_t)v;
    if (pair)
        r[t2] = (uint32_t)(v >> 32);
    return true;
}
