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

#define IWDG_HAS_WINDOW true /* RM 16.5.5 */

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
    W(SWITCH, switch_due, 0) \
    W(TIM, timer_due, 0) W(TMR3, timer_due, 1) W(TMR4, timer_due, 2) W(TMR6, timer_due, 3) W(TMR7, timer_due, 4) \
    W(TMR9, timer_due, 5) W(TMR10, timer_due, 6) W(TMR11, timer_due, 7) \
    W(DMA1, dma_due, 0) W(ADC1, adc_due, 0) W(ADC2, adc_due, 1) W(SPI1_END, spi_unheard, 0) \
    W(SPI2_END, spi_unheard, 1) W(WWDG, wwdg_due, 0)
#define TIMED_LIST(W) \
    W(START, start_due, 0) W(RELEASE, release_due, 0) W(HSI, oscillator_due, 0) W(HSE, oscillator_due, 1) \
    W(PLL, oscillator_due, 2) W(LSI, oscillator_due, 3) W(LSE, oscillator_due, 4) W(RTC, rtc_due, 0) \
    W(VOLTAGE, voltage_due, 0) W(RESET, reset_due, 0) W(FLASH, flash_due, 0) W(IWDG, iwdg_due, 0) \
    W(USART1_TX, usart_send_due, 0) W(USART2_TX, usart_send_due, 1) W(USART1_RX, usart_receive_due, 0) \
    W(USART2_RX, usart_receive_due, 1) W(I2C1, i2c_due, 0) W(I2C2, i2c_due, 1) \
    W(IWDG_UPDATE, iwdg_updated, 0) W(CRYSTAL, crystal_due, 0) W(FUNCTIONS, functions_due, 0) \
    W(DAC1, dac_due, 0) W(DAC2, dac_due, 1) W(OP1, op_due, 0) W(OP2, op_due, 1) W(OP3, op_due, 2) \
    W(OP4, op_due, 3) W(COMP, comp_due, 0) W(CAN1, can_due, 0)
/* clang-format on */
#define WAIT_NUMBER(name, ...) WAIT_##name,
enum { CLOCKED_LIST(WAIT_NUMBER) CLOCKED, BEFORE_TIMED = CLOCKED - 1, TIMED_LIST(WAIT_NUMBER) WAITS };

/* TMR1, 3, 4, 6, 7, 9, 10 and 11 in this order */
enum { TIMERS = 8, USARTS = 2, SPIS = 2, I2CS = 2, ADCS = 2, COMPARATORS = 2, DAC_CHANNELS = 2, OPS = 4 };
enum { DMAS = 1, DMA_CHANNELS = 7, DMA_ALL = DMAS * DMA_CHANNELS };
#define TIMERS_AS_IN_G0 /* their registers */

/* The lines of EXINT that there are: 18 is none (RM 8.1). */
#define EXTI_LINES 0x7bffffu
/* The line for the wake-up timer of ERTC */
#define EXTI_RTC_WAKES 20

#define DESIGNER (9 << 7 | 0x3b) /* JEP106: Artery Technology */
#define RESET_BOR 0u             /* no flag beside those of shared.h */
/* ES 1.3.2: from the reset until the program begins */
#define PULLED_IN_RESET(pad) ((pad) == PB8)

#include "mcu/stm32/soc/i2c.h"
#include "mcu/stm32/soc/timer.h"
#include "mcu/stm32f4/soc/shared.h"

/* One pin supplies all of it (DS table 8). */
#define PIN_VDDA PIN_VDD

/* The pads of the crystal */
#define HSE_IN PF0
#define HSE_OUT PF1

/* What the shared files call the blocks and interrupts of ST */
enum { B_RCC = B_CRM, B_SYSCFG = B_SCFG, B_PWR = B_PWC, B_WWDG = B_WWDT, B_IWDG = B_WDT, B_RTC = B_ERTC };
enum { IRQ_RCC = IRQ_CRM, IRQ_WWDG = IRQ_WWDT, IRQ_ADC = IRQ_ADC1_2 };

/* Signals that the STM32F4 does not have, and Artery's names for those of a debugger */
enum { SIG_STB = SIG_RX + 1 };
enum { SIG_OUT };
enum { SIG_SWDIO = SIG_JTMS_SWDIO, SIG_SWCLK = SIG_JTCK_SWCLK, SIG_SWO = SIG_JTDO_SWO };

/* RM table 9-3: what asks for DMA */
#define DMA_OF_ADC(n) ((n) ? 36 : 5)
enum { DMA_I2C1_RX = 16, DMA_I2C2_RX = 18, DMA_USART1_RX = 24, DMA_SPI1_RX = 10 };
#define USART_BLOCKS B_USART1, B_USART2
#define USART_IRQS IRQ_USART1, IRQ_USART2
#define USART_RECEIVES(n) (DMA_USART1_RX + 2 * (n))
#define USART_SENDS(n) (DMA_USART1_RX + 1 + 2 * (n))
#define SPI_BLOCKS B_SPI1, B_SPI2
#define SPI_IRQS IRQ_SPI1, IRQ_SPI2
#define SPI_RECEIVES(n) (DMA_SPI1_RX + 2 * (n))
#define SPI_SENDS(n) (DMA_SPI1_RX + 1 + 2 * (n))
/* Channel 2 of TMR9 stands apart. */
#define CHANNEL_REQUEST(has, channel) ((has)->block == B_TMR9 && (channel) == 1 ? 124 : (has)->dma_channels + (channel))
#define dma_irq(unit, k) (IRQ_DMA1_CHANNEL1 + (k))

/* name, channels, complementary outputs, break inputs, bits of the repetition counter, 32 bits, counts both ways, has
 * slave modes; interrupts for breaks, overflow, triggers and compare; requests of the first channel, of the overflow,
 * of the trigger and of the Hall event: RM tables 1-3, 9-3 and 14-1 */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define TIMER_LIST(T) \
    T(TMR1, 4, 4, 2, 8, false, true, true, TMR1_BRK_TMR9, TMR1_OVF_TMR10, TMR1_TRG_HALL_TMR11, TMR1_CH, 42, 46, 47, 48) \
    T(TMR3, 4, 0, 0, 0, false, true, true, TMR3, TMR3, TMR3, TMR3, 61, 65, 66, 0) \
    T(TMR4, 4, 0, 0, 0, false, true, true, TMR4, TMR4, TMR4, TMR4, 67, 71, 127, 0) \
    T(TMR6, 0, 0, 0, 0, false, false, false, TMR6_DAC, TMR6_DAC, TMR6_DAC, TMR6_DAC, 0, 8, 0, 0) \
    T(TMR7, 0, 0, 0, 0, false, false, false, TMR7, TMR7, TMR7, TMR7, 0, 9, 0, 0) \
    T(TMR9, 2, 2, 1, 8, false, true, true, TMR1_BRK_TMR9, TMR1_BRK_TMR9, TMR1_BRK_TMR9, TMR1_BRK_TMR9, 78, 79, 80, 81) \
    T(TMR10, 1, 1, 1, 8, false, true, false, TMR1_OVF_TMR10, TMR1_OVF_TMR10, TMR1_OVF_TMR10, TMR1_OVF_TMR10, 82, 83, 0, 0) \
    T(TMR11, 1, 1, 1, 8, false, true, false, TMR1_TRG_HALL_TMR11, TMR1_TRG_HALL_TMR11, TMR1_TRG_HALL_TMR11, \
      TMR1_TRG_HALL_TMR11, 84, 85, 0, 0)
/* clang-format on */
/* Inputs that read high while no pad brings them. The manual does not say so of the brakes, but Artery's motor library
 * takes a low one for a brake, leaves it enabled, and gives it no pad. */
#define TIMER_IDLE (BIT(SIG_BKIN) | BIT(SIG_BKIN2))
#define TRGOUT2EN BIT(31)
#define TRGO2_ON(t) ((t)->cr2 & TRGOUT2EN)

/* What a pad does while somebody hears of its pulses as a whole, see timer.c */
#define PULSES ((nh_out)0x55)

/* The converters: thresholds after a reset, the bits of ADC_CTRL1 and ADC_CTRL2 that stay, and DS table 42, tSTAB. A
 * failed trigger (TCF) does not occur here: the manual does not say when it does. */
#define ADC_REQUEST(n) DMA_OF_ADC(n)
#define ADC_THRESHOLDS 0xffffu
#define ADC_CR1_BITS 0x1fc0ffffu
#define ADC_CR2_BITS 0xbfbf0f03u
#define ADC_WAKES(c) ((nh_time)42 * adc_cycles(c) * (c)->rcc.hclk / 1000)
typedef struct adc {
    uint32_t sr, cr1, cr2, smpr[2], smpr3, jofr[4], htr, ltr, sqr[3], jsqr, jdr[4], dr, ovsp;
    uint8_t doing;
    bool sampled;
    bool asks, frozen;          /* a request for DMA; it makes no more of them */
    uint8_t left[2], rank[2];   /* conversions, for each group */
    uint32_t code;              /* the last sample, or what became of several */
    uint32_t sum[2], taken[2];  /* oversampling */
    uint16_t each[16];          /* ADCx_ODT1 to ADCx_ODT16 */
    nh_time steady, calibrates; /* when RDY comes after ADCEN; the end of a calibration */
    uint64_t begun, period;     /* the cycle in which its present step ends; its clock, in fs */
    uint64_t checked;           /* the clock that has been compared with its limits */
    uint32_t digital;           /* channels whose pins are not analog, which has been told */
} adc;

typedef struct dac {
    uint32_t ctrl, outen;
    uint8_t dth[DAC_CHANNELS], odt[DAC_CHANNELS];
    nh_time ready[DAC_CHANNELS];
    bool late[DAC_CHANNELS]; /* a request for DMA came before the last one was served */
} dac;

typedef struct op {
    uint32_t ctrl, tc;
    nh_time ready, trimmed; /* when it works, and when the comparison with itself says something */
    bool told;              /* that it is not in the circuit */
} op;

typedef struct comparator {
    uint32_t csr;
    uint8_t filter, pulse[2]; /* the glitch filter: on, and its counts for high and low */
    bool wants, high, told;   /* what the inputs say; what the filter puts out; and after blanking and polarity */
    nh_time ready;
    nh_time follows; /* when `high` becomes `wants` */
    nh_time looked;
    double above; /* V, at that time */
} comparator;

/* RM 22.2.1 */
enum { CAN_SECONDARIES = 3, CAN_RECEIVES = 6, CAN_FILTERS = 16 };
typedef struct can_frame {
    uint32_t head[3], data[16]; /* identifier, format, type: RM table 22-1 */
} can_frame;
typedef struct can {
    uint32_t actime, fdtime, lbtcfg, sts, tstat, ctrl, acfctrl, llc, inten, tttrig;
    uint32_t code[CAN_FILTERS][3], mask[CAN_FILTERS][3];
    can_frame ptb, stb[CAN_SECONDARIES], rb[CAN_RECEIVES];
    uint8_t first, fill_stb; /* the secondary buffers that wait */
    uint8_t get, fill;       /* the receive buffers that are full */
    nh_msg looped;           /* the frame that nobody else hears */
    uint64_t clock;
    uint32_t tried;                     /* how often the next frame has failed */
    uint16_t tec;                       /* the counters of errors */
    uint8_t rec, koer, err;             /* the last error; what CAN_ERR sets */
    uint8_t on_wire;                    /* the buffer that the runtime has: 1 is the primary one */
    uint8_t told, calls;                /* what the runtime knows of it, and its interrupts */
    bool primary, one, all;             /* what it has been asked to send */
    bool aborts_primary, aborts_others; /* once nothing of them is on the wire */
    bool next;                          /* TSNEXT waits for a buffer that is free */
    bool rov, rop, joined, off, noted,
        in_parts; /* a frame was lost; restricted; part of the bus; bus-off; two notes that come once */
} can;

/* Numbers of the ports for messages, see talk.c */
enum { TALK_SPI = USARTS, TALK_CAN = TALK_SPI + SPIS, TALKS };

struct chip {
    nh_cortex core; /* has to be first */
    uint8_t ram[RAM_BYTES];

    /* The moment of the callback under way. */
    nh_time now;
    uint64_t cycle; /* of HCLK */
    nh_time asked;  /* the wake-up asked for */
    bool replan;    /* something in `due` has changed */

    uint16_t functions_at[PADS]; /* where the alternate functions of a pad stand in their table */
    uint8_t pin_of[PADS], pad_of[256];
    uint16_t raw[PORTS]; /* levels at the input cells */
    uint8_t drive[PADS]; /* what the pads do now, as nh_out */
    uint8_t pull[PADS];
    uint8_t heard[PADS];     /* whether pulse trains are: 0 unknown, 1 no, 2 yes */
    uint8_t wired[TALKS][4]; /* what the runtime knows about the ports for messages, see talk.c */
    bool nrst;               /* the level of the reset pin */
    uint32_t reset_flags, reset_wanted;
    bool powered; /* the core has started once since the supply came */
    bool held;    /* the chip is in reset */
    rtc rtc;
    uint64_t clocked_with; /* what the core has been told: the period of HCLK and the wait states */
    uint32_t waits_with;
    double amps;
    bool dac_shown[DAC_CHANNELS]; /* what the elements of the circuit hold, which a reset does not undo itself */
    uint16_t op_closed[OPS];
    uint32_t debug[4]; /* DEBUG_CTRL to DEBUG_APB3_PAUSE, RM 24.4 */

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    struct {
        uint32_t cr, pllcfgr, cfgr, cir, bdcr, csr; /* CTRL, PLLCFG, CFG, CLKINT, BPDC, CTRLSTS */
        uint32_t reset[BUSES], on[BUSES], in_sleep[BUSES];
        uint32_t picks, misc1, misc2;
        nh_time hsi_settled;   /* after it was switched on by the program */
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
    usart usart[USARTS];
    spi spi[SPIS];
    struct {
        i2c i2c[I2CS];
    } comms;
    iwdg iwdg;
    struct {
        uint32_t sum, idr, cr, init, polynomial;
    } crc;
    wwdg wwdg;
    timer tim[TIMERS];
    struct {
        uint32_t isr[DMAS], ccr[DMA_ALL], left[DMA_ALL], par[DMA_ALL], mar[DMA_ALL];
        uint32_t mux[DMA_ALL], block[DMA_ALL], done[DMA_ALL];
        uint32_t asks[4], pulses[4];     /* requests by number */
        bool moves, bad;                 /* it uses the bus now, and has met an error */
        uint32_t chosen[DMA_ALL], table; /* the multiplexer as written; `mux` is what it does */
    } dma;
    adc adc[ADCS];
    uint32_t adc_ccr;
    dac dac;
    op op[OPS];
    comparator comp[COMPARATORS];
    can can;
    uint32_t shares[IRQS]; /* who asks for an interrupt that several have */
};

/* timer.c, for the pads: whether a signal of timer n is told as a pulse train; the pads of some may have changed. */
static bool timer_pulses(const chip *c, int n, int signal);
static void timers_rewired(nh_part *p, chip *c);
static void timers_hear_comp(nh_part *p, chip *c, int comp);
static void timer_due(nh_part *p, chip *c, int n);
static void timer_sync(nh_part *p, chip *c, int n);
static void timer_plan(nh_part *p, chip *c, int n);
static uint32_t adc_cycles(const chip *c); /* a period of the converters' clock in cycles of HCLK */
static const block_kind timer_kind;

#endif
