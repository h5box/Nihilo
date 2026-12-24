/* cordic.c - the coprocessor for angles, moduli, hyperbolic functions, logarithm and root. RM chapter 17.
 *
 * It counts as the chip does, one step of the algorithm after the other, but with more digits: ST does not
 * publish the registers in between, so the last bits differ, by the 2^-20 of the note at table 118. The
 * wait states of a core that reads the result too early are missing, 15 cycles at the most. */

enum { CORDIC_CSR = 0, CORDIC_WDATA = 4, CORDIC_RDATA = 8 };
#define CORDIC_IEN BIT(16)
#define CORDIC_DMAREN BIT(17)
#define CORDIC_DMAWEN BIT(18)
#define CORDIC_NRES BIT(19)
#define CORDIC_NARGS BIT(20)
#define CORDIC_RESSIZE BIT(21)
#define CORDIC_ARGSIZE BIT(22)
#define CORDIC_RRDY BIT(31)
#define CORDIC_BITS 0x007f07ffu

enum { F_COS, F_SIN, F_PHASE, F_MODULUS, F_ATAN, F_COSH, F_SINH, F_ATANH, F_LN, F_SQRT };

/* atan(2^-i) / pi for i from 0 on, and atanh(2^-i) for i from 1 on. Behind them both are straight lines. */
enum { ANGLES = 28 };
static const double circular[ANGLES] = {
    0x1p-2,
    0x1.2e4051d9df308p-3,
    0x1.3f670b6bdc73dp-4,
    0x1.4444750777668p-5,
    0x1.4586a1872c4d7p-6,
    0x1.45d7e15904628p-7,
    0x1.45ec3cb8504c5p-8,
    0x1.45f15447510acp-9,
    0x1.45f29a368619bp-10,
    0x1.45f2ebb30ab38p-11,
    0x1.45f30012374f7p-12,
    0x1.45f3052a032dcp-13,
    0x1.45f3066ff630dp-14,
    0x1.45f306c172f24p-15,
    0x1.45f306d5d222bp-16,
    0x1.45f306dae9eedp-17,
    0x1.45f306dc2fe1dp-18,
    0x1.45f306dc815e9p-19,
    0x1.45f306dc95bdcp-20,
    0x1.45f306dc9ad59p-21,
    0x1.45f306dc9c1b8p-22,
    0x1.45f306dc9c6d0p-23,
    0x1.45f306dc9c816p-24,
    0x1.45f306dc9c867p-25,
    0x1.45f306dc9c87cp-26,
    0x1.45f306dc9c881p-27,
    0x1.45f306dc9c882p-28,
    0x1.45f306dc9c883p-29,
};
static const double hyperbolic[ANGLES - 1] = {
    0x1.193ea7aad030bp-1,
    0x1.058aefa811452p-2,
    0x1.015891c9eaef7p-3,
    0x1.005588ad375adp-4,
    0x1.001558891aee2p-5,
    0x1.000555888ad1dp-6,
    0x1.000155588891bp-7,
    0x1.000055558888bp-8,
    0x1.0000155558889p-9,
    0x1.0000055555889p-10,
    0x1.0000015555589p-11,
    0x1.0000005555559p-12,
    0x1.0000001555556p-13,
    0x1.0000000555555p-14,
    0x1.0000000155555p-15,
    0x1.0000000055555p-16,
    0x1.0000000015555p-17,
    0x1.0000000005555p-18,
    0x1.0000000001555p-19,
    0x1.0000000000555p-20,
    0x1.0000000000155p-21,
    0x1.0000000000055p-22,
    0x1.0000000000015p-23,
    0x1.0000000000005p-24,
    0x1.0000000000001p-25,
    0x1p-26,
    0x1p-27,
};
#define PER_PI 0.31830988618379067

typedef struct vector {
    double x, y, z;
} vector;

/* `steps` steps that turn the angle z to 0, or y if `to_axis`; the length is that from before. */
static vector circle(vector v, int steps, bool to_axis) {
    double stretch = 1, t = 1;
    for (int i = 0; i < steps; i++, t /= 2) {
        double angle = i < ANGLES ? circular[i] : t * PER_PI;
        double d = (to_axis ? v.y < 0 : v.z >= 0) ? 1 : -1;
        v = (vector){v.x - d * v.y * t, v.y + d * v.x * t, v.z - d * angle};
        stretch *= 1 + t * t;
    }
    stretch = 1 / sqrt(stretch);
    v.x *= stretch;
    v.y *= stretch;
    return v;
}

/* The same along a hyperbola. Steps 4, 13 and 40 are done twice, or it would not converge. */
static vector hyperbola(vector v, int steps, bool to_axis) {
    double stretch = 1, t = 0.5;
    int again = 4;
    for (int n = 0, i = 1; n < steps; n++) {
        double angle = i < ANGLES ? hyperbolic[i - 1] : t;
        double d = (to_axis ? v.y < 0 : v.z >= 0) ? 1 : -1;
        v = (vector){v.x + d * v.y * t, v.y + d * v.x * t, v.z - d * angle};
        stretch *= 1 - t * t;
        if (i == again)
            again = 3 * i + 1;
        else
            i++, t /= 2;
    }
    stretch = 1 / sqrt(stretch);
    v.x *= stretch;
    v.y *= stretch;
    return v;
}

static double from_q31(uint32_t v) {
    return (double)(int32_t)v / 2147483648.0;
}
static uint32_t to_q31(double v) {
    double scaled = floor(v * 2147483648.0 + 0.5);
    return scaled >= 2147483647.0 ? 0x7fffffffu : scaled <= -2147483648.0 ? 0x80000000u : (uint32_t)(int32_t)scaled;
}

/* What 17.3.2 allows for a function: SCALE, and the first argument as it is written */
typedef struct domain {
    uint8_t lowest, highest;
    double from, to;
} domain;
/* clang-format off */
static const domain domains[] = {
    [F_COS] = {0, 0, -1, 1}, [F_SIN] = {0, 0, -1, 1}, [F_PHASE] = {0, 0, -1, 1}, [F_MODULUS] = {0, 0, -1, 1},
    [F_ATAN] = {0, 7, -1, 1}, [F_COSH] = {1, 1, -0.559, 0.559}, [F_SINH] = {1, 1, -0.559, 0.559},
    [F_ATANH] = {1, 1, -0.403, 0.403}, [F_LN] = {1, 4, 0.0535, 0.875}, [F_SQRT] = {0, 2, 0.027, 0.875},
};
/* clang-format on */

static void cordic_compute(nh_part *p, chip *c) {
    uint32_t csr = c->cordic.csr;
    uint32_t function = csr & 15, scale = csr >> 8 & 7;
    int steps = 4 * (int)(csr >> 4 & 15);
    double a = from_q31(c->cordic.arg[0]), b = from_q31(c->cordic.arg[1]), first = 0, second = 0;
    if (function > F_SQRT || !steps) {
        nh_fault(p, "CORDIC_CSR has a reserved value in %s (RM 17.4.1)", steps ? "FUNC" : "PRECISION");
        return;
    }
    const domain *d = &domains[function];
    if (scale < d->lowest || scale > d->highest)
        nh_fault(p, "function %u of the CORDIC takes no SCALE of %u (RM 17.3.2)", (unsigned)function, (unsigned)scale);
    else if (a < d->from || a > d->to)
        nh_fault(p, "function %u of the CORDIC gets %.4f, but works from %g to %g only (RM 17.3.2)", (unsigned)function,
                 a, d->from, d->to);
    if (function <= F_SIN && b < 0)
        nh_fault(p, "the modulus for the CORDIC is negative (RM tables 106 and 107)");

    double whole = 1u << scale, half = 1 / whole;
    vector v;
    switch (function) {
    case F_COS:
    case F_SIN: {
        /* The steps reach a little further than a quarter of a turn. */
        double back = a > 0.5 ? 1 : a < -0.5 ? -1 : 0, sign = back != 0 ? -1 : 1;
        v = circle((vector){sign * b, 0, a - back}, steps, false);
        first = function == F_COS ? v.x : v.y;
        second = function == F_COS ? v.y : v.x;
        break;
    }
    case F_PHASE:
    case F_MODULUS: {
        double sign = a < 0 ? -1 : 1, back = a < 0 ? (b < 0 ? -1 : 1) : 0;
        v = circle((vector){sign * a, sign * b, back}, steps, true);
        first = function == F_PHASE ? v.z : v.x;
        second = function == F_PHASE ? v.x : v.z;
        break;
    }
    case F_ATAN:
        first = circle((vector){half, a, 0}, steps, true).z * half;
        break;
    case F_COSH:
    case F_SINH:
        v = hyperbola((vector){half, 0, a * whole}, steps, false);
        first = function == F_COSH ? v.x : v.y;
        second = function == F_COSH ? v.y : v.x;
        break;
    case F_ATANH:
        first = hyperbola((vector){half, a, 0}, steps, true).z * half;
        break;
    case F_LN: /* ln w = 2 atanh((w - 1) / (w + 1)) */
        first = hyperbola((vector){a * whole + 1, a * whole - 1, 0}, steps, true).z * half;
        break;
    default: /* (w + 1/4)^2 - (w - 1/4)^2 = w */
        first = hyperbola((vector){a * whole + 0.25, a * whole - 0.25, 0}, steps, true).x * half;
        break;
    }
    c->cordic.result[0] = to_q31(first);
    c->cordic.result[1] = to_q31(second);
}

static void cordic_tell(nh_part *p, chip *c) {
    bool ready = c->cordic.unread;
    irq_line(p, c, IRQ_CORDIC, ready && c->cordic.csr & CORDIC_IEN);
    dma_ask(p, c, DMA_CORDIC_READ, ready && c->cordic.csr & CORDIC_DMAREN);
    dma_ask(p, c, DMA_CORDIC_WRITE, !c->cordic.pending && c->cordic.csr & CORDIC_DMAWEN);
}

/* 17.3.6: the next one starts when all results of the last have been read. */
static void cordic_begin(nh_part *p, chip *c) {
    if (!c->cordic.pending || c->cordic.runs || c->cordic.unread)
        return;
    cordic_compute(p, c);
    c->cordic.with = c->cordic.csr;
    c->cordic.pending = false;
    c->cordic.runs = true;
    c->cordic.done = c->cycle + (c->cordic.csr >> 4 & 15);
    wait_cycle(c, WAIT_CORDIC, c->cordic.done);
}

static void cordic_due(nh_part *p, chip *c, int n) {
    (void)n;
    wait_cycle(c, WAIT_CORDIC, NEVER);
    c->cordic.runs = false;
    c->cordic.unread = c->cordic.with & CORDIC_NRES ? 2 : 1;
    cordic_tell(p, c);
}

static void cordic_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(&c->cordic, 0, sizeof c->cordic);
    c->cordic.csr = 0x50;
    c->cordic.arg[1] = 0x7fffffff;
    wait_cycle(c, WAIT_CORDIC, NEVER);
}

static uint32_t cordic_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    if (bytes != 4)
        nh_fault(p, "the CORDIC is read by %d bytes, but only takes words (RM 17.4)", bytes);
    switch (reg & ~3u) {
    case CORDIC_CSR:
        stays(p, c, c->cordic.runs ? c->cordic.done : NEVER);
        return c->cordic.csr | (c->cordic.unread ? CORDIC_RRDY : 0);
    case CORDIC_WDATA: /* write only */
        return 0;
    case CORDIC_RDATA: {
        if (c->cordic.runs)
            cordic_due(p, c, n);
        bool second = c->cordic.unread == 1 && c->cordic.with & CORDIC_NRES;
        uint32_t *r = c->cordic.result;
        uint32_t value = c->cordic.with & CORDIC_RESSIZE ? r[0] >> 16 | (r[1] & 0xffff0000u) : r[second];
        if (c->cordic.unread && !--c->cordic.unread)
            cordic_begin(p, c);
        cordic_tell(p, c);
        return value;
    }
    default:
        no_register(p, "CORDIC", reg);
        return 0;
    }
}

static void cordic_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (bytes != 4) {
        nh_fault(p, "the CORDIC is written by %d bytes, but only takes words (RM 17.4)", bytes);
        return;
    }
    switch (reg) {
    case CORDIC_CSR:
        if ((value ^ c->cordic.csr) & 15)
            c->cordic.stale = c->cordic.given;
        c->cordic.csr = value & CORDIC_BITS;
        break;
    case CORDIC_WDATA: {
        uint32_t csr = c->cordic.csr, function = csr & 15;
        c->cordic.pending = false;
        if (csr & CORDIC_ARGSIZE) {
            c->cordic.arg[0] = value << 16;
            c->cordic.arg[1] = value & 0xffff0000u;
        } else {
            c->cordic.arg[c->cordic.got] = value;
        }
        if (csr & CORDIC_ARGSIZE || c->cordic.got) {
            c->cordic.given = true;
            c->cordic.stale = false;
        }
        if (++c->cordic.got <= !!(csr & CORDIC_NARGS))
            break;
        c->cordic.got = 0;
        if (function <= F_MODULUS && c->cordic.stale)
            nh_fault(p, "the CORDIC has another function since its second argument was written (RM 17.3.6)");
        c->cordic.pending = true;
        cordic_begin(p, c);
        break;
    }
    case CORDIC_RDATA: /* read only */
        break;
    default:
        no_register(p, "CORDIC", reg);
        return;
    }
    cordic_tell(p, c);
}

static const block_kind cordic_kind = {.read = cordic_read, .write = cordic_write, .reset = cordic_reset};
