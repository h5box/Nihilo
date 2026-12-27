/* adc.c - single conversions of SAR ADC1 (TRM chapter 34), the calibration in the eFuses and the
 * way to the analog registers.
 *
 * What the manual leaves out was taken from Espressif's own software: the places in the eFuses, the
 * coefficients and the registers of the converter from ESP-IDF, the format of the internal bus
 * from its esp_rom_regi2c_esp32s2.c and from what the ROM writes in Espressif's emulator. */

/* ------------------------------------------------- the internal bus (not in the TRM) */

/* Offsets / 4. A word in ANA_BUS is block | register << 8 | value << 16 | write << 24 | 1 << 26; with
 * bit 25 it says that it is busy, which here it never is. */
enum { ANA_BUS, ANA_CONF0 = 0x40 / 4, ANA_CONFIG, ANA_CONFIG2 };
#define ANA_WRITE BIT(24)
#define ANA_GO BIT(26)
#define ANA_SAR_OFF BIT(18) /* in both of the others */
enum { ANA_ULP = 0x61, ANA_PLL = 0x66, ANA_SAR = 0x69, ANA_REGULATORS = 0x6d };
/* Registers of that block */
enum { SAR_CODE_LOW, SAR_CODE_HIGH, SAR_DREF, SAR_REGS = 8, CORE_VOLTAGE = 6 /* of the regulators */ };

static const reg analog_regs[] = {
    {ANA_BUS, 1, PLAIN, 0, ~0u, "the bus to the analog registers"},
    {ANA_CONF0, 1, PLAIN, 0, BIT(2) | BIT(3), "I2C_MST_ANA_CONF0"},
    {ANA_CONFIG, 2, PLAIN, 0, ~0u, "ANA_CONFIG"},
};

/* TRM 16.3.1.1 says no more of the memories in a sleep than that this keeps them awake. */
#define SYSCON_POWER_UP (0xac / 4)
#define SYSCON_RADIO_CLOCKS (0x14 / 4)
#define SYSCON_RANDOM (0xb0 / 4)
#define SYSCON_FRONT_END (0x9c / 4)
static const reg syscon_regs[] = {
    /* Of its divider no manual says more than the name: esp-hal sets it to 0, which divides by nothing. */
    {0, 1, PLAIN, 1, 1, "SYSCON_SYSCLK_CONF_REG"},
    {SYSCON_RADIO_CLOCKS, 1, PLAIN, 0xfffce030, ~0u, "SYSCON_WIFI_CLK_EN_REG"}, /* there is no radio */
    {SYSCON_RADIO_CLOCKS + 1, 1, PLAIN, 0, ~0u, "SYSCON_WIFI_RST_EN_REG"},
    {SYSCON_FRONT_END, 1, PLAIN, 0x15, 0x15, "SYSCON_FRONT_END_MEM_PD_REG"}, /* memories of the radio */
    {SYSCON_POWER_UP, 1, PLAIN, 0x3f, 0x3f, "SYSCON_MEM_POWER_UP_REG"},
    {SYSCON_RANDOM, 1, SHOWN, 0, 0, "RNG_DATA_REG"},
};

/* The settings of ESP-IDF 5.3 for 480 MHz from a crystal of 40 MHz, clk_tree_ll.h */
static bool pll_good(const uint8_t *r) {
    return r[4] == 0x6b && r[2] == 0x50 && r[3] == 8 && !(r[5] & 0x77) && r[6] == 0x63 && (r[9] & 3) == 2;
}

/* The bit of ANA_CONFIG that has to be 0 for a block. Those of the converter and of the PLL are in ESP-IDF's
 * regi2c_defs.h; its rom_get_i2c_read_mask(), called in Espressif's emulator, gives the same and the other two. */
static uint32_t analog_opens(uint32_t block) {
    return block == ANA_SAR          ? ANA_SAR_OFF
           : block == ANA_PLL        ? BIT(17)
           : block == ANA_REGULATORS ? BIT(14)
           : block == ANA_ULP        ? BIT(22)
                                     : 0;
}

static void analog_wrote(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    if (at != ANA_BUS)
        return;
    uint32_t which = value >> 8 & 0xff, block = value & 0xff;
    uint8_t *r = block == ANA_SAR && which < SAR_REGS    ? c->sar
                 : block == ANA_PLL && which < 16        ? c->pll
                 : block == ANA_REGULATORS && which < 16 ? c->regulators
                 : block == ANA_ULP && which < 16        ? c->reference
                                                         : NULL;
    if (!(value & ANA_GO) || !r) {
        refuse(p, "an analog register outside of the ADC, the PLL, the regulators and the reference");
        return;
    }
    /* The reference does nothing here, and esp-hal sets it without opening it. */
    uint32_t shut = block == ANA_ULP ? 0 : c->analog[ANA_CONFIG] & analog_opens(block);
    if (shut || (block == ANA_SAR && c->analog[ANA_CONFIG2] & ANA_SAR_OFF))
        nh_fault(p, "the analog registers of block 0x%02x are used while they are off (ANA_CONFIG)", (unsigned)block);
    if (value & ANA_WRITE)
        r[which] = value >> 16 & 0xff;
    if (block == ANA_PLL)
        c->pll_set = !(c->rtc[RTC_OPTIONS0] & PLL_FORCE_PD) && pll_good(r);
    c->analog[ANA_BUS] = (value & 0xffff) | (uint32_t)r[which] << 16;
}

/* ------------------------------------------------------------- the eFuses */

/* TRM 4.5. The keys and the data of users behind these are not modelled. Of the first six words, with what a maker of
 * devices burns, nothing is burnt. */
enum { EFUSE_REPEATED = 0x2c / 4, EFUSE_FACTORY = 0x44 / 4, EFUSE_PART1 = 0x5c / 4, EFUSE_WORDS_OF_PART = 8 };
static const reg efuse_regs[] = {
    {EFUSE_REPEATED, 1, PLAIN, 0, 0, "EFUSE_RD_WR_DIS_REG"},
    {EFUSE_REPEATED + 1, 5, PLAIN, 0, 0, "EFUSE_RD_REPEAT_DATAn_REG"},
    {EFUSE_FACTORY, 6, PLAIN, 0, 0, "EFUSE_RD_MAC_SPI_SYS_n_REG"},
    {EFUSE_PART1, EFUSE_WORDS_OF_PART, PLAIN, 0, 0, "EFUSE_RD_SYS_PART1_DATAn_REG"},
};

/* What the factory has burnt: a chip in the middle of what the fields can hold. */
enum { INIT_CODE = 1700, CODE_AT_1370_MV = 2030 };

static void efuse_burn(uint32_t *part, uint32_t first, uint32_t bits, uint32_t value) {
    for (uint32_t i = 0; i < bits; i++)
        part[(first + i) / 32] |= (value >> i & 1) << ((first + i) % 32);
}

static void efuse_init(const nh_part *p, chip *c) {
    /* The places are those of ESP-IDF's esp_efuse_table.csv. The address 00:00:5e:00:53:xx is one of those that RFC
     * 7042 keeps for examples, so no real chip has it; each device of a chain has its own. */
    uint32_t *factory = &c->efuse[EFUSE_FACTORY];
    efuse_burn(factory, 0, 32, 0x5e005300 | ((uint32_t)nh_node(p) & 0xff));
    efuse_burn(factory, 114, 3, 4); /* revision 0.4, as the chip of examples/truth */
    efuse_burn(factory, 123, 3, 1); /* 4 MB of flash in the package; what made it is left out */
    uint32_t *part = &c->efuse[EFUSE_PART1];
    efuse_burn(part, 128, 2, 1); /* version of this block: with calibration */
    efuse_burn(part, 178, 10, INIT_CODE - 1000);
    efuse_burn(part, 218, 10, CODE_AT_1370_MV - 2000);
}

/* ----------------------------------------------------------- the converter */

enum {
    ADC_CTRL,
    ADC_CTRL2,
    ADC_FSM_WAIT = 0x0c / 4,
    ADC_PATTERN = 0x18 / 4,
    ADC_ONETIME = 0x20 / 4,
    ADC_ARB = 0x24 / 4,
    ADC_DATA = 0x2c / 4,
    ADC_ENA = 0x40 / 4,
    ADC_RAW,
    ADC_ST,
    ADC_CLR,
    ADC_DMA = 0x50 / 4,
    ADC_CLKM = 0x54 / 4,
};
#define ADC_START BIT(29)
#define ADC_SECOND BIT(30)
#define ADC_FIRST BIT(31)
#define ADC_DONE BIT(31)
#define ADC_GATED BIT(6)
#define ADC_CLK_EN BIT(20)

static const reg adc_regs[] = {
    {ADC_CTRL, 1, PLAIN, 0x40038240, BIT(23) | 7 << 15 | 0xff << 7 | ADC_GATED | 3 << 27, "APB_SARADC_CTRL_REG"},
    /* Conversions one after the other by a timer, with their results for the DMA. ESP-IDF has them made at its start
     * for nobody but the generator of random numbers. They are not made here: the DMA refuses the ADC. */
    {ADC_CTRL2, 1, PLAIN, 0xa1fe, 0x1ffffff & ~BIT(11), "APB_SARADC_CTRL2_REG"},
    {ADC_PATTERN, 2, PLAIN, 0, 0xffffff, "APB_SARADC_SAR_PATT_TABn_REG"},
    {ADC_DMA, 1, PLAIN, 0xff, 0xc000ffff, "APB_SARADC_DMA_CONF_REG"},
    {ADC_FSM_WAIT, 1, PLAIN, 0xff0808, 0xffffff, "APB_SARADC_FSM_WAIT_REG"},
    {ADC_ONETIME, 1, PLAIN, 0x1a000000, 0xff800000, "APB_SARADC_ONETIME_SAMPLE_REG"},
    {ADC_DATA, 1, PLAIN, 0, 0, "APB_SARADC_1_DATA_STATUS_REG"},
    {ADC_ENA, 1, PLAIN, 0, ADC_DONE, "APB_SARADC_INT_ENA_REG"},
    {ADC_RAW, 1, PLAIN, 0, 0, "APB_SARADC_INT_RAW_REG"},
    {ADC_ST, 1, SHOWN, 0, 0, "APB_SARADC_INT_ST_REG"},
    {ADC_CLR, 1, ACTS, 0, ~0u, "APB_SARADC_INT_CLR_REG"},
    {ADC_CLKM, 1, PLAIN, 4, 0x7fffff, "APB_SARADC_CLKM_CONF_REG"},
};

static void adc_irqs(chip *c) {
    source(c, SOURCE_ADC, c->adc[ADC_RAW] & c->adc[ADC_ENA]);
}

/* The error in mV of a voltage that is worked out from the code in proportion to that at 1370 mV, with
 * 12 dB of attenuation: ESP-IDF, components/esp_adc/esp32c3/curve_fitting_coefficients.c */
static double curve(double mv) {
    return -1.4912262772850453 +
           mv *
               (-0.0228549975564099 + mv * (0.0000356391935717 + mv * (-0.0000000179964582 + mv * 0.0000000000042046)));
}

/* DS table 5-6: what is left of the error after the calibration */
#define ADC_ERROR_MV 35

static uint32_t adc_code(nh_part *p, const chip *c, int pad) {
    double mv = nh_volts(p, pin_of_pad[pad]) * 1000 + ADC_ERROR_MV * nh_stimulus(p, STIM_ADC_ERROR), straight = mv;
    for (int i = 0; i < 20; i++) /* the curve is flat, so this gets there quickly */
        straight = mv + curve(straight);
    double code = straight * CODE_AT_1370_MV / 1370 + 0.5;
    (void)c;
    if (code >= 4096)
        nh_note_once(p, "GPIO%d has %.2f V, which is more than its converter can tell", pad,
                     nh_volts(p, pin_of_pad[pad]));
    return code < 0 ? 0 : code > 4095 ? 4095 : (uint32_t)code;
}

/* Of the clock of the controller. `CLK_SEL`: ESP-IDF and the TRM do not agree about 1 and 2; both mean the 80 MHz with
 * 2 here, as in ESP-IDF. Without DIV_A there is no fraction, and with one a real chip takes as long as with a whole
 * period more, whether that says 1/4, 1/2, 3/4 or 1 (examples/truth/handover). */
static nh_time adc_tick(nh_part *p, const chip *c) {
    uint32_t clkm = c->adc[ADC_CLKM], more = clkm >> 8 & 63 && clkm >> 14 & 63 ? 1 : 0;
    if (clkm >> 21 != 2 || !(clkm & ADC_CLK_EN))
        refuse(p, "an ADC clock other than APB_CLK (APB_SARADC_CLK_SEL)");
    return apb_period(c) * ((clkm & 0xff) + 1 + more);
}

static void adc_start(nh_part *p, chip *c, uint32_t value) {
    int channel = (int)(value >> 25 & 15);
    if (value & ADC_SECOND || !(value & ADC_FIRST) || channel > 4) {
        refuse(p, "a conversion by anything but SAR ADC1 of its channels 0 to 4");
        return;
    }
    if ((value >> 23 & 3) != 3) {
        refuse(p, "an attenuation other than 12 dB (APB_SARADC_ONETIME_ATTEN = 3)");
        return;
    }
    uint32_t code = (uint32_t)(c->sar[SAR_CODE_HIGH] & 15) << 8 | c->sar[SAR_CODE_LOW];
    if (code != INIT_CODE || (c->sar[SAR_DREF] >> 4 & 7) != 1)
        nh_fault(p, "the ADC converts without the initial code from its eFuses, so nobody knows what comes out");
    if (c->mux[MUX_PAD + channel] & (FUN_WPU | FUN_WPD) || pad_drives(p, c, channel) != NH_Z)
        nh_note(p, "IO%d is measured while the chip itself drives or pulls it", channel);
    c->adc_code = adc_code(p, c, channel);
    nh_converted(p, pin_of_pad[channel], c->adc_code);
    /* The controller waits, by its own clock, for the two times in APB_SARADC_FSM_WAIT and 19 clocks that no document
     * mentions, and then takes 20 bits with that clock divided by SAR_CLK_DIV: so a real chip took 1196 cycles of 80
     * MHz where the divider was 2, 876 with 1, 1516 with 3, and up to 150 more now and then, which are left out
     * (examples/truth/handover). The TRM wants 2 at least in 34.2.3; ESP-IDF and others set 1, and it works. */
    uint32_t waits = c->adc[ADC_FSM_WAIT], before = (waits & 0xff) + (waits >> 8 & 0xff) + 19;
    uint32_t divider = c->adc[ADC_CTRL] >> 7 & 0xff;
    if (!divider)
        nh_fault(p, "APB_SARADC_SAR_CLK_DIV is 0, which no document allows");
    wait_for(c, WAIT_ADC, c->now + (before + 20 * divider) * adc_tick(p, c));
}

static void adc_due(chip *c) {
    c->adc[ADC_DATA] = c->adc_code;
    c->adc[ADC_RAW] |= ADC_DONE;
    adc_irqs(c);
}

static void adc_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    if (at == ADC_ONETIME && value & ~old & ADC_START)
        adc_start(p, c, value);
    if (at == ADC_CLR)
        c->adc[ADC_RAW] &= ~value;
    adc_irqs(c);
}

static uint32_t adc_reads(const chip *c) {
    return c->adc[ADC_RAW] & c->adc[ADC_ENA];
}

static void adc_reset(chip *c) {
    wait_for(c, WAIT_ADC, NEVER);
    adc_irqs(c);
}
