/* opamp.c - the operational amplifiers (RM chapter 25).
 *
 * One whose output stays inside, for a converter, is not in the circuit: a converter that samples it asks what it is
 * at that moment, as if the amplifier had followed its input. At a gain of G it does so with a bandwidth of
 * 13 MHz / G (DS table 74). One with its output at a pin is in the circuit, with the pins that it uses, if the part
 * was given `amplifiers: 1`; package.nhl has its elements. */

#define OPAMP_EN BIT(0)
#define OPAMP_VPSEL(csr) ((csr) >> 2 & 3)
#define OPAMP_VMSEL(csr) ((csr) >> 5 & 3)
#define OPAMP_QUICK BIT(7) /* OPAHSM */
#define OPAMP_INSIDE BIT(8)
#define OPAMP_GAIN(csr) ((csr) >> 14 & 31)
#define OPAMP_LOCK BIT(31)
#define OPAMP_TEST (BIT(1) | BIT(4) | BIT(11)) /* FORCE_VP, USERTRIM, CALON */
#define OPAMP_BITS 0x9ffff9ffu
#define OPAMP_TCMR 0x18
enum { VM_PIN0, VM_PIN1, VM_GAIN, VM_FOLLOWS };
/* In OPAMP_GAIN */
#define GAIN_BIASED 8u    /* VINM0 is where the resistors go to ground else */
#define GAIN_FILTERED 16u /* a pin is at the inverting input: VINM1 with a bias, VINM0 else */

/* DS table 74 */
#define OPAMP_WAKES (6 * NH_US)
#define OPAMP_MARGIN 0.1      /* V, how near the output comes to its supplies */
#define OPAMP_OFFSET 3e-3     /* V, at the most */
#define OPAMP_GAIN_ERROR 0.01 /* at the most, up to a gain of 16; twice as much above */
#define OPAMP_FOOT 10e3       /* ohms: the smaller one of the two resistors */
#define OPAMP_NO_OHMS 1e9
#define OPAMP_SLEW 6.5e6 /* V/s */
#define OPAMP_QUICK_SLEW 45e6

/* RM table 204: pads of VINP, or a converter to analog: 128 + 2 * its number in the list of blocks + channel */
enum { VP_NONE = 255, VP_DAC = 128, VP_DAC3_1 = VP_DAC + 2, VP_DAC3_2, VP_DAC4_1 = VP_DAC + 6, VP_DAC4_2 };
static const uint8_t opamp_plus[OPAMPS][4] = {
    {PA1, PA3, PA7, VP_DAC3_1},   {PA7, PB14, PB0, PD14},
#ifdef CHIP_IS_BIG
    {PB0, PB13, PA1, VP_DAC3_2},  {PB13, PD11, PB11, VP_DAC4_1},
    {PB14, PD12, PC3, VP_DAC4_2}, {PB12, PD9, PB13, VP_DAC3_1},
#else
    {PB0, PB13, PA1, VP_NONE},
#endif
};

typedef struct opamp_traits {
    uint8_t minus[2], out; /* RM table 204 */
    int vos, slew, out_on, plus_on[3], dac_on, dac, minus_on[2], feedback, foot, foot_on, bias_on;
} opamp_traits;
#define OPAMP_ELEMENTS(N)                                                                                              \
    ELEM_OP##N##_AMP_VOS, ELEM_OP##N##_AMP_SLEW, ELEM_OP##N##_OUT_CLOSED,                                              \
        {ELEM_OP##N##_P0_CLOSED, ELEM_OP##N##_P1_CLOSED, ELEM_OP##N##_P2_CLOSED}, ELEM_OP##N##_PD_CLOSED,              \
        ELEM_OP##N##_DAC_VOLTS, {ELEM_OP##N##_M0_CLOSED, ELEM_OP##N##_M1_CLOSED}, ELEM_OP##N##_FEEDBACK_OHMS,          \
        ELEM_OP##N##_FOOT_OHMS, ELEM_OP##N##_GROUNDED_CLOSED, ELEM_OP##N##_BIAS_CLOSED
static const opamp_traits opamp_wired[OPAMPS] = {
    {{PA3, PC5}, PA2, OPAMP_ELEMENTS(1)},   {{PA5, PC5}, PA6, OPAMP_ELEMENTS(2)},
    {{PB2, PB10}, PB1, OPAMP_ELEMENTS(3)},
#ifdef CHIP_IS_BIG
    {{PB10, PD8}, PB12, OPAMP_ELEMENTS(4)}, {{PB15, PA3}, PA8, OPAMP_ELEMENTS(5)},
    {{PA1, PB1}, PB11, OPAMP_ELEMENTS(6)},
#endif
};

static double opamp_gain(uint32_t csr) {
    return OPAMP_VMSEL(csr) == VM_GAIN ? 2u << (OPAMP_GAIN(csr) & 7) : 1;
}

/* They err as the converters do, neighbours to opposite sides. The stimuli are in steps of a converter, 4 and 6.6 at
 * the most. */
static double opamp_offset(nh_part *p, int i) {
    return (i & 1 ? -1 : 1) * OPAMP_OFFSET * nh_stimulus(p, STIM_ADC_OFFSET) / 4;
}
static double opamp_gain_error(nh_part *p, int i, double gain) {
    return gain == 1 ? 0
                     : (i & 1 ? -1 : 1) * OPAMP_GAIN_ERROR * (gain > 16 ? 2 : 1) * nh_stimulus(p, STIM_ADC_GAIN) / 6.6;
}

/* A pad that an amplifier uses. `as` is what for. */
static bool opamp_pad_good(nh_part *p, const chip *c, int i, int pad, const char *as) {
    if (!bonded(c, pad))
        nh_fault(p, "OPAMP%d has " PAD_FORMAT " as its %s, which this package does not bring out", i + 1, PAD_NAME(pad),
                 as);
    else if (pad_mode(c, pad) != MODE_ANALOG)
        nh_fault(p, "OPAMP%d has " PAD_FORMAT " as its %s, which is not in analog mode (RM 25.3.3)", i + 1,
                 PAD_NAME(pad), as);
    return bonded(c, pad);
}

/* Volts at the output of an amplifier that a converter samples now */
static double opamp_volts(nh_part *p, chip *c, int i) {
    uint32_t csr = c->opamp[i].csr, from = opamp_plus[i][OPAMP_VPSEL(csr)];
    if ((csr & (OPAMP_EN | OPAMP_INSIDE)) != (OPAMP_EN | OPAMP_INSIDE)) {
        nh_fault(p, "the output of OPAMP%d is converted, but OPAEN and OPAINTOEN are not both set (RM 25.3.1)", i + 1);
        return 0;
    }
    if (c->now < c->opamp[i].ready)
        nh_fault(p, "OPAMP%d is converted before it has woken up, which takes 6 us (DS table %d)", i + 1, DS_TABLE(74));
    double volts = 0, top = nh_volts(p, PIN_VDDA) - OPAMP_MARGIN;
    if (from == VP_NONE) {
        nh_fault(p, "VP_SEL of OPAMP%d chooses an input that this chip does not have (RM table 204)", i + 1);
    } else if (from >= VP_DAC) {
        volts = dac_volts(p, c, (int)(from - VP_DAC) >> 1, from & 1);
    } else if (opamp_pad_good(p, c, i, (int)from, "input")) {
        volts = nh_volts(p, c->pin_of[from]);
    }
    double gain = opamp_gain(csr);
    volts = (volts + opamp_offset(p, i)) * gain * (1 + opamp_gain_error(p, i, gain));
    return volts < OPAMP_MARGIN ? OPAMP_MARGIN : volts > top ? top : volts;
}

/* ----------------------------------------------------- those in the circuit */

static uint32_t opamp_reaches(const chip *c, int pad, uint32_t bit) {
    return bonded(c, pad) ? bit : 0;
}

/* Which switches an amplifier has closed, a bit each, in the order in which opamp_shows() names them */
enum { AT_OUT = 1, AT_P0 = 2, AT_DAC = 16, AT_M0 = 32, AT_M1 = 64, AT_GROUND = 128, AT_BIAS = 256 };

static void opamp_shows(nh_part *p, chip *c, int i) {
    const opamp_traits *has = &opamp_wired[i];
    uint32_t csr = c->opamp[i].csr, minus = OPAMP_VMSEL(csr), code = OPAMP_GAIN(csr), closed = 0;
    uint32_t from = opamp_plus[i][OPAMP_VPSEL(csr)];
    bool on = csr & OPAMP_EN && !(csr & (OPAMP_INSIDE | OPAMP_TEST)) && c->now >= c->opamp[i].ready;
    if (on && nh_param(p, PARAM_AMPLIFIERS) != 0) {
        bool resistors = minus == VM_GAIN, filtered = resistors && code & GAIN_FILTERED;
        bool biased = resistors && code & GAIN_BIASED;
        double gain = opamp_gain(csr);
        closed = opamp_reaches(c, has->out, AT_OUT) |
                 (from == VP_NONE  ? 0
                  : from >= VP_DAC ? AT_DAC
                                   : opamp_reaches(c, (int)from, AT_P0 << OPAMP_VPSEL(csr))) |
                 (minus == VM_PIN0 || (filtered && !biased) ? opamp_reaches(c, has->minus[0], AT_M0) : 0) |
                 (minus == VM_PIN1 || (filtered && biased) ? opamp_reaches(c, has->minus[1], AT_M1) : 0) |
                 (biased      ? opamp_reaches(c, has->minus[0], AT_BIAS)
                  : resistors ? AT_GROUND
                              : 0);
        double ohms = resistors             ? (gain * (1 + opamp_gain_error(p, i, gain)) - 1) * OPAMP_FOOT
                      : minus == VM_FOLLOWS ? 1
                                            : OPAMP_NO_OHMS;
        nh_tune(p, has->feedback, ohms);
        nh_tune(p, has->foot, resistors ? OPAMP_FOOT : OPAMP_NO_OHMS);
        nh_tune(p, has->vos, opamp_offset(p, i));
        nh_tune(p, has->slew, csr & OPAMP_QUICK ? OPAMP_QUICK_SLEW : OPAMP_SLEW);
        if (closed & AT_DAC)
            nh_tune(p, has->dac, dac_volts(p, c, (int)(from - VP_DAC) >> 1, from & 1));
    }
    uint32_t changes = closed ^ c->opamp_closed[i];
    c->opamp_closed[i] = (uint16_t)closed;
    const int switches[] = {has->out_on,      has->plus_on[0],  has->plus_on[1], has->plus_on[2], has->dac_on,
                            has->minus_on[0], has->minus_on[1], has->foot_on,    has->bias_on};
    for (int k = 0; k < (int)(sizeof switches / sizeof *switches); k++)
        if (changes >> k & 1)
            nh_tune(p, switches[k], closed >> k & 1);
}

static void opamp_due(nh_part *p, chip *c, int n) {
    (void)n;
    nh_time next = NEVER;
    for (int i = 0; i < OPAMPS; i++) {
        if (c->opamp[i].ready > c->now && c->opamp[i].ready < next)
            next = c->opamp[i].ready;
        opamp_shows(p, c, i);
    }
    wait_time(c, WAIT_OPAMP, next);
}

/* A converter to analog has another value. */
static void opamp_moved(nh_part *p, chip *c) {
    for (int i = 0; i < OPAMPS; i++)
        if (c->opamp_closed[i] & AT_DAC)
            opamp_shows(p, c, i);
}

static void opamp_power_off(nh_part *p, chip *c) {
    memset(c->opamp, 0, sizeof c->opamp);
    for (int i = 0; i < OPAMPS; i++)
        opamp_shows(p, c, i);
}

static void opamp_reset(nh_part *p, chip *c, int n) {
    (void)n;
    wait_time(c, WAIT_OPAMP, NEVER);
    opamp_power_off(p, c);
}

static bool opamp_has(uint32_t reg) {
    return reg / 4 < OPAMPS || (reg >= OPAMP_TCMR && (reg - OPAMP_TCMR) / 4 < OPAMPS);
}

static uint32_t opamp_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    if (!opamp_has(reg)) {
        no_register(p, "OPAMP", reg);
        return 0;
    }
    return reg < OPAMP_TCMR ? c->opamp[reg / 4].csr >> 8 * (reg & 3) & lanes(bytes) : 0;
}

static void opamp_checks(nh_part *p, chip *c, int i, uint32_t old) {
    const opamp_traits *has = &opamp_wired[i];
    opamp *own = &c->opamp[i];
    uint32_t csr = own->csr, minus = OPAMP_VMSEL(csr), code = OPAMP_GAIN(csr);
    if (!(csr & OPAMP_EN))
        return;
    if (csr & OPAMP_TEST) {
        refuse(p, "the calibration of an operational amplifier (CALON, USERTRIM and FORCE_VP in OPAMPx_CSR)");
        return;
    }
    if (minus == VM_GAIN && (code & 7) > 5) {
        nh_fault(p, "PGA_GAIN of OPAMP%d is a gain that is not used (RM 25.5.1)", i + 1);
        return;
    }
    bool pin1 = minus == VM_PIN1 || (minus == VM_GAIN && code >= (GAIN_BIASED | GAIN_FILTERED));
    bool pin0 = minus == VM_PIN0 || (minus == VM_GAIN && code >= GAIN_BIASED);
    if (csr & OPAMP_INSIDE) {
        if (pin0 || pin1)
            refuse(p,
                   "an operational amplifier with a pin at its inverting input and its output inside (OPAINTOEN = 1)");
        return;
    }
    if (nh_param(p, PARAM_AMPLIFIERS) == 0) {
        if (!own->told)
            nh_fault(p,
                     "OPAMP%d has its output at " PAD_FORMAT ", but its amplifiers are not in the circuit: write "
                     "`amplifiers: 1` where the chip is placed",
                     i + 1, PAD_NAME(has->out));
        own->told = true;
        return;
    }
    if (old == csr)
        return;
    uint32_t from = opamp_plus[i][OPAMP_VPSEL(csr)];
    opamp_pad_good(p, c, i, has->out, "output");
    if (from == VP_NONE)
        nh_fault(p, "VP_SEL of OPAMP%d chooses an input that this chip does not have (RM table 204)", i + 1);
    else if (from < VP_DAC)
        opamp_pad_good(p, c, i, (int)from, "input");
    if (pin0)
        opamp_pad_good(p, c, i, has->minus[0], "inverting input");
    if (pin1)
        opamp_pad_good(p, c, i, has->minus[1], "inverting input");
}

static void opamp_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (!opamp_has(reg)) {
        no_register(p, "OPAMP", reg);
        return;
    }
    if (reg >= OPAMP_TCMR) {
        if (value)
            refuse(p, "a timer that switches the inputs of an operational amplifier (OPAMPx_TCMR)");
        return;
    }
    opamp *own = &c->opamp[reg / 4];
    uint32_t old = own->csr;
    value = merged(old, value, reg & 3, bytes) & OPAMP_BITS;
    if (old & OPAMP_LOCK) {
        if (value != old)
            nh_fault(p, "OPAMP%d is locked until the next reset (RM 25.5.1)", (int)reg / 4 + 1);
        return;
    }
    own->csr = value;
    if (value & ~old & OPAMP_EN) {
        own->ready = c->now + OPAMP_WAKES;
        if (c->due[WAIT_OPAMP] == NEVER)
            wait_time(c, WAIT_OPAMP, own->ready);
    }
    opamp_checks(p, c, (int)reg / 4, old);
    opamp_shows(p, c, (int)reg / 4);
}
static const block_kind opamp_kind = {.read = opamp_read, .write = opamp_write, .reset = opamp_reset};
