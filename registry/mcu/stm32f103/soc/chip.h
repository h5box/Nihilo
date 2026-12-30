/* chip.h - state of the model of an STM32F103x8 and in what way its blocks differ from those of an STM32F405.
 *
 * Written after the reference manual RM0008 Rev 9 (RM; later editions have other numbers for its chapters), the
 * datasheet DS5319 Rev 20 (DS), the programming manual PM0056 and the errata sheet ES096. Many registers lie where the
 * STM32F4 has them: the files of those blocks are in registry/mcu/stm32f4/soc, and the chapters named there are of the
 * manual of that chip, except in what they say to a program. Where the documents say nothing, a comment names the
 * assumption. What has an effect on the real chip and none here is refused with a fault, so that nobody comes to rely
 * on it.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

#define SECTION(f4, f1) f1

/* DS table 2 and figure 11 */
enum { RAM_BYTES = 0x5000, FLASH_BYTES = 0x10000 };
#define RAM_BASE 0x20000000u
#define FLASH_BASE 0x08000000u

/* Registers of RCC with enables, RM 6.3.6 to 6.3.8. FREE: always clocked. */
enum { AHB, APB1, APB2, FREE, BUSES };

/* Those of the first list are due in a cycle of HCLK and stay right when the clock changes, those of
 * the second at a moment. */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define CLOCKED_LIST(W) \
    W(SWITCH, switch_due, 0) \
    W(TIM, timer_due, 0) W(TIM2, timer_due, 1) W(TIM3, timer_due, 2) W(TIM4, timer_due, 3) \
    W(DMA1, dma_due, 0) W(ADC1, adc_due, 0) W(ADC2, adc_due, 1) \
    W(SPI1_END, spi_unheard, 0) W(SPI2_END, spi_unheard, 1) \
    W(I2C1, i2c_due, 0) W(I2C2, i2c_due, 1) W(WWDG, wwdg_due, 0)
#define TIMED_LIST(W) \
    W(START, start_due, 0) W(RELEASE, release_due, 0) W(HSI, oscillator_due, 0) W(HSE, oscillator_due, 1) \
    W(PLL, oscillator_due, 2) W(LSI, oscillator_due, 3) W(LSE, oscillator_due, 4) W(PVD, detector_due, 0) \
    W(RESET, reset_due, 0) \
    W(USART1_TX, usart_send_due, 0) W(USART2_TX, usart_send_due, 1) W(USART3_TX, usart_send_due, 2) \
    W(USART1_RX, usart_receive_due, 0) W(USART2_RX, usart_receive_due, 1) W(USART3_RX, usart_receive_due, 2) \
    W(IWDG, iwdg_due, 0) W(IWDG_UPDATE, iwdg_updated, 0) \
    W(CRYSTAL, crystal_due, 0) W(FUNCTIONS, functions_due, 0)
/* clang-format on */
#define WAIT_NUMBER(name, ...) WAIT_##name,
enum { CLOCKED_LIST(WAIT_NUMBER) CLOCKED, BEFORE_TIMED = CLOCKED - 1, TIMED_LIST(WAIT_NUMBER) WAITS };

/* TIM1 to TIM4 are counted from 0. */
enum { TIMERS = 4, USARTS = 3, SPIS = 2, I2CS = 2, ADCS = 2 };
enum { DMAS = 1, DMA_CHANNELS = 7, DMA_ALL = DMAS * DMA_CHANNELS };

/* The lines of EXTI that there are, RM 9.2.5 */
#define EXTI_LINES 0x7ffffu

#include "mcu/stm32f4/soc/shared.h"

#include "mcu/stm32f4/soc/i2c.h"
#include "mcu/stm32f4/soc/timer.h"

#define RESET_BOR 0u  /* no flag beside those of shared.h */
#define DESIGNER 0x20 /* JEP106: STMicroelectronics */
/* Pads that the chip itself pulls low while it is in reset: none */
#define PULLED_IN_RESET(pad) false

/* The pads of the crystal */
#define HSE_IN PD0
#define HSE_OUT PD1

/* A pad has no number of a function: RM 8.3.3 to 8.3.10 give groups of pins to a block as a whole, by fields of
 * AFIO_MAPR. So the number in the list of functions is that of a field and the value that it has to have; and that of a
 * pad says only whether it is an input, which every block may hear that has a signal there, or the output of a block.
 */
#define FUNCTION_ON(c, f, number_) function_mapped(c, (f)->number)
static bool function_mapped(const chip *c, uint32_t number);
enum { FOR_INPUT, FOR_OUTPUT };

/* What asks for DMA, those of a timer in the order of the bits of its SR; RM table 57, see requests.c */
enum {
    REQ_NONE,
    TIMER_REQUESTS(TIM1),
    TIMER_REQUESTS(TIM2),
    TIMER_REQUESTS(TIM3),
    TIMER_REQUESTS(TIM4),
    REQ_ADC1,
    REQ_ADC2, /* which nothing hears, RM 11.8 */
    REQ_USART1_TX,
    REQ_USART1_RX = REQ_USART1_TX + USARTS,
    REQ_SPI1_TX = REQ_USART1_RX + USARTS,
    REQ_SPI1_RX = REQ_SPI1_TX + SPIS,
    REQ_I2C1_TX = REQ_SPI1_RX + SPIS,
    REQ_I2C1_RX = REQ_I2C1_TX + I2CS,
    REQUESTS = REQ_I2C1_RX + I2CS,
};
#define DMA_FIXED
#define dma_irq(unit, k) (IRQ_DMA1_CHANNEL1 + (k))

#define USART_BLOCKS B_USART1, B_USART2, B_USART3
#define USART_IRQS IRQ_USART1, IRQ_USART2, IRQ_USART3
#define USART_SENDS(n) (REQ_USART1_TX + (n))
#define USART_RECEIVES(n) (REQ_USART1_RX + (n))
#define USART_SAMPLES_16 /* RM 25.6.4 and 25.6.6: neither OVER8 nor ONEBIT */
#define SPI_BLOCKS B_SPI1, B_SPI2
#define SPI_IRQS IRQ_SPI1, IRQ_SPI2
#define SPI_SENDS(n) (REQ_SPI1_TX + (n))
#define SPI_RECEIVES(n) (REQ_SPI1_RX + (n))
#define I2C_IRQS                                                                                                       \
    {IRQ_I2C1_EV, IRQ_I2C1_ER}, {                                                                                      \
        IRQ_I2C2_EV, IRQ_I2C2_ER                                                                                       \
    }

/* RM tables 72 and 76: the timers behind ITR0 to ITR3 of each. TIM5 and TIM8 are not on this chip. */
#define TIMER_MASTERS [0] = {5, 2, 3, 4}, [1] = {1, 8, 3, 4}, [2] = {1, 2, 5, 4}, [3] = {1, 2, 3, 8}
#define TIMER_BOTH_EDGES false /* RM 13.4.9 and 14.4.9: CCxP turns the edge round, and that is all */
#define TIMER_HAS_OR(block) ((void)(block), false)
#define TIMER_OR_REFUSED(block, value) ((void)(block), (void)(value), false)

/* The converters: requests, thresholds after a reset, the bits of their registers, and how long they take to wake up
 * (DS table 47, tSTAB) */
#define ADC_OLD_CR2
#define ADC_REQUEST(n) (REQ_ADC1 + (n))
#define ADC_THRESHOLDS 0xfffu
#define ADC_CR1_BITS 0x00cfffffu
#define ADC_CR2_BITS 0x009ef903u /* those that stay */
#define ADC_WAKES(c) (1 * NH_US)
typedef struct adc {
    uint32_t sr, cr1, cr2, smpr[2], jofr[4], htr, ltr, sqr[3], jsqr, jdr[4], dr;
    uint8_t doing;
    bool sampled;
    bool asks, frozen;        /* a request for DMA; `frozen` stays false */
    uint8_t left[2], rank[2]; /* conversions, for each group */
    uint32_t code;            /* the last sample */
    nh_time steady;           /* when it is awake after ADON */
    uint64_t calibrates;      /* the cycle in which a calibration ends */
    uint64_t begun, period;   /* the cycle in which its present step ends; its clock, in fs */
    uint64_t checked;         /* the clock that has been compared with its limits */
    uint32_t digital;         /* channels whose pins are not analog, which has been told */
} adc;

/* Numbers of the ports for messages, see talk.c */
enum { TALK_SPI = USARTS, TALKS = TALK_SPI + SPIS };

struct chip {
    nh_cortex core; /* has to be first */
    uint8_t ram[RAM_BYTES];

    /* The moment of the callback under way. */
    nh_time now;
    uint64_t cycle; /* of HCLK */
    nh_time asked;  /* the wake-up asked for */
    bool replan;    /* something in `due` has changed */

    uint16_t functions_at[PADS]; /* where the functions of a pad stand in their table */
    uint8_t pin_of[PADS], pad_of[256];
    uint16_t raw[PORTS]; /* levels at the input cells */
    uint8_t drive[PADS]; /* what the pads do now, as nh_out */
    uint8_t pull[PADS];
    bool nrst;               /* the level of the reset pin */
    uint8_t wired[TALKS][4]; /* what the runtime knows about the ports for messages, see talk.c */
    uint32_t reset_flags, reset_wanted;
    bool powered;          /* the core has started once since the supply came */
    bool loaded;           /* a program for the RAM has been started since the supply came */
    bool held;             /* the chip is in reset */
    uint64_t clocked_with; /* what the core has been told: the period of HCLK and the wait states */
    uint32_t waits_with;
    double amps;
    uint32_t debug; /* DBGMCU_CR */

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    struct {
        uint32_t cr, cfgr, cir, bdcr, csr;
        uint32_t pllcfgr; /* PLLSRC, where rcc.c looks for it */
        uint32_t reset[BUSES], on[BUSES];
        uint64_t sysclk, hclk; /* periods in femtoseconds */
        uint64_t period[5];    /* of the oscillators and of the PLL, see rcc.c */
    } rcc;
    struct {
        uint32_t cr;
        bool low; /* PVDO */
    } pwr;
    struct {
        uint32_t sum;
        uint8_t kept; /* CRC_IDR */
    } crc;
    bool stopped; /* in the Stop mode, which is refused: always false */
    struct {
        uint32_t acr;
    } flash;
    uint32_t open[(BLOCKS + 31) / 32]; /* blocks that take accesses, bit = number of the block */

    uint32_t shape[PORTS][2]; /* GPIOx_CRL and _CRH; `port` has what they come to */
    uint16_t pulled[PORTS];   /* pads whose pull goes by their bit of ODR */
    port port[PORTS];
    uint8_t pads_of[BLOCKS][SIGNALS][2]; /* pads + 1 that bring a signal, or 0 */
    uint32_t mapr, exticr[4];
    struct {
        uint32_t imr, emr, rtsr, ftsr, swier, pr;
    } exti;
    usart usart[USARTS];
    spi spi[SPIS];
    i2c i2c[I2CS];
    iwdg iwdg;
    wwdg wwdg;
    timer tim[TIMERS];
    struct {
        uint32_t isr[DMAS], ccr[DMA_ALL], left[DMA_ALL], par[DMA_ALL], mar[DMA_ALL];
        uint32_t block[DMA_ALL], done[DMA_ALL];
        uint32_t asks[(REQUESTS + 31) / 32]; /* requests by number that are there now */
        uint32_t pulses[(REQUESTS + 31) / 32];
        bool moves, bad; /* it uses the bus now, and has met an error */
    } dma;
    adc adc[ADCS];
    uint32_t shares[IRQS]; /* who asks for an interrupt that several have */
};

/* requests.c: items that the channel which serves a request still has to move, ~0 without one */
static uint32_t dma_left(const chip *c, int request);

#endif
