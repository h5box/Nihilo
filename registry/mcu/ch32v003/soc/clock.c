/* clock.c - oscillators, PLL, the system clock and its dividers (RCC, RM chapter 3), and
 * the wait states of the flash (RM chapter 16). */

enum {
    RCC_CTLR = 0x00,
    RCC_CFGR0 = 0x04,
    RCC_INTR = 0x08,
    RCC_APB2PRSTR = 0x0c,
    RCC_APB1PRSTR = 0x10,
    RCC_AHBPCENR = 0x14,
    RCC_APB2PCENR = 0x18,
    RCC_APB1PCENR = 0x1c,
    RCC_RSTSCKR = 0x24,
};

/* RCC_CTLR */
#define HSION BIT(0)
#define HSIRDY BIT(1)
#define HSITRIM 0xf8u
#define HSEON BIT(16)
#define HSEBYP BIT(18)
#define CSSON BIT(19)
#define PLLON BIT(24)
#define PLLRDY BIT(25)
/* RCC_CFGR0 */
#define SW 3u
#define SWS 0xcu
#define HPRE 0xf0u
#define ADCPRE 0xf800u
#define PLLSRC BIT(16)
#define MCO (7u << 24)
#define SW_HSE 1u /* 0 is the internal oscillator */
#define SW_PLL 2u
/* RCC_INTR: flags, their enables 8 bits up, what clears them 16 bits up */
#define LSIRDYF BIT(0)
#define PLLRDYF BIT(4)
#define RCC_ENABLES 0x1d00u
#define RMVF BIT(24) /* of RCC_RSTSCKR */

#define HSI_HERTZ 24e6
#define HSI_STEP 60e3 /* of HSITRIM, RM 3.4.1 */
/* The PLL's time to lock is not published. */
#define PLL_LOCK (100 * NH_US)
#define LSI_START (80 * NH_US) /* DS table 3-12 */
/* Not published either. A program that does not wait for SWS notices. */
enum { SWITCH_CYCLES = 8 };

#define AHB_UNITS (AHB_DMA | AHB_SRAM)
#define APB2_UNITS (APB2_AFIO | APB2_GPIOA | APB2_GPIOC | APB2_GPIOD | APB2_ADC | APB2_TIM1 | APB2_SPI | APB2_USART)
#define APB1_UNITS (APB1_TIM2 | APB1_WWDG | APB1_I2C | APB1_PWR)

/* RM 3.4.2, HPRE */
static uint32_t hclk_divider(uint32_t cfgr0) {
    uint32_t code = (cfgr0 & HPRE) >> 4;
    return code < 8 ? code + 1 : code == 8 ? 2 : BIT(code - 7);
}

static double sysclk(const chip *c, double hsi) {
    return (c->cfgr0 & SWS) >> 2 == SW_PLL ? 2 * hsi : hsi;
}

static double hclk(const chip *c) {
    return c->period_fs ? 1e15 / (double)c->period_fs : 0;
}

/* Brings the clock in line with the registers and with the oscillator, which is
 * off by some part, and which HSITRIM moves in steps from its middle. */
static void clock_update(nh_part *p, chip *c) {
    if (c->standby)
        return;
    double steps = (double)((c->rcc_ctlr & HSITRIM) >> 3) - 16;
    double hsi = (HSI_HERTZ + steps * HSI_STEP) * (1 + nh_stimulus(p, STIM_CLOCK_ERROR));
    double fast = sysclk(c, hsi);
    /* RM 16.3.1; the tolerance of the oscillator is allowed for in the limit. */
    if (fast > 25e6 && !c->latency)
        nh_fault(p, "SYSCLK is %.0f MHz, but the flash is still set to no wait state (RM 16.3.1)", fast / 1e6);
    set_clock(p, c, (uint64_t)(1e15 * hclk_divider(c->cfgr0) / fast + 0.5), c->latency);
    supply_current(p, c);
}

static void rcc_irq(chip *c) {
    irq_line(c, IRQ_RCC, c->rcc_intr & c->rcc_intr >> 8 & 0x9f);
}

static void switch_due(nh_part *p, chip *c) {
    uint32_t to = c->cfgr0 & SW;
    /* RM 3.3.5.1: the switch happens once the new clock is ready. */
    if (to == SW_PLL && !(c->rcc_ctlr & PLLRDY))
        return;
    c->cfgr0 = (c->cfgr0 & ~SWS) | to << 2;
    clock_update(p, c);
}

static void pll_due(nh_part *p, chip *c) {
    (void)p;
    c->rcc_ctlr |= PLLRDY;
    c->rcc_intr |= PLLRDYF;
    rcc_irq(c);
    if ((c->cfgr0 & SW) == SW_PLL)
        wait_for(c, WAIT_SWITCH, c->cycle + SWITCH_CYCLES);
}

static bool lsi_wanted(const chip *c) {
    return (c->rstsckr & LSION) || iwdg_running(c);
}

/* The independent watchdog switches the slow oscillator on by itself. */
static void lsi_update(nh_part *p, chip *c) {
    if (!lsi_wanted(c)) {
        c->rstsckr &= ~LSIRDY;
        wait_for(c, WAIT_LSI, NEVER);
    } else if (!(c->rstsckr & LSIRDY) && c->due[WAIT_LSI] == NEVER) {
        wait_for(c, WAIT_LSI, c->now + LSI_START);
    }
    awu_plan(c);
    supply_current(p, c);
}

/* The slow oscillator takes its frequency. What counts its ticks goes on from here. */
static void lsi_tune(nh_part *p, chip *c) {
    nh_time tick = (nh_time)(NH_S / nh_stimulus(p, STIM_SLOW_CLOCK) + 0.5), before = c->lsi_tick;
    if (tick == before)
        return;
    if (before && c->due[WAIT_AWU] != NEVER)
        wait_for(c, WAIT_AWU, c->now + (nh_time)((double)(c->due[WAIT_AWU] - c->now) * tick / before));
    if (before)
        iwdg_sync(c);
    c->lsi_tick = tick;
    if (before)
        iwdg_plan(c);
}

static void lsi_due(nh_part *p, chip *c) {
    (void)p;
    c->rstsckr |= LSIRDY;
    c->rcc_intr |= LSIRDYF;
    rcc_irq(c);
    iwdg_clocked(c);
    awu_plan(c);
}

/* RM 3.4.1 and 3.4.2: CSSON watches the external oscillator once that is ready, HSEBYP says what it is and PLLSRC
 * who drives the PLL. Without HSEON, and while the PLL is off, they do nothing but keep what is written. */
static void rcc_write_ctlr(nh_part *p, chip *c, uint32_t value) {
    if (value & HSEON)
        refuse(p, "the external oscillator (HSEON in RCC_CTLR)");
    if (value & PLLON && c->cfgr0 & PLLSRC)
        refuse(p, "the external oscillator as source of the PLL");
    bool pll = (c->cfgr0 & SWS) >> 2 == SW_PLL;
    /* RM 3.4.1: what drives the system clock stays on. */
    if (!(value & HSION))
        nh_fault(p, "HSION in RCC_CTLR is cleared, but HSI is the only oscillator there is");
    if (pll && !(value & PLLON))
        nh_fault(p, "PLLON in RCC_CTLR is cleared while the PLL drives the system clock");
    uint32_t old = c->rcc_ctlr;
    c->rcc_ctlr =
        (old & (PLLRDY | 0xff00)) | (value & (HSITRIM | PLLON | HSEBYP | CSSON)) | (pll ? PLLON : 0) | HSION | HSIRDY;
    if (!(c->rcc_ctlr & PLLON)) {
        c->rcc_ctlr &= ~PLLRDY;
        wait_for(c, WAIT_PLL, NEVER);
    } else if (!(old & PLLON)) {
        wait_for(c, WAIT_PLL, c->now + PLL_LOCK);
    }
    clock_update(p, c);
}

static void rcc_write_cfgr0(nh_part *p, chip *c, uint32_t value) {
    if (value & MCO)
        refuse(p, "the clock output MCO");
    if (value & PLLSRC && c->rcc_ctlr & PLLON)
        refuse(p, "the external oscillator as source of the PLL");
    if ((value & SW) == SW_HSE)
        refuse(p, "the external oscillator as system clock");
    if ((value & SW) == 3)
        nh_fault(p, "SW in RCC_CFGR0 is set to 3, which RM 3.4.2 does not allow");
    adc_clock_changes(p, c, value);
    uint32_t can = SW | HPRE | ADCPRE | PLLSRC;
    bool other = ((value & SW) << 2) != (c->cfgr0 & SWS);
    c->cfgr0 = (c->cfgr0 & SWS) | (value & can);
    wait_for(c, WAIT_SWITCH, other ? c->cycle + SWITCH_CYCLES : NEVER);
    clock_update(p, c);
}

/* Peripherals whose reset bit is set go to their initial state. */
static void rcc_reset_units(nh_part *p, chip *c) {
    uint32_t two = c->apb2_reset, one = c->apb1_reset;
    if (two & APB2_AFIO)
        afio_reset(p, c);
    if (two & APB2_GPIOA)
        gpio_reset(p, c, 0);
    if (two & APB2_GPIOC)
        gpio_reset(p, c, 1);
    if (two & APB2_GPIOD)
        gpio_reset(p, c, 2);
    if (two & APB2_ADC)
        adc_reset(p, c);
    if (two & APB2_TIM1)
        timer_reset(p, c, 0);
    if (one & APB1_TIM2)
        timer_reset(p, c, 1);
    if (two & APB2_USART)
        usart_reset(p, c);
    if (one & APB1_I2C)
        i2c_reset(p, c);
    if (one & APB1_WWDG)
        wwdg_reset(c);
    if (one & APB1_PWR)
        pwr_reset(p, c);
}

/* Clocks of peripherals come and go. Their work is settled up to now before it
 * and planned anew after it. */
static void units_switched(nh_part *p, chip *c, uint32_t ahb, uint32_t apb2, uint32_t apb1) {
    if (!(ahb & AHB_SRAM))
        refuse(p, "a RAM that stops in Sleep (SRAMEN in RCC_AHBPCENR)");
    timer_sync(p, c, 0);
    timer_sync(p, c, 1);
    wwdg_sync(p, c);
    if (c->apb2_on & ~apb2 & APB2_USART)
        usart_stops(p, c);
    if (c->apb2_on & ~apb2 & APB2_ADC)
        adc_stops(p, c);
    if (c->apb1_on & ~apb1 & APB1_I2C)
        i2c_stops(p, c);
    c->ahb_on = ahb & AHB_UNITS;
    c->apb2_on = apb2 & APB2_UNITS;
    c->apb1_on = apb1 & APB1_UNITS;
    units_open(p, c);
    pins_inputs(p, c);
    timer_plan(c, 0);
    timer_plan(c, 1);
    wwdg_plan(c);
    dma_look(c);
    supply_current(p, c);
}

static uint32_t rcc_read(nh_part *p, chip *c, uint32_t reg) {
    stays(p, c, NEVER);
    switch (reg) {
    case RCC_CTLR:
        return c->rcc_ctlr;
    case RCC_CFGR0:
        return c->cfgr0;
    case RCC_INTR:
        return c->rcc_intr;
    case RCC_APB2PRSTR:
        return c->apb2_reset;
    case RCC_APB1PRSTR:
        return c->apb1_reset;
    case RCC_AHBPCENR:
        return c->ahb_on;
    case RCC_APB2PCENR:
        return c->apb2_on;
    case RCC_APB1PCENR:
        return c->apb1_on;
    case RCC_RSTSCKR:
        return c->rstsckr | c->reset_flags;
    }
    no_register(p, "RCC", reg);
    return 0;
}

static void rcc_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    switch (reg) {
    case RCC_CTLR:
        rcc_write_ctlr(p, c, value);
        return;
    case RCC_CFGR0:
        rcc_write_cfgr0(p, c, value);
        return;
    case RCC_INTR:
        c->rcc_intr = (c->rcc_intr & 0xff & ~(value >> 16)) | (value & RCC_ENABLES);
        rcc_irq(c);
        return;
    case RCC_APB2PRSTR:
        c->apb2_reset = value & APB2_UNITS;
        units_open(p, c);
        rcc_reset_units(p, c);
        return;
    case RCC_APB1PRSTR:
        c->apb1_reset = value & APB1_UNITS;
        units_open(p, c);
        rcc_reset_units(p, c);
        return;
    case RCC_AHBPCENR:
        units_switched(p, c, value, c->apb2_on, c->apb1_on);
        return;
    case RCC_APB2PCENR:
        units_switched(p, c, c->ahb_on, value, c->apb1_on);
        return;
    case RCC_APB1PCENR:
        units_switched(p, c, c->ahb_on, c->apb2_on, value);
        return;
    case RCC_RSTSCKR:
        if (value & RMVF)
            c->reset_flags = 0;
        c->rstsckr = (c->rstsckr & LSIRDY) | (value & LSION);
        lsi_update(p, c);
        return;
    }
    no_register(p, "RCC", reg);
}

/* ------------------------------------------------- flash interface, RM 16.3 */

enum { FLASH_ACTLR = 0x00, FLASH_STATR = 0x0c, FLASH_CTLR = 0x10, FLASH_OBR = 0x1c, FLASH_WPR = 0x20 };

static uint32_t flash_read(nh_part *p, chip *c, uint32_t reg) {
    switch (reg) {
    case FLASH_ACTLR:
        return c->latency;
    case FLASH_STATR:
        return 0x8000; /* locked */
    case FLASH_CTLR:
        return 0x8080; /* locked */
    case FLASH_OBR:
        return 0x03ffffdc; /* the factory's option bytes, see power.c */
    case FLASH_WPR:
        return 0xffff;
    }
    no_register(p, "the flash interface", reg);
    return 0;
}

static void flash_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    if (reg != FLASH_ACTLR) {
        refuse(p, "writing flash");
        return;
    }
    if (value > 1)
        nh_fault(p, "FLASH_ACTLR is set to %u, but there are only 0 and 1 wait states", (unsigned)value);
    c->latency = value & 1;
    clock_update(p, c);
}
