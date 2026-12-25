#include "slowclock.h"

#include "hal.h"

#define REG(address) (*(volatile uint32_t *)(address))

#define RCC_CTLR REG(0x40021000)
#define RCC_PLLON (1u << 24)
#define RCC_PLLRDY (1u << 25)
#define RCC_CFGR0 REG(0x40021004)
#define RCC_SW 3u
#define RCC_SW_PLL 2u
#define RCC_SWS (3u << 2)
#define RCC_SWS_PLL (2u << 2)
#define RCC_APB2PCENR REG(0x40021018)
#define RCC_AFIOEN (1u << 0)
#define RCC_ADC1EN (1u << 9)
#define RCC_APB1PCENR REG(0x4002101C)
#define RCC_PWREN (1u << 28)
#define RCC_RSTSCKR REG(0x40021024)
#define RCC_LSION (1u << 0)
#define RCC_LSIRDY (1u << 1)

#define PWR_CTLR REG(0x40007000)
#define PWR_PDDS (1u << 1)
#define PWR_AWUCSR REG(0x40007008)
#define PWR_AWUEN (1u << 1)
#define PWR_AWUWR REG(0x4000700C)
#define PWR_AWUPSC REG(0x40007010)
#define PWR_AWUPSC_512 10u
#define PWR_AWUPSC_10240 14u

#define EXTI_INTENR REG(0x40010400)
#define EXTI_EVENR REG(0x40010404)
#define EXTI_FTENR REG(0x4001040C)
#define EXTI_INTFR REG(0x40010414)
#define EXTI_AWU (1u << 9)

#define ADC_CTLR2 REG(0x40012408)
#define ADC_ADON (1u << 0)

#define PFIC_SCTLR REG(0xE000ED10)
#define PFIC_SLEEPDEEP (1u << 2)
#define PFIC_WFITOWFE (1u << 3)

/* 64 x 512 periods of 128 kHz, and longer than they can last */
#define QUARTER_US 256000
#define TOO_LONG_US 400000

void slowclock_start(void) {
    RCC_APB1PCENR |= RCC_PWREN;
    RCC_APB2PCENR |= RCC_AFIOEN;
    RCC_RSTSCKR |= RCC_LSION;
    while (!(RCC_RSTSCKR & RCC_LSIRDY)) {
    }
    /* The end of the window comes on line 9: as an event it ends the standby. As an interrupt it
     * only leaves its flag for slowclock_measure_quarter(), because the interrupt controller is
     * never told to pass it on. */
    EXTI_FTENR |= EXTI_AWU;
    EXTI_EVENR |= EXTI_AWU;
    EXTI_INTENR |= EXTI_AWU;
    slowclock_set(SLOWCLOCK_SECOND);
}

void slowclock_set(slowclock_tick tick) {
    PWR_AWUCSR &= ~PWR_AWUEN;
    if (tick == SLOWCLOCK_SECOND) {
        PWR_AWUPSC = PWR_AWUPSC_10240;
        PWR_AWUWR = 12 - 1;
    } else {
        PWR_AWUPSC = PWR_AWUPSC_512;
        PWR_AWUWR = 64 - 1;
    }
    PWR_AWUCSR |= PWR_AWUEN;
}

void slowclock_doze(void) {
    PWR_CTLR |= PWR_PDDS;
    /* An event of the time before ends a standby at once, and so does the tick of hal.h when it comes
     * just before: then once more. WFITOWFE holds for the next wfi only. The bound is for a chip that
     * keeps its flag for itself: it would sleep three times as long, but not forever. */
    for (int i = 0; i < 3 && !(EXTI_INTFR & EXTI_AWU); i++) {
        PFIC_SCTLR |= PFIC_SLEEPDEEP | PFIC_WFITOWFE;
        __asm__ volatile("wfi");
    }
    EXTI_INTFR = EXTI_AWU;
    PFIC_SCTLR &= ~(PFIC_SLEEPDEEP | PFIC_WFITOWFE);

    /* Standby switches the PLL off and goes on at 24 MHz; hal.h counts on 48. */
    RCC_CTLR |= RCC_PLLON;
    while (!(RCC_CTLR & RCC_PLLRDY)) {
    }
    RCC_CFGR0 = (RCC_CFGR0 & ~RCC_SW) | RCC_SW_PLL;
    while ((RCC_CFGR0 & RCC_SWS) != RCC_SWS_PLL) {
    }
}

/* Waits for the end of a window. False if none comes: then the slow oscillator stands still. */
static bool window_ends(void) {
    uint32_t begin = hal_micros();
    EXTI_INTFR = EXTI_AWU;
    while (!(EXTI_INTFR & EXTI_AWU)) {
        if (hal_micros() - begin > TOO_LONG_US)
            return false;
        hal_idle();
    }
    EXTI_INTFR = EXTI_AWU;
    return true;
}

uint32_t slowclock_measure_quarter(void) {
    if (!window_ends())
        return QUARTER_US;
    uint32_t begin = hal_micros();
    return window_ends() ? hal_micros() - begin : QUARTER_US;
}

void slowclock_converter_off(void) {
    RCC_APB2PCENR |= RCC_ADC1EN;
    ADC_CTLR2 &= ~ADC_ADON;
    RCC_APB2PCENR &= ~RCC_ADC1EN;
}
