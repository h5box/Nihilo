/* chip.h - state of the model of an AT32M412 or AT32M416 and in what way its blocks differ from those of an STM32F405.
 *
 * Written after the reference manual of Artery, V2.02 of 16 April 2026 (RM), the datasheet, V2.03 (DS), and the errata
 * sheet, V2.0.3 (ES). Most registers lie where the STM32F4 has them: the files of those blocks are in
 * registry/mcu/stm32f4/soc, and the chapters named there are of the manuals of that chip. Where the documents say
 * nothing, a comment names the assumption. What has an effect on the real chip and none here is refused with a fault,
 * so that nobody comes to rely on it. The names of registers in complaints are Artery's.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

/* RM 2.1 and table 5-1 */
enum { RAM_BYTES = 0x4000, FLASH_BYTES = 0x20000 };
#define RAM_BASE 0x20000000u
#define FLASH_BASE 0x08000000u

/* Registers of CRM with resets and enables, in the order of RM table 4-1. FREE: always clocked. */
enum { AHB1, APB1 = 4, APB2, FREE, BUSES };

/* Those of the first list are due in a cycle of HCLK and stay right when the clock changes, those of
 * the second at a moment. */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define CLOCKED_LIST(W) \
    W(SWITCH, switch_due, 0) W(WWDG, wwdg_due, 0)
#define TIMED_LIST(W) \
    W(START, start_due, 0) W(RELEASE, release_due, 0) W(HSI, oscillator_due, 0) W(HSE, oscillator_due, 1) \
    W(PLL, oscillator_due, 2) W(LSI, oscillator_due, 3) W(LSE, oscillator_due, 4) W(RTC, rtc_due, 0) \
    W(VOLTAGE, voltage_due, 0) W(RESET, reset_due, 0) W(FLASH, flash_due, 0) W(IWDG, iwdg_due, 0) \
    W(IWDG_UPDATE, iwdg_updated, 0) W(CRYSTAL, crystal_due, 0) W(FUNCTIONS, functions_due, 0)
/* clang-format on */
#define WAIT_NUMBER(name, ...) WAIT_##name,
enum { CLOCKED_LIST(WAIT_NUMBER) CLOCKED, BEFORE_TIMED = CLOCKED - 1, TIMED_LIST(WAIT_NUMBER) WAITS };

/* TMR1, 3, 4, 6, 7, 9, 10 and 11 in this order */
enum { TIMERS = 8, USARTS = 2, SPIS = 2 };

/* The lines of EXINT that there are: 18 is none (RM 8.1). */
#define EXTI_LINES 0x7bffffu
/* The line for the wake-up timer of ERTC */
#define EXTI_RTC_WAKES 20

#define RESET_BOR 0u /* no flag beside those of shared.h */
/* ES 1.3.2: from the reset until the program begins */
#define PULLED_IN_RESET(pad) ((pad) == PB8)

#include "mcu/stm32f4/soc/shared.h"

/* The pads of the crystal */
#define HSE_IN PF0
#define HSE_OUT PF1

/* What the shared files call the blocks and interrupts of ST */
enum { B_RCC = B_CRM, B_SYSCFG = B_SCFG, B_PWR = B_PWC, B_WWDG = B_WWDT, B_IWDG = B_WDT, B_RTC = B_ERTC };
enum { IRQ_RCC = IRQ_CRM, IRQ_WWDG = IRQ_WWDT };

/* Signals that the STM32F4 does not have, and Artery's names for those of a debugger */
enum { SIG_STB = SIG_RX + 1 };
enum { SIG_OUT };
enum { SIG_SWDIO = SIG_JTMS_SWDIO, SIG_SWCLK = SIG_JTCK_SWCLK, SIG_SWO = SIG_JTDO_SWO };

struct chip {
    nh_cortex core; /* has to be first */
    uint8_t ram[RAM_BYTES];

    /* The moment of the callback under way. */
    nh_time now;
    uint64_t cycle; /* of HCLK */
    nh_time asked;  /* the wake-up asked for */
    bool replan;    /* something in `due` has changed */

    uint8_t pin_of[PADS], pad_of[256];
    uint16_t raw[PORTS]; /* levels at the input cells */
    uint8_t drive[PADS]; /* what the pads do now, as nh_out */
    uint8_t pull[PADS];
    bool nrst; /* the level of the reset pin */
    uint32_t reset_flags, reset_wanted;
    bool powered; /* the core has started once since the supply came */
    bool held;    /* the chip is in reset */
    rtc rtc;
    uint64_t clocked_with; /* what the core has been told: the period of HCLK and the wait states */
    uint32_t waits_with;
    double amps;
    uint32_t debug[4]; /* DEBUG_CTRL to DEBUG_APB3_PAUSE, RM 24.4 */

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    struct {
        uint32_t cr, pllcfgr, cfgr, cir, bdcr, csr; /* CTRL, PLLCFG, CFG, CLKINT, BPDC, CTRLSTS */
        uint32_t reset[BUSES], on[BUSES], in_sleep[BUSES];
        uint32_t picks, misc1, misc2;
        uint64_t sysclk, hclk; /* periods in femtoseconds */
        uint64_t period[5];    /* of the oscillators and behind the PLL, see clock.c */
    } rcc;
    struct {
        uint32_t cr, ldoov; /* PWC_CTRL and PWC_LDOOV */
        bool low;           /* 1.2 V, where 180 MHz need 1.3 V */
    } pwr;
    bool stopped;        /* in Deepsleep */
    uint64_t stopped_at; /* what ERTC had counted then */
    struct {
        uint32_t psr, sts, ctrl, addr;
        uint8_t keys;         /* right ones so far */
        bool jammed;          /* a wrong one came: locked until the next reset */
        uint8_t wide;         /* bytes that it programs, those of `word` */
        uint32_t at, erasing; /* where it works; bytes that it erases, 0 while it programs */
        uint32_t word;
        nh_time busy; /* until then */
    } flash;
    uint32_t open[(BLOCKS + 31) / 32]; /* blocks that take accesses, bit = number of the block */

    port port[PORTS];
    uint8_t pads_of[BLOCKS][SIGNALS][2]; /* pads + 1 that bring a signal, or 0 */
    uint32_t exticr[4];
    uint32_t cfg[2], uhdrv; /* SCFG_CFG1, _CFG2 and _UHDRV */
    struct {
        uint32_t imr, emr, rtsr, ftsr, swier, pr;
    } exti;
    iwdg iwdg;
    wwdg wwdg;
    struct {
        bool moves, bad; /* it uses the bus now, and has met an error */
    } dma;
    uint32_t shares[IRQS]; /* who asks for an interrupt that several have */
};

#endif
