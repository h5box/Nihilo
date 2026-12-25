/* redundancy.c - coprocessor 7, with which a program makes sure that nobody has pushed it off its way (DS 3.6.3).
 *
 * The program is secure here, as it always is in this model. An assertion that fails is reported; then the NMI comes,
 * and the next instruction for this coprocessor stops the core until a reset, which a watchdog can bring. The
 * manual asks for an even number of ones in opc1 and the bit for the parity, but every instruction that it lists has an
 * odd one, and so has every macro of the SDK: the model goes by these. The manual also leaves open whether a random
 * number is that of the state before or after it advances; here it is before.
 */

/* The ROM takes the salt from the random numbers of the chip. This one is as good as any, and the same each time. */
#define SALT 0x6a09e667f3bcc908ull

#define RCP_TRUE 0xa500a500u
#define RCP_FALSE 0x00c300c3u
#define RCP_PAIR 0x96009600u

static void redundancy_reset(chip *c) {
    c->rcp.salt = SALT & 0xffffffffffull;
    c->rcp.random = SALT >> 40;
    c->rcp.count = 0;
    c->rcp.failed = false;
}

static uint32_t parity(uint32_t v) {
    return (uint32_t)__builtin_popcount(v) & 1;
}

/* Table 119; and four registers with feedback, which begin with a one when they are empty */
static uint32_t random_byte(chip *c) {
    static const uint8_t taps[8][9] = {
        {11, 3, 4, 19, 10, 14, 1, 2, 9},   {4, 16, 11, 18, 9, 6, 14, 21, 16}, {15, 13, 20, 21, 8, 12, 7, 22, 9},
        {23, 12, 7, 16, 14, 5, 17, 3, 15}, {4, 19, 17, 0, 18, 7, 18, 11, 3},  {7, 5, 2, 18, 11, 1, 18, 14, 7},
        {14, 21, 19, 6, 16, 13, 4, 14, 6}, {7, 17, 6, 16, 13, 8, 9, 12, 21},
    };
    static const struct {
        uint8_t at, bits, taps;
    } parts[4] = {{20, 4, 0xc}, {15, 5, 0x14}, {8, 7, 0x60}, {0, 8, 0xb4}};
    uint32_t s = c->rcp.random, byte = 0, next = 0;
    for (int i = 0; i < 8; i++) {
        uint32_t odd = 0, votes = 0;
        for (int k = 0; k < 9; k++)
            *(k < 6 ? &odd : &votes) += s >> taps[i][k] & 1;
        byte |= ((odd & 1) ^ (votes >= 2)) << i;
    }
    for (int i = 0; i < 4; i++) {
        uint32_t mask = BIT(parts[i].bits) - 1, v = s >> parts[i].at & mask;
        next |= ((v << 1 | (v ? parity(v & parts[i].taps) : 1)) & mask) << parts[i].at;
    }
    c->rcp.random = next;
    return byte;
}

static uint32_t canary(const chip *c, uint32_t tag) {
    uint32_t mixed = tag << 16 | (~tag & 0xff) << 8 | tag;
    return ((mixed & (0xff0000u | (c->rcp.salt >> 24 & 0xffff))) ^ (uint32_t)c->rcp.salt) << 8;
}

static bool is_bool(uint32_t v) {
    return v == RCP_TRUE || v == RCP_FALSE;
}

typedef struct {
    uint32_t opc1, opc2, crn, crm, a, b;
} rcp_operands;

/* What an MCR or MCRR asserts, or NULL if it is true */
static const char *mcr_asserts(chip *c, const rcp_operands *o) {
    uint32_t tag = o->crn << 4 | o->crm;
    if (o->opc1 != 0 && o->opc1 != 4 && o->opc1 != 5 && tag)
        return "an instruction that does not exist";
    switch (o->opc1) {
    case 0:
        return o->a == canary(c, tag) ? NULL : "rcp_canary_check: the canary is another one";
    case 1:
        return is_bool(o->a) ? NULL : "rcp_bvalid: this is no truth value";
    case 2:
        return o->a == RCP_TRUE ? NULL : "rcp_btrue: this is not true";
    case 3:
        return o->a == RCP_FALSE ? NULL : "rcp_bfalse: this is not false";
    case 4:
        c->rcp.count = (uint8_t)tag;
        return NULL;
    case 5:
        return c->rcp.count++ == tag ? NULL : "rcp_count_check: the steps came in another order";
    }
    return "an instruction that does not exist";
}
static const char *mcrr_asserts(const rcp_operands *o) {
    uint32_t a = o->a, b = o->b, apart = a ^ b;
    if (o->crm & 7 && !(o->opc1 == 8 && (o->crm & 7) == 1))
        return "an instruction that does not exist";
    switch (o->opc1) {
    case 0:
        return is_bool(a) && is_bool(b) ? NULL : "rcp_b2valid: one of the two is no truth value";
    case 1:
        return a == RCP_TRUE && b == RCP_TRUE ? NULL : "rcp_b2and: they are not both true";
    case 2:
        return is_bool(a) && is_bool(b) && (a == RCP_TRUE || b == RCP_TRUE) ? NULL : "rcp_b2or: neither is true";
    case 3:
        return is_bool(apart) ? NULL : "rcp_bxorvalid: this is no truth value";
    case 4:
        return apart == RCP_TRUE ? NULL : "rcp_bxortrue: this is not true";
    case 5:
        return apart == RCP_FALSE ? NULL : "rcp_bxorfalse: this is not false";
    case 6:
        return apart == RCP_PAIR ? NULL : "rcp_ivalid: the two do not belong together";
    case 7:
        return !apart ? NULL : "rcp_iequal: the two differ";
    case 8:
        return "the ROM has set the salt already";
    }
    return "an instruction that does not exist";
}
/* MRC, with what it reads in `v` */
static const char *mrc_asserts(chip *c, const rcp_operands *o, uint32_t *v) {
    uint32_t tag = o->crn << 4 | o->crm;
    if (o->opc1 > 2 || (o->opc1 && tag))
        return "an instruction that does not exist";
    *v = o->opc1 == 0 ? canary(c, tag) : o->opc1 == 1 ? RCP_TRUE : random_byte(c);
    return NULL;
}

static void core_stalls(chip *c) {
    c->core.locked = 1;
    c->core.cpu.asleep = 1;
}

static bool redundancy_does(nh_part *p, chip *c, uint32_t w) {
    uint32_t *r = c->core.cpu.x, t = w >> 12 & 15, t2 = w >> 16 & 15, v = 0;
    bool pair = !(w >> 25 & 1), internal = !pair && !(w >> 4 & 1), gives = !internal && w >> 20 & 1;
    if (c->rcp.failed) {
        core_stalls(c);
        return true;
    }
    rcp_operands o = {.opc1 = pair       ? w >> 4 & 15
                              : internal ? w >> 20 & 15
                                         : w >> 21 & 7,
                      .opc2 = w >> 5 & 7,
                      .crn = w >> 16 & 15,
                      .crm = w & 15,
                      .a = r[t],
                      .b = r[t2]};
    const char *wrong;
    if (parity(o.opc1) == (pair ? o.crm >> 3 : o.opc2 & 1))
        wrong = "an instruction with a wrong parity";
    else if ((pair && gives) || (!pair && o.opc2 > 1))
        wrong = "an instruction that does not exist";
    else if (internal && (w & 0xffffff) == 0x720) {
        nh_fault(p, "rcp_panic at 0x%08x: the program stops itself", (unsigned)(c->core.cpu.pc - 4));
        core_stalls(c);
        return true;
    } else if (internal)
        wrong = "an instruction that does not exist";
    else if (pair)
        wrong = mcrr_asserts(&o);
    else if (gives)
        wrong = mrc_asserts(c, &o, &v);
    else
        wrong = mcr_asserts(c, &o);

    if (wrong) {
        nh_fault(p, "the coprocessor for redundancy raises the NMI at 0x%08x: %s", (unsigned)(c->core.cpu.pc - 4),
                 wrong);
        c->rcp.failed = true;
        nh_cortex_nmi(p, &rp2350_arm, c);
        return true;
    }
    if (gives && t == 15)
        nh_cortex_flags(c, v);
    else if (gives)
        r[t] = v;
    /* DS 3.6.3.6: up to 127 cycles more, but not in the second form nor for a random number */
    if (!(w >> 28 & 1) && !(gives && o.opc1 == 2))
        nh_core_resume(p, (nh_time)((random_byte(c) & 127) * c->core.cpu.period_fs / 1000));
    return true;
}
