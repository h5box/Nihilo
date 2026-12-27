/* power.c - how long resets take, the supply and its registers (PWC, RM chapter 3), the current drawn, DEBUG and
 * what the factory wrote. */

enum { PWC_CTRL = 0x00, PWC_CTRLSTS = 0x04, PWC_CLR = 0x08, PWC_LDOOV = 0x10 };
#define VRSEL BIT(0)
#define LPSEL BIT(1)
#define PVMEN BIT(4)
#define VREXLPEN BIT(4) /* PWC_LDOOV */

/* DS table 16 has 890 us from the threshold to the first instruction, ES 1.3.2 some 200 us of them between the end of
 * the reset at the pins and the program. After other resets that part is taken to last as long. */
#define RESET_DELAY (200 * NH_US)
#define POWER_ON_DELAY (690 * NH_US)
#define RESET_PULSE (20 * NH_US) /* RM figure 4-2 */
/* RM 3.7.4: about three periods of the slow oscillator, here at 35 kHz */
#define VOLTAGE_DELAY (86 * NH_US)
#define SAY_BOOT0                                                                                                      \
    "BOOT0 is high at the end of a reset: the chip starts its boot loader instead of the firmware (RM 1.1.5)"

static uint32_t rubbish(uint32_t n);

static void ram_starts(chip *c) {
    for (uint32_t i = 0; i < RAM_BYTES; i++)
        c->ram[i] = (uint8_t)rubbish(i);
}

static void backup_clears(chip *c) {
    (void)c;
}

static void pwr_reset(chip *c, bool supply) {
    (void)supply;
    c->pwr.ldoov = 0x12;
    c->pwr.low = true;
}

#include "mcu/stm32f4/soc/reset.c"

/* -------------------------------------------------------- the current drawn */

/* DS table 24 at 3.3 V: with the regulator as always, and with it in its lowest mode. For the one between, VRSEL
 * without VREXLPEN, there is no number: that of the first is taken. */
static double stop_current(const chip *c) {
    return c->pwr.cr & VRSEL && c->pwr.ldoov & VREXLPEN ? 138e-6 : 275e-6;
}

/* DS tables 20 and 21, from HICK with all peripherals off: megahertz, and milliamperes while the core runs and while
 * it sleeps. Between two rows it is taken to follow a line. The current of a chip in reset is assumed to be that of a
 * core that sleeps. */
static void supply_current(nh_part *p, chip *c) {
    static const double rows[][3] = {
        {0, 0.70, 0.71},   {1, 0.81, 0.75},   {2, 0.92, 0.79},   {4, 1.14, 0.89},   {8, 1.59, 1.08},  {16, 3.09, 2.07},
        {24, 4.28, 2.73},  {36, 5.57, 3.25},  {48, 7.18, 4.09},  {64, 8.93, 4.79},  {72, 9.95, 5.29}, {108, 14.6, 7.58},
        {120, 16.1, 8.35}, {150, 19.5, 9.75}, {168, 23.4, 11.7}, {180, 25.1, 12.5},
    };
    enum { ROWS = sizeof rows / sizeof *rows };
    double mega = hertz_of(c->rcc.hclk) / 1e6;
    int column = c->held || c->core.sleeping ? 2 : 1, i = 1;
    while (i < ROWS - 1 && mega > rows[i][0])
        i++;
    double part = (mega - rows[i - 1][0]) / (rows[i][0] - rows[i - 1][0]);
    double amps = (rows[i - 1][column] + part * (rows[i][column] - rows[i - 1][column])) * 1e-3;
    if (c->stopped)
        amps = stop_current(c);
    if (amps == c->amps)
        return;
    c->amps = amps;
    nh_load(p, PIN_VDD, amps);
}

/* --------------------------------------------------------------- Deepsleep */

/* For timer.c. Nothing of the system holds a timer off: the monitor of the supply is refused, and the clock that fails
 * does it once. */
static bool system_break(const chip *c) {
    (void)c;
    return false;
}

/* RM 3.6: all clocks but the slow ones stand still. */
static void stop(nh_part *p, chip *c) {
    if (c->pwr.cr & LPSEL) {
        refuse(p, "the Standby mode (LPSEL in PWC_CTRL)");
        return;
    }
    if (c->rcc.cfgr & BIT(7))
        nh_fault(p, "AHBDIV in CRM_CFG divides the clock while the chip goes to Deepsleep: a real one never wakes from "
                    "that (errata sheet, 1.1.2)");
    if (c->flash.busy > c->now)
        refuse(p, "Deepsleep while the flash is written");
    c->stopped = true;
    c->stopped_at = rtc_count(c);
    oscillator_switch(p, c, O_PLL, false);
    oscillator_switch(p, c, O_HSE, false);
    oscillator_switch(p, c, O_HSI, false);
    pads_refresh(p, c);
    blocks_open(p, c);
    clocks_update(p, c);
}

/* It starts with HICK. DS table 33 */
static nh_time go_on(nh_part *p, chip *c) {
    c->stopped = false;
    c->rcc.cr |= HSION | HSIRDY;
    c->rcc.cfgr &= ~(SW | SWS);
    clocks_update(p, c);
    blocks_open(p, c);
    rtc_woken(c, c->stopped_at);
    return (c->pwr.cr & VRSEL && c->pwr.ldoov & VREXLPEN ? 540 : 480) * NH_US;
}

/* --------------------------------------------------------- registers of PWC */

static void voltage_due(nh_part *p, chip *c, int n) {
    (void)n;
    c->pwr.low = (c->pwr.ldoov & 3) != 3;
    clocks_update(p, c);
}

static uint32_t pwr_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    stays(p, c, NEVER);
    if (word == PWC_CTRL)
        value = c->pwr.cr;
    else if (word == PWC_LDOOV)
        value = c->pwr.ldoov;
    else if (word != PWC_CTRLSTS && word != PWC_CLR)
        no_register(p, "PWC", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void pwr_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u, was = pwr_read(p, c, n, word, 4);
    value = merged(was, value, reg & 3, bytes);
    if (word == PWC_CTRL) {
        if (value & PVMEN)
            refuse(p, "the monitor of the supply voltage (PVMEN in PWC_CTRL)");
        if (value & 0x00630000)
            refuse(p, "the pins that wake from Standby (SWPENx in PWC_CTRL)");
        c->pwr.cr = value & 0x636301f3;
    } else if (word == PWC_LDOOV) {
        if (!(value & 2))
            nh_fault(p, "LDOOVSEL in PWC_LDOOV is set to %u, which is reserved (RM 3.7.4)", (unsigned)(value & 3));
        if ((value ^ was) & 3 && (c->rcc.cfgr & SWS) >> 2 == SW_PLL)
            nh_fault(p, "the voltage of the regulator is changed while SCLK comes from the PLL (RM 3.5)");
        c->pwr.ldoov = value & 0x13;
        if ((value ^ was) & 3) {
            c->pwr.low = true;
            wait_time(c, WAIT_VOLTAGE, c->now + VOLTAGE_DELAY);
            clocks_update(p, c);
        }
    }
}

static const block_kind pwr_kind = {.read = pwr_read, .write = pwr_write};

/* ------------------------------------------------------------------- DEBUG */

/* What goes on while a debugger halts the core. There is none, so all of it can be read again and does nothing. */
static uint32_t debug_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n, (void)bytes;
    /* RM 24.4.1 and 24.4.6. Of the packages here only the one with 48 pins has PC13. */
    if (!(reg & ~3u))
        return 0x700221c0 + (IS_M416 ? 8 : 0) + (c->pin_of[PC13] == NO_PIN ? 4 : 0);
    if (reg == 0x20)
        return IS_M416 ? 0x1a00 : 0x1900;
    if (reg < 0x14)
        return c->debug[(reg >> 2) - 1];
    no_register(p, "DEBUG", reg);
    return 0;
}

static void debug_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (reg < 4 || reg >= 0x14 || bytes != 4) {
        no_register(p, "DEBUG", reg);
        return;
    }
    c->debug[(reg >> 2) - 1] = value;
}

static const block_kind debug_kind = {.read = debug_read, .write = debug_write};

/* ------------------------------------------------- what the factory wrote */

static uint32_t factory_word(nh_part *p, uint32_t addr) {
    switch (addr) {
    case 0x1ffff7e0: /* RM 1.3.2: KiB of flash, and the unique number; that of a chain differs from device to device */
        return 0xffff0000u | FLASH_BYTES / 1024;
    case 0x1ffff7e8:
        return 0x00300020u + (uint32_t)nh_node(p);
    case 0x1ffff7ec:
        return 0x5642500b;
    case 0x1ffff7f0:
        return 0x20363253;
    case 0x1ffff800: /* RM table 5-3, as Artery delivers the chip: no protection, nothing set */
        return 0xffff5aa5;
    }
    return ~0u;
}

static uint32_t factory_read(nh_part *p, uint32_t addr, int bytes) {
    if (addr >= 0x1fff8000 && addr < 0x1ffff000)
        refuse(p, "the boot loader in the boot memory");
    return factory_word(p, addr & ~3u) >> 8 * (addr & 3) & lanes(bytes);
}
