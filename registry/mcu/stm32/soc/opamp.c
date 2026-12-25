/* opamp.c - the operational amplifiers (RM chapter 25) as followers and with their own gain, for the converters.
 *
 * Nothing runs here: a converter that samples an output asks what it is at that moment, as if the amplifier
 * had followed its input. At a gain of G it does so with a bandwidth of 13 MHz / G (DS table 74). An output at a
 * pin and a gain set by resistors outside would need the amplifier in the circuit, and are refused. */

#define OPAMP_EN BIT(0)
#define OPAMP_VPSEL(csr) ((csr) >> 2 & 3)
#define OPAMP_VMSEL(csr) ((csr) >> 5 & 3)
#define OPAMP_INSIDE BIT(8)
#define OPAMP_GAIN(csr) ((csr) >> 14 & 31)
#define OPAMP_LOCK BIT(31)
#define OPAMP_TEST (BIT(1) | BIT(4) | BIT(11)) /* FORCE_VP, USERTRIM, CALON */
#define OPAMP_BITS 0x9ffff9ffu
#define OPAMP_TCMR 0x18
enum { VM_PIN0, VM_PIN1, VM_GAIN, VM_FOLLOWS };

/* DS table 74 */
#define OPAMP_WAKES (6 * NH_US)
#define OPAMP_MARGIN 0.1      /* V, how near the output comes to its supplies */
#define OPAMP_OFFSET 3e-3     /* V, at the most */
#define OPAMP_GAIN_ERROR 0.01 /* at the most, up to a gain of 16; twice as much above */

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

/* Volts at the output of an amplifier that a converter samples now */
static double opamp_volts(nh_part *p, chip *c, int i) {
    uint32_t csr = c->opamp[i].csr, from = opamp_plus[i][OPAMP_VPSEL(csr)], follows = OPAMP_VMSEL(csr) == VM_FOLLOWS;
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
    } else if (!bonded(c, (int)from)) {
        nh_fault(p, "OPAMP%d has " PAD_FORMAT " as its input, which this package does not bring out", i + 1,
                 PAD_NAME(from));
    } else {
        if (pad_mode(c, (int)from) != MODE_ANALOG)
            nh_fault(p, "OPAMP%d has " PAD_FORMAT " as its input, which is not in analog mode (RM 25.3.3)", i + 1,
                     PAD_NAME(from));
        volts = nh_volts(p, c->pin_of[from]);
    }
    uint32_t code = OPAMP_GAIN(csr);
    double gain = follows ? 1 : 2u << (code & 7);
    /* They err as the converters do, neighbours to opposite sides. The stimuli are in steps of a converter, 4 and
     * 6.6 at the most. */
    double side = i & 1 ? -1 : 1, off = side * OPAMP_OFFSET * nh_stimulus(p, STIM_ADC_OFFSET) / 4;
    double error = follows ? 0 : side * OPAMP_GAIN_ERROR * (gain > 16 ? 2 : 1) * nh_stimulus(p, STIM_ADC_GAIN) / 6.6;
    volts = (volts + off) * gain * (1 + error);
    return volts < OPAMP_MARGIN ? OPAMP_MARGIN : volts > top ? top : volts;
}

static void opamp_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(c->opamp, 0, sizeof c->opamp);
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
    if (!(value & OPAMP_EN))
        return;
    if (!(old & OPAMP_EN))
        own->ready = c->now + OPAMP_WAKES;
    if (value & OPAMP_TEST)
        refuse(p, "the calibration of an operational amplifier (CALON, USERTRIM and FORCE_VP in OPAMPx_CSR)");
    else if (OPAMP_VMSEL(value) < VM_GAIN)
        refuse(p, "an operational amplifier with parts outside that set its gain (VM_SEL below 2 in OPAMPx_CSR)");
    else if (!(value & OPAMP_INSIDE))
        refuse(p, "an operational amplifier that drives its pin (OPAINTOEN = 0 in OPAMPx_CSR)");
    else if (OPAMP_VMSEL(value) == VM_GAIN && OPAMP_GAIN(value) > 7)
        refuse(p, "an operational amplifier with a pin at its gain resistors (PGA_GAIN above 7 in OPAMPx_CSR)");
    else if (OPAMP_VMSEL(value) == VM_GAIN && OPAMP_GAIN(value) > 5)
        nh_fault(p, "PGA_GAIN of OPAMP%d is a gain that is not used (RM 25.5.1)", (int)reg / 4 + 1);
}

static const block_kind opamp_kind = {.read = opamp_read, .write = opamp_write, .reset = opamp_reset};
