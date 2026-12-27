/* op.c - the four operational amplifiers (RM chapter 21, DS table 50).
 *
 * One whose output stays inside, for a converter, is not in the circuit: the converter asks what it gives at that
 * moment, as if it had followed its input. One with its output at a pin is in the circuit, with the pins that it uses,
 * if the part was given `amplifiers: 1`; package.nhl has its elements. All four there have their bandwidth and slew
 * rate of the general mode.
 *
 * How far an amplifier is off before it is trimmed nobody says. Estimates: a step of a trimming value moves the offset
 * by 1 mV, the values from the factory are 5 steps beside the right ones, and those differ from amplifier to amplifier.
 * What is left with the right ones is the typical offset of the datasheet. */

#define OP_EN BIT(0)
#define OP_VRFSEL BIT(1)
#define OP_INPSEL(ctrl) ((ctrl) >> 2 & 3)
#define OP_USERTRIM BIT(4)
#define OP_INMSEL(ctrl) ((ctrl) >> 5 & 3)
#define OP_FASTMD BIT(7)
#define OP_INSIDE BIT(8)
#define OP_CALEN BIT(11)
#define OP_CALSEL(ctrl) ((ctrl) >> 12 & 3)
#define OP_GAIN(ctrl) ((ctrl) >> 14 & 31)
#define OP_CAL BIT(30)
#define OP_WPC BIT(31)
#define OP_BITS 0x9ffff9ffu
#define OP_TMR1EN BIT(3) /* in TC */
enum { OP1_CTRL = 0x00, OP4_CTRL = 0x0c, OP1_TC = 0x18, OP4_TC = 0x24 };
enum { INM_PIN0, INM_PIN1, INM_GAIN, INM_FOLLOWS };
#define GAIN_BIASED 8u    /* INM0 is where the resistors go to ground else */
#define GAIN_FILTERED 16u /* a pin is at the inverting input: INM1 with a bias, INM0 else */

#define OP_WAKES (3 * NH_US)
#define OP_MARGIN 0.1 /* V, how near the output comes to its supplies */
#define OP_OFFSET 1.5e-3
#define OP_TRIM_STEP 1e-3
#define OP_SETTLES (990 * NH_US) /* RM 21.4: 1 ms, by a clock of the program that may be a little fast */
#define OP_NO_OHMS 1e9

enum { OF_DAC = 128 };
typedef struct op_traits {
    uint8_t plus[4], minus[2], out; /* RM table 21-1; OF_DAC + its number */
    uint8_t right[2];               /* the trimming values for PMOS and NMOS */
    int vos, slew, out_on, plus_on[3], dac_on, dac, minus_on[2], feedback, foot, foot_on, bias_on;
} op_traits;
#define OP_ELEMENTS(N)                                                                                                 \
    ELEM_OP##N##_AMP_VOS, ELEM_OP##N##_AMP_SLEW, ELEM_OP##N##_OUT_CLOSED,                                              \
        {ELEM_OP##N##_P0_CLOSED, ELEM_OP##N##_P1_CLOSED, ELEM_OP##N##_P2_CLOSED}, ELEM_OP##N##_PD_CLOSED,              \
        ELEM_OP##N##_DAC_VOLTS, {ELEM_OP##N##_M0_CLOSED, ELEM_OP##N##_M1_CLOSED}, ELEM_OP##N##_FEEDBACK_OHMS,          \
        ELEM_OP##N##_FOOT_OHMS, ELEM_OP##N##_GROUNDED_CLOSED, ELEM_OP##N##_BIAS_CLOSED
static const op_traits op_has[OPS] = {
    {{PA1, PA3, PA7, OF_DAC}, {PA3, NO_PAD}, PA2, {13, 16}, OP_ELEMENTS(1)},
    {{PA7, PB14, PB0, OF_DAC + 1}, {PA5, NO_PAD}, PA6, {17, 14}, OP_ELEMENTS(2)},
    {{PB0, PB13, PA1, OF_DAC}, {PB2, PB10}, PB1, {15, 19}, OP_ELEMENTS(3)},
    {{PB13, OF_DAC, PB11, OF_DAC + 1}, {PB10, NO_PAD}, PB12, {18, 12}, OP_ELEMENTS(4)},
};

/* The trimming value in use for PMOS (0) or NMOS (1), as a distance from the right one */
static int op_trim(const chip *c, int i, int which) {
    uint32_t ctrl = c->op[i].ctrl;
    int right = op_has[i].right[which];
    return ctrl & OP_USERTRIM ? (int)(ctrl >> (which ? 24 : 19) & 31) - right : 5;
}

/* Near ground the PMOS pair works, near the supply the other one. */
static double op_offset(const chip *c, int i, bool high) {
    return (i & 1 ? -OP_OFFSET : OP_OFFSET) + op_trim(c, i, high) * OP_TRIM_STEP;
}

/* The amplifier compares a voltage with itself: high until the trimming value is large enough. */
static bool op_calibrates(const chip *c, int i) {
    uint32_t ctrl = c->op[i].ctrl;
    return ctrl & OP_EN && ctrl & OP_CALEN && op_trim(c, i, OP_CALSEL(ctrl) >> 1) < 0;
}

static double op_gain(uint32_t ctrl) {
    return OP_INMSEL(ctrl) == INM_GAIN ? 2u << (OP_GAIN(ctrl) & 7) : 1;
}

/* A pad that an amplifier uses */
static bool op_pad_good(nh_part *p, const chip *c, int i, int pad) {
    if (!bonded(c, pad))
        nh_fault(p, "OP%d uses " PAD_FORMAT ", which this package does not bring out", i + 1, PAD_NAME(pad));
    else if (pad_mode(c, pad) != MODE_ANALOG)
        nh_fault(p, "OP%d uses " PAD_FORMAT ", which is not in analog mode (RM 21.3.9)", i + 1, PAD_NAME(pad));
    return bonded(c, pad);
}

/* Volts at the output of an amplifier that a converter samples now: channel 19 + i */
static double op_volts(nh_part *p, chip *c, int i) {
    const op_traits *has = &op_has[i];
    uint32_t ctrl = c->op[i].ctrl;
    if ((ctrl & (OP_EN | OP_INSIDE)) != (OP_EN | OP_INSIDE)) {
        nh_fault(p, "the output of OP%d is converted, but OPEN and OPOUTSEL are not both set (RM 21.3.9)", i + 1);
        return 0;
    }
    if (c->now < c->op[i].ready)
        nh_fault(p, "OP%d is converted before it has woken up, which takes 3 us (DS table 50)", i + 1);
    double top = nh_volts(p, PIN_VDDA);
    if (ctrl & OP_CALEN)
        return op_calibrates(c, i) ? top - OP_MARGIN : OP_MARGIN;
    if (OP_INMSEL(ctrl) < INM_GAIN || (OP_INMSEL(ctrl) == INM_GAIN && OP_GAIN(ctrl) >= GAIN_BIASED)) {
        refuse(p, "an operational amplifier with a pin at its inverting input and its output inside (OPOUTSEL = 1)");
        return 0;
    }
    int from = has->plus[OP_INPSEL(ctrl)];
    double volts = from >= OF_DAC               ? dac_volts(p, c, from - OF_DAC)
                   : op_pad_good(p, c, i, from) ? nh_volts(p, c->pin_of[from])
                                                : 0;
    double gain = op_gain(ctrl);
    volts = (volts + op_offset(c, i, volts > top / 2)) * gain;
    return volts < OP_MARGIN ? OP_MARGIN : volts > top - OP_MARGIN ? top - OP_MARGIN : volts;
}

/* ----------------------------------------------------- those in the circuit */

static uint32_t op_reaches(const chip *c, int pad, uint32_t bit) {
    return pad != NO_PAD && bonded(c, pad) ? bit : 0;
}

/* Which switches an amplifier has closed, a bit each, in the order in which op_shows() names them */
enum { AT_OUT = 1, AT_P0 = 2, AT_DAC = 16, AT_M0 = 32, AT_M1 = 64, AT_GROUND = 128, AT_BIAS = 256 };

static void op_shows(nh_part *p, chip *c, int i) {
    const op_traits *has = &op_has[i];
    op *own = &c->op[i];
    uint32_t ctrl = own->ctrl, inm = OP_INMSEL(ctrl), gain = OP_GAIN(ctrl), closed = 0;
    int from = has->plus[OP_INPSEL(ctrl)];
    bool on = ctrl & OP_EN && !(ctrl & (OP_INSIDE | OP_CALEN)) && c->now >= own->ready;
    if (on && nh_param(p, PARAM_AMPLIFIERS) != 0) {
        bool resistors = inm == INM_GAIN, filtered = resistors && gain & GAIN_FILTERED;
        bool biased = resistors && gain & GAIN_BIASED;
        closed = op_reaches(c, has->out, AT_OUT) |
                 (from >= OF_DAC ? AT_DAC : op_reaches(c, from, AT_P0 << OP_INPSEL(ctrl))) |
                 (inm == INM_PIN0 || (filtered && !biased) ? op_reaches(c, has->minus[0], AT_M0) : 0) |
                 (inm == INM_PIN1 || (filtered && biased) ? op_reaches(c, has->minus[1], AT_M1) : 0) |
                 (biased      ? op_reaches(c, has->minus[0], AT_BIAS)
                  : resistors ? AT_GROUND
                              : 0);
        /* DS table 50: R2 = 10 kohm */
        double ohms = resistors ? (op_gain(ctrl) - 1) * 10e3 : inm == INM_FOLLOWS ? 1 : OP_NO_OHMS;
        nh_tune(p, has->feedback, ohms);
        nh_tune(p, has->foot, resistors ? 10e3 : OP_NO_OHMS);
        nh_tune(p, has->vos, op_offset(c, i, false));
        nh_tune(p, has->slew, ctrl & OP_FASTMD ? 30e6 : 8e6);
        if (from >= OF_DAC)
            nh_tune(p, has->dac, dac_volts(p, c, from - OF_DAC));
    }
    uint32_t changes = closed ^ c->op_closed[i];
    c->op_closed[i] = (uint16_t)closed;
    const int switches[] = {has->out_on,      has->plus_on[0],  has->plus_on[1], has->plus_on[2], has->dac_on,
                            has->minus_on[0], has->minus_on[1], has->foot_on,    has->bias_on};
    for (int k = 0; k < (int)(sizeof switches / sizeof *switches); k++)
        if (changes >> k & 1)
            nh_tune(p, switches[k], closed >> k & 1);
}

static void op_due(nh_part *p, chip *c, int i) {
    op_shows(p, c, i);
}

/* A converter to analog has another value. */
static void op_moved(nh_part *p, chip *c) {
    for (int i = 0; i < OPS; i++)
        if (c->op_closed[i] & AT_DAC)
            op_shows(p, c, i);
}

static void op_power_off(nh_part *p, chip *c) {
    for (int i = 0; i < OPS; i++)
        c->op[i] = (op){0}, op_shows(p, c, i);
}

/* --------------------------------------------------------------- registers */

static void op_reset(nh_part *p, chip *c, int n) {
    (void)n;
    for (int i = 0; i < OPS; i++)
        wait_time(c, WAIT_OP1 + i, NEVER);
    op_power_off(p, c);
}

static uint32_t op_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word <= OP4_CTRL) {
        int i = (int)reg / 4;
        value = c->op[i].ctrl;
        bool early = value & OP_EN && value & OP_CALEN && c->now < c->op[i].trimmed; /* nothing is decided yet */
        value |= early || op_calibrates(c, i) ? OP_CAL : 0;
    } else if (word >= OP1_TC && word <= OP4_TC) {
        value = c->op[(reg - OP1_TC) / 4].tc;
    } else {
        no_register(p, "OP", reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void op_checks(nh_part *p, chip *c, int i, uint32_t old) {
    const op_traits *has = &op_has[i];
    uint32_t ctrl = c->op[i].ctrl, inm = OP_INMSEL(ctrl), gain = OP_GAIN(ctrl);
    if (!(ctrl & OP_EN) || ctrl & OP_CALEN)
        return;
    if (ctrl & OP_VRFSEL)
        refuse(p, "a calibration voltage at an operational amplifier that works (VRFSEL without CALEN)");
    bool uses_inm1 = inm == INM_PIN1 || (inm == INM_GAIN && gain >= (GAIN_BIASED | GAIN_FILTERED));
    if (inm == INM_GAIN && (gain & 7) > 5)
        nh_fault(p, "OPGAIN of OP%d is %u, which is reserved (RM 21.6.1)", i + 1, (unsigned)gain);
    else if (uses_inm1 && has->minus[1] == NO_PAD)
        nh_fault(p, "OP%d has no INM1, which its INMSEL or OPGAIN chooses (RM table 21-1)", i + 1);
    if (ctrl & OP_INSIDE || nh_param(p, PARAM_AMPLIFIERS) != 0) {
        c->op[i].told = false;
    } else if (!c->op[i].told) {
        c->op[i].told = true;
        nh_fault(p,
                 "OP%d has its output at " PAD_FORMAT ", but its amplifiers are not in the circuit: write "
                 "`amplifiers: 1` where the chip is placed",
                 i + 1, PAD_NAME(has->out));
    }
    if (ctrl & OP_INSIDE || (old == ctrl && !(old & OP_CALEN)))
        return;
    int from = has->plus[OP_INPSEL(ctrl)];
    op_pad_good(p, c, i, has->out);
    if (from < OF_DAC)
        op_pad_good(p, c, i, from);
    if (inm == INM_PIN0 || (inm == INM_GAIN && gain >= GAIN_BIASED))
        op_pad_good(p, c, i, has->minus[0]);
    if (uses_inm1 && has->minus[1] != NO_PAD)
        op_pad_good(p, c, i, has->minus[1]);
}

static void op_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    bool ctrl = word <= OP4_CTRL;
    if (!ctrl && (word < OP1_TC || word > OP4_TC)) {
        no_register(p, "OP", reg);
        return;
    }
    int i = (int)(ctrl ? word : word - OP1_TC) / 4;
    op *own = &c->op[i];
    uint32_t old = ctrl ? own->ctrl : own->tc;
    value = merged(old, value, reg & 3, bytes) & (ctrl ? OP_BITS : OP_WPC | 15);
    if (old & OP_WPC) {
        if (value != old)
            nh_fault(p, "%s of OP%d is locked until the next reset (RM 21.6.1)", ctrl ? "CTRL" : "TC", i + 1);
        return;
    }
    if (!ctrl) {
        own->tc = value;
        if (value & OP_TMR1EN)
            refuse(p, "a timer that switches the inputs of an operational amplifier (TMR1EN in OPx_TC)");
        return;
    }
    own->ctrl = value;
    if (value & ~old & OP_EN) {
        own->ready = c->now + OP_WAKES;
        wait_time(c, WAIT_OP1 + i, own->ready);
    }
    if ((value ^ old) & (0x3ffu << 19 | 3u << 12 | OP_CALEN | OP_EN))
        own->trimmed = c->now + OP_SETTLES;
    op_checks(p, c, i, old);
    op_shows(p, c, i);
}

static const block_kind op_kind = {.read = op_read, .write = op_write, .reset = op_reset};
