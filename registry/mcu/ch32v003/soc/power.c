/* power.c - resets (RM 3.2), the supply, its detector and the low-power modes (PWR, RM chapter
 * 2), the current drawn, and the words written in the factory. */

enum { PWR_CTLR = 0x00, PWR_CSR = 0x04, PWR_AWUCSR = 0x08, PWR_AWUWR = 0x0c, PWR_AWUPSC = 0x10 };
#define PVDE BIT(4)
#define PVDO BIT(2)
#define AWUEN BIT(1)

/* DS table 3-4 gives 1 to 21 ms after power-on, typically 1.5 ms, and more with the setting
 * of RST_MODE; as shipped that is 12 ms in which NRST counts for nothing (RM 16.5). The
 * boot loader, in which a chip starts as shipped, is not counted: its
 * duration is not published. */
#define POWER_ON_DELAY (1500 * NH_US + 12 * NH_MS)
#define RESET_DELAY (300 * NH_US)
#define PVD_POLL (100 * NH_US) /* nothing reports a change of the supply */

/* ----------------------------------------------------------------- resets */

static void ask_reset(chip *c, uint32_t cause) {
    c->reset_wanted |= cause;
    wait_for(c, WAIT_CORE, c->now);
}

/* Registers and RAM hold anything at power-on; the same anything each time. */
static uint32_t rubbish(uint32_t n) {
    n = (n + 0x9e3779b9u) * 0x85ebca6bu;
    n = (n ^ n >> 13) * 0xc2b2ae35u;
    return n ^ n >> 16;
}

/* What is not 0 after a reset, RM chapters 2 to 16. */
static void initial_values(chip *c) {
    for (int i = 0; i < WAITS; i++)
        c->due[i] = NEVER;
    c->rcc_ctlr = 16 << 3 | HSION | HSIRDY;
    c->cfgr0 = 2 << 4; /* HCLK = 8 MHz */
    c->ahb_on = AHB_SRAM;
    c->awuwr = 0x3f;
    for (int port = 0; port < 3; port++)
        gpio_clear(c, port);
    timer_init(&c->tim[0]);
    timer_init(&c->tim[1]);
    usart_init(c);
    i2c_init(c);
    adc_init(c);
    iwdg_init(c);
    wwdg_init(c);
}

static void chip_reset(nh_part *p, chip *c, uint32_t cause) {
    nh_core_reset(p);
    usart_unwire(p, c);
    memset((char *)c + offsetof(chip, due), 0, sizeof *c - offsetof(chip, due));
    c->replan = true;
    c->reset_wanted = 0;
    c->cpu.bitten = (cause & (RESET_IWDG | RESET_WWDG)) != 0;
    c->reset_flags |= cause;
    if (cause & RESET_POWER)
        memset(c->debug_data, 0, sizeof c->debug_data);
    for (uint32_t i = 1; i < 32; i++)
        c->cpu.x[i] = rubbish(i);
    c->cpu.pc = 0;
    c->cpu.asleep = 1;
    c->sleep = HALTED;
    initial_values(c);
    units_open(p, c);
    clock_update(p, c);
    c->seen = 0;
    pads_refresh(p, c);
    pins_inputs(p, c);
    if (c->raw & BIT(PD7))
        wait_for(c, WAIT_START, c->now + RESET_DELAY);
}

static void power_up(nh_part *p, chip *c) {
    lsi_tune(p, c);
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
    for (int pad = 0; pad < PADS; pad++)
        if ((BONDED & BIT(pad)) && nh_level(p, pin_of_pad[pad]))
            c->raw |= BIT(pad);
    c->powering_up = true;
    /* As shipped, the boot loader runs first and hands over by a software reset, so
     * that flag is set too. An inference from WCH's own example of a loader. */
    chip_reset(p, c, RESET_POWER | RESET_PIN | RESET_SOFTWARE);
    wait_for(c, WAIT_START, c->now + POWER_ON_DELAY);
}

static void start_due(nh_part *p, chip *c) {
    c->powering_up = false;
    if (!(c->raw & BIT(PD7)) || !nh_firmware_of(p))
        return;
    c->sleep = AWAKE;
    supply_current(p, c);
    nh_core_resume(p, 0);
}

static void reset_pin(nh_part *p, chip *c, bool high) {
    (void)p;
    if (c->powering_up)
        return;
    if (high)
        wait_for(c, WAIT_START, c->now + RESET_DELAY);
    else
        ask_reset(c, RESET_PIN);
}

/* ------------------------------------------------------------ low power */

/* RM 2.3.3: all fast clocks stop, everything else keeps its state. */
static void enter_standby(nh_part *p, chip *c) {
    c->standby = true;
    c->rcc_ctlr &= ~(PLLON | PLLRDY);
    c->cfgr0 &= ~(SW | SWS);
    wait_for(c, WAIT_PLL, NEVER);
    wait_for(c, WAIT_SWITCH, NEVER);
    set_clock(p, c, 0, c->latency);
}

static void leave_standby(nh_part *p, chip *c) {
    c->standby = false;
    clock_update(p, c);
    pins_inputs(p, c);
}

/* RM 2.4.5, AWUPSC */
static uint32_t awu_divider(uint32_t code) {
    if (code >= 14)
        return code == 14 ? 10240 : 61440;
    return code ? BIT(code - 1) : 1;
}

static void awu_plan(chip *c) {
    if (!(c->awucsr & AWUEN) || !(c->rstsckr & LSIRDY)) {
        wait_for(c, WAIT_AWU, NEVER);
    } else if (c->due[WAIT_AWU] == NEVER) {
        uint64_t ticks = (uint64_t)(c->awuwr + 1) * awu_divider(c->awupsc);
        wait_for(c, WAIT_AWU, c->now + ticks * c->lsi_tick);
    }
}

static void awu_due(nh_part *p, chip *c) {
    (void)p;
    exti_edge(c, EXTI_AWU, true);
    exti_edge(c, EXTI_AWU, false);
    awu_plan(c);
}

/* -------------------------------------------------------- supply detector */

static void pvd_check(nh_part *p, chip *c) {
    /* RM 2.4.1, PLS: thresholds for a rising and for a falling supply */
    static const double limits[8][2] = {{2.85, 2.7}, {3.05, 2.9}, {3.3, 3.15}, {3.5, 3.3},
                                        {3.7, 3.5},  {3.9, 3.7},  {4.1, 3.9},  {4.4, 4.2}};
    bool on = c->pwr_ctlr & PVDE;
    bool low = on && nh_volts(p, PIN_VDD) < limits[c->pwr_ctlr >> 5][c->low_supply ? 0 : 1];
    if (low != c->low_supply) {
        c->low_supply = low;
        exti_edge(c, EXTI_PVD, low);
    }
    wait_for(c, WAIT_PVD, on ? c->now + PVD_POLL : NEVER);
}

static void pvd_due(nh_part *p, chip *c) {
    pvd_check(p, c);
}

static void pwr_reset(nh_part *p, chip *c) {
    c->pwr_ctlr = c->awucsr = c->awupsc = 0;
    c->awuwr = 0x3f;
    awu_plan(c);
    pvd_check(p, c);
}

static uint32_t pwr_read(nh_part *p, chip *c, uint32_t reg) {
    stays(p, c, NEVER);
    switch (reg) {
    case PWR_CTLR:
        return c->pwr_ctlr;
    case PWR_CSR:
        return c->low_supply ? PVDO : 0;
    case PWR_AWUCSR:
        return c->awucsr;
    case PWR_AWUWR:
        return c->awuwr;
    case PWR_AWUPSC:
        return c->awupsc;
    }
    no_register(p, "PWR", reg);
    return 0;
}

static void pwr_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    switch (reg) {
    case PWR_CTLR:
        c->pwr_ctlr = value & 0xf2;
        pvd_check(p, c);
        return;
    case PWR_AWUCSR:
        c->awucsr = value & AWUEN;
        break;
    case PWR_AWUWR:
        c->awuwr = value & 0x3f;
        break;
    case PWR_AWUPSC:
        c->awupsc = value & 15;
        break;
    default:
        no_register(p, "PWR", reg);
        return;
    }
    wait_for(c, WAIT_AWU, NEVER);
    awu_plan(c);
}

/* ---------------------------------------------------------------- current */

/* DS tables 3-6-1 to 3-7-2, running from HSI, in amperes. */
static const struct {
    double hertz;
    double run[2][2]; /* [3.3 V, 5 V][peripheral clocks off, on] */
    double sleep[2];  /* [peripheral clocks off, on] */
} draws[] = {
    {0.75e6, {{1.1e-3, 1.1e-3}, {1.4e-3, 1.5e-3}}, {0.4e-3, 0.5e-3}},
    {8e6, {{2.0e-3, 2.4e-3}, {2.8e-3, 3.2e-3}}, {0.6e-3, 1.0e-3}},
    {16e6, {{3.3e-3, 4.0e-3}, {4.4e-3, 5.2e-3}}, {1.0e-3, 1.8e-3}},
    {24e6, {{3.5e-3, 4.6e-3}, {4.6e-3, 5.7e-3}}, {1.0e-3, 2.1e-3}},
    {48e6, {{4.0e-3, 6.4e-3}, {5.1e-3, 7.4e-3}}, {1.7e-3, 4.1e-3}},
};
enum { DRAWS = sizeof draws / sizeof *draws };

static double between(double a, double b, double part) {
    return a + (b - a) * part;
}

/* Which part of the difference between all clocks off and on is due. The
 * datasheet does not tell the peripherals apart, so each counts the same. */
static double units_on(const chip *c) {
    int all = 1 + __builtin_popcount(APB2_UNITS) + __builtin_popcount(APB1_UNITS);
    int on = (c->ahb_on & AHB_DMA ? 1 : 0) + __builtin_popcount(c->apb2_on) + __builtin_popcount(c->apb1_on);
    return (double)on / all;
}

static double draw(const chip *c, int row, double volts) {
    double on = units_on(c);
    if (c->sleep != AWAKE)
        return between(draws[row].sleep[0], draws[row].sleep[1], on);
    double at3 = between(draws[row].run[0][0], draws[row].run[0][1], on);
    double at5 = between(draws[row].run[1][0], draws[row].run[1][1], on);
    return between(at3, at5, (volts - 3.3) / 1.7);
}

/* What the chip takes in standby when an input hangs between the levels. No document of WCH has a number. This
 * one is an estimate: the notes of the project ch32fun on standby say "Floating input pin will cause 100uA standby
 * current", without the voltage and the number of pins, so any number of them takes the same here. */
#define HANGING_AMPS 100e-6

static void supply_current(nh_part *p, chip *c) {
    double amps;
    if (c->standby) {
        amps = inputs_hang(p, c) ? HANGING_AMPS : lsi_wanted(c) ? 9.1e-6 : 7.6e-6; /* DS table 3-8 */
    } else {
        double f = hclk(c), volts = nh_volts(p, PIN_VDD);
        int row = 0;
        while (row < DRAWS - 2 && f > draws[row + 1].hertz)
            row++;
        double part = (f - draws[row].hertz) / (draws[row + 1].hertz - draws[row].hertz);
        amps = between(draw(c, row, volts), draw(c, row + 1, volts), part);
        amps += adc_powered(c) ? 370e-6 : 0; /* DS table 3-23 */
    }
    if (amps != c->amps)
        nh_load(p, PIN_VDD, amps);
    c->amps = amps;
}

/* ------------------------------------------------------ words of the factory */

/* Option bytes as shipped, RM 16.5: each is followed by its inverse. */
static const uint8_t option_bytes[] = {0xa5, 0x5a, 0xf7, 0x08, 0xff, 0x00, 0xff, 0x00, 0xff, 0x00, 0xff, 0x00};

/* RM chapter 15 and what WCH's own library reads. Every chip of a chain has a
 * unique number of its own, as in life. */
static uint32_t factory_word(const nh_part *p, uint32_t addr) {
    switch (addr) {
    case 0x1ffff7c4: /* chip version, as WCH's DBGMCU_GetCHIPID() reads it */
        return 0x00300500;
    case 0x1ffff7d4: /* HSITRIM for the PLL */
        return 0xffffff10;
    case 0x1ffff7e0: /* flash size in KiB */
        return 0xffff0010;
    case 0x1ffff7e8:
        return 0x4e49abcd + (uint32_t)nh_node(p);
    case 0x1ffff7ec:
        return 0x48494c4f;
    case 0x1ffff7f0:
        return 0xffffffff;
    }
    if (addr - 0x1ffff800 < sizeof option_bytes)
        return assemble(option_bytes + (addr - 0x1ffff800), 4);
    return ~0u;
}

static uint32_t factory_read(nh_part *p, chip *c, uint32_t addr, int bytes) {
    (void)c;
    if (addr < 0x1ffff7c0)
        refuse(p, "reading the boot loader");
    return factory_word(p, addr & ~3u) >> (8 * (addr & 3)) & (~0u >> (32 - 8 * bytes));
}
