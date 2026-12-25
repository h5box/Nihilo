/* sleep.c - hal_sleep.h in the mode Light-sleep: the crystal, the PLL and the voltage of the digital part go down, and
 * RAM and registers stay.
 *
 * After TRM chapter 9. Which voltages the chip is content with while it sleeps, how its PLL is set up afterwards and
 * the order of all that are not in the manual; they are those of ESP-IDF 5.3 (Espressif, Apache-2.0: rtc_sleep.c,
 * sleep_modes.c, rtc_clk.c, clk_tree_ll.h).
 *
 * All of this runs in RAM: while the clock of the core changes nothing has to come from the flash. */
#include "hal_sleep.h"

#include "irq.h"

/* RTC_WAKEUP_ENA, TRM table 9.4-2 */
enum { WAKE_GPIO = 4, WAKE_TIMER = 8 };

static void change(volatile uint32_t *reg, uint32_t mask, uint32_t value) {
    *reg = (*reg & ~mask) | value;
}

/* ------------------------------------------------------------- the slow clock */

/* The timer of the RTC goes on in every sleep: 48 bits, some 136 kHz. */
static uint64_t rtc_now(void) {
    RTC_TIME_UPDATE = RTC_TIME_NOW;
    uint32_t low = RTC_TIME_LOW0;
    return (uint64_t)RTC_TIME_HIGH0 << 32 | low;
}

static void rtc_alarm(uint64_t when) {
    RTC_SLP_TIMER0 = (uint32_t)when;
    RTC_SLP_TIMER1 = (uint32_t)(when >> 32) & 0xffff;
    RTC_INT_CLR = RTC_INT_TIMER;
    RTC_SLP_TIMER1 |= RTC_ALARM_EN;
}

/* ---------------------------------------------------------------- the clocks */

/* The core and the bus take 40 MHz from the crystal. */
static void pll_off(void) {
    SYSTEM_SYSCLK_CONF = 0;
    RTC_OPTIONS0 |= PLL_FORCE_PD;
}

/* It forgets its settings while it is off. */
static void pll_on(void) {
    RTC_OPTIONS0 &= ~PLL_FORCE_PD;
    ANA_CONF0 = (ANA_CONF0 & ~PLL_CAL_STOPS) | PLL_CAL_RUNS;
    /* 480 MHz from 40 */
    static const uint8_t settings[][3] = {{4, 0xff, 0x6b}, {2, 0xff, 0x50}, {3, 0xff, 8},
                                          {5, 0x77, 0},    {6, 0xff, 0x63}, {9, 3, 2}};
    for (unsigned i = 0; i < sizeof settings / sizeof settings[0]; i++)
        hal_analog_set(ANA_PLL, settings[i][0], settings[i][1], settings[i][2]);
    /* ESP-IDF goes on at once. No document says how long the PLL needs, so it gets more than it had at the start: 40
     * periods of the slow oscillator, TRM register 9.8. */
    hal_delay_us(300);
    SYSTEM_SYSCLK_CONF = SOC_CLK_SEL_PLL;
}

/* ----------------------------------------------------------------- the sleep */

/* What goes down with the state "sleep", and how fast it comes back */
static void prepare(uint32_t slow_periods) {
    /* The radio is never used, so its part of the chip stays without a supply from now on. */
    RTC_DIG_ISO = (RTC_DIG_ISO & ~RADIO_NOISO) | RADIO_ISO;
    RTC_DIG_PWC = (RTC_DIG_PWC & ~RADIO_FORCE_PU) | RADIO_FORCE_PD;
    /* The regulators obey the RTC, and their registers keep what they hold at the low voltage. */
    hal_analog_set(ANA_REGULATORS, 13, 3u << 2, 0);
    RTC_ANA_CONF &= ~I2C_RESET_POR_FORCE_PD;
    change(&RTC_REGULATOR, DBOOST_FORCE_PU, REGULATOR_FORCE_PU | DBOOST_FORCE_PD);
    /* 0.6 V for the RTC and the digital part */
    hal_analog_set(ANA_REGULATORS, 5, 31, 5);
    hal_analog_set(ANA_REGULATORS, 7, 31, 5);
    RTC_BIAS_CONF = (RTC_BIAS_CONF & ~BIAS_OF_SLEEP) | 5u << 18 | BIAS_SLEEP | PD_CUR_SLEEP | VDD_DRV_SLEEP;
    SYSCON_MEM_POWER_UP = 0;
    /* The flash keeps its supply: it would need 0.7 ms to wake up. */
    RTC_SDIO_CONF &= ~(SDIO_FORCE | SDIO_PD_EN);
    RTC_OPTIONS0 &= ~XTL_FORCE_PU;
    RTC_CLK_CONF &= ~(XTAL_FORCE_NOGATING | CK8M_FORCE_PU | CK8M_FORCE_NOGATING);
    /* Periods of the slow oscillator: 1 for the PLL, 250 us for the crystal, 4 for the fast oscillator */
    uint32_t crystal = 250u * 40 * 256 / slow_periods + 1;
    change(&RTC_TIMER1, 0xffffffc0, 1u << 24 | crystal << 14 | 4u << 6);
    change(&RTC_TIMER5, 0xff00, 2u << 8);
}

/* From the crystal to the crystal. */
static void doze(void) {
    uint32_t sources = hal_wake_pins ? WAKE_GPIO | WAKE_TIMER : WAKE_TIMER;
    RTC_WAKEUP_STATE = sources << 15;
    RTC_SLP_REJECT_CONF = LIGHT_SLP_REJECT_EN | sources << 12; /* one that asks already */
    RTC_INT_CLR = RTC_INT_WAKEUP | RTC_INT_REJECT;
    RTC_STATE0 |= RTC_SLEEP_EN;
    while (!(RTC_INT_RAW & (RTC_INT_WAKEUP | RTC_INT_REJECT))) {
    }
}

/* What was given to hal_uart_write() goes out before the clocks change. */
static void uarts_flush(void) {
    for (int n = 0; n < 2; n++)
        if (SYSTEM_PERIP_CLK_EN0 & (n ? PERIP_UART1 : PERIP_UART0))
            while ((UART_STATUS(n) >> 16 & 0x3ff) || (UART_FSM_STATUS(n) >> 4 & 15)) {
            }
}

/* Up to `end`, a count of the system timer */
static void sleep_until(uint64_t end) {
    static uint32_t waking; /* counts from the alarm to the return, the last time */
    uint32_t slow = hal_slow_periods(), old = hal_irq_off(), pins[PINS];
    uint64_t rtc = rtc_now(), begun = hal_ticks();
    if (begun + waking + TICKS_PER_MS < end && !hal_wake_changed && !hal_pins_doze(pins)) {
        /* Periods of the crystal in 256 of the slow one, and 2.5 of them are a count of the system timer: 640. */
        uint64_t alarm = rtc + (end - begun - waking) * 640 / slow + 1;
        /* The pull-up has to go as well: without it a computer notices that nobody answers, and with it a real one
         * waited for good. */
        uint32_t usb = USB_CONF0;
        USB_CONF0 = (usb & ~(DP_PULLUP | USB_PAD_ENABLE)) | PAD_PULL_OVERRIDE;
        rtc_alarm(alarm);
        pll_off();
        prepare(slow);
        doze();
        pll_on();
        USB_CONF0 = usb;
        hal_adc_forget();
        /* TRM 10.5.4: the system timer stood still, and gets what the other one has counted. */
        uint64_t woke = rtc_now();
        hal_ticks_set(begun + (woke - rtc) * slow / 640);
        if (woke >= alarm)
            waking = (uint32_t)((woke - alarm) * slow / 640);
        hal_pins_woke(pins);
    }
    hal_irq_on(old);
}

/* A computer or a hub holds both wires down with 15 kohm, USB 2.0 table 7-7, and a charger does not. A wire that was
 * charged falls within 15 us then, with up to 300 pF at it. The pads leave the port for that time; the pull-up at D+
 * stays, so D+ is low only while a computer resets the bus: then the wires are its own. */
static bool wire_held_down(void) {
    uint32_t usb = USB_CONF0, minus = IO_MUX_GPIO(HAL_IO18), plus = IO_MUX_GPIO(HAL_IO19);
    uint32_t select = GPIO_FUNC_OUT_SEL(HAL_IO18), old = hal_irq_off();
    IO_MUX_GPIO(HAL_IO19) = plus | FUN_IE;
    hal_delay_us(1);
    bool low = !(GPIO_IN >> HAL_IO19 & 1);
    if (!low) {
        USB_CONF0 = usb & ~USB_PAD_ENABLE;
        GPIO_FUNC_OUT_SEL(HAL_IO18) = SIGNAL_GPIO_OUT | OEN_SEL;
        IO_MUX_GPIO(HAL_IO18) = MCU_SEL_GPIO | FUN_DRV_DEFAULT;
        GPIO_OUT_W1TS = BIT(HAL_IO18);
        GPIO_ENABLE_W1TS = BIT(HAL_IO18);
        hal_delay_us(2);
        GPIO_ENABLE_W1TC = BIT(HAL_IO18);
        hal_delay_us(15);
        IO_MUX_GPIO(HAL_IO18) |= FUN_IE; /* not before, for it draws current while the wire falls */
        hal_delay_us(1);
        low = !(GPIO_IN >> HAL_IO18 & 1);
        IO_MUX_GPIO(HAL_IO18) &= ~FUN_IE;
        GPIO_OUT_W1TC = BIT(HAL_IO18);
        if (!low) { /* nobody else takes the charge away */
            GPIO_ENABLE_W1TS = BIT(HAL_IO18);
            hal_delay_us(2);
            GPIO_ENABLE_W1TC = BIT(HAL_IO18);
        }
        IO_MUX_GPIO(HAL_IO18) = minus;
        GPIO_FUNC_OUT_SEL(HAL_IO18) = select;
        USB_CONF0 = usb;
    }
    IO_MUX_GPIO(HAL_IO19) = plus;
    hal_irq_on(old);
    return low;
}

/* It feeds the device, and in a deep sleep it would lose the port, through which programs come too. */
static bool computer(void) {
    enum { STAYS_MS = 100 };
    static bool there;
    static uint32_t seen;
    if (!(USB_CONF0 & USB_PAD_ENABLE))
        return false;
    /* A frame comes every millisecond. */
    bool frames = USB_INT_RAW & USB_SOF;
    if (frames)
        USB_INT_CLR = USB_SOF;
    else if (there && hal_millis() - seen < STAYS_MS)
        return true;
    there = frames || wire_held_down();
    seen = hal_millis();
    return there;
}

uint32_t hal_sleep_deep(uint32_t ms) {
    uint64_t end = hal_ticks() + (uint64_t)ms * TICKS_PER_MS;
    uint32_t before = hal_millis();
    if (!ms)
        return 0;
    if (ms > 4)
        uarts_flush();
    while (hal_ticks() < end && !hal_wake_changed) {
        uint64_t left = end - hal_ticks();
        /* Two of them go for the measurement of the slow oscillator, and one for the way back. */
        if (left > 4 * TICKS_PER_MS && !computer())
            sleep_until(end);
        else if (left > TICKS_PER_MS)
            hal_sleep_ms(1);
        else
            hal_delay_us((uint32_t)left / 16 + 1);
    }
    hal_wake_changed = 0;
    return hal_millis() - before;
}
