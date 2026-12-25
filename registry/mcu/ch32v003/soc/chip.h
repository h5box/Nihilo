/* chip.h - state of the CH32V003 model and what its parts tell each other.
 *
 * Written after the reference manual V1.9 (RM), the datasheet V1.8 (DS) and
 * the core manual V1.3 (QK). Where they say nothing, a comment names the
 * assumption. What has an effect on the real chip and none here is refused
 * with a fault, so that nobody comes to rely on it.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cpu.h"

NH_SOC_DECLARE(ch32v003);

#define BIT(n) (1u << (n))
#define BIT64(n) (1ull << (n))
#define NEVER UINT64_MAX

enum { RAM_BYTES = 2048, FLASH_BYTES = 16384 };
#define RAM_BASE 0x20000000u
#define FLASH_BASE 0x08000000u

/* Vector numbers, RM table 6-1. */
enum {
    IRQ_NMI = 2,
    IRQ_FAULT = 3,
    IRQ_SYSTICK = 12,
    IRQ_SOFTWARE = 14,
    IRQ_WWDG = 16,
    IRQ_PVD,
    IRQ_FLASH,
    IRQ_RCC,
    IRQ_EXTI,
    IRQ_AWU,
    IRQ_DMA, /* the first of 7 channels */
    IRQ_ADC = 29,
    IRQ_I2C_EVENT,
    IRQ_I2C_ERROR,
    IRQ_USART,
    IRQ_SPI,
    IRQ_TIM1_BREAK,
    IRQ_TIM1_UPDATE,
    IRQ_TIM1_TRIGGER,
    IRQ_TIM1_COMPARE,
    IRQ_TIM2,
    IRQ_COUNT,
};

/* A pad is port * 8 + bit, for the ports A, C and D. */
enum {
    PA1 = 1,
    PA2,
    PC0 = 8,
    PC1,
    PC2,
    PC3,
    PC4,
    PC5,
    PC6,
    PC7,
    PD0,
    PD1,
    PD2,
    PD3,
    PD4,
    PD5,
    PD6,
    PD7,
    PADS,
};

/* What the chip waits for. The times up to CLOCKED are cycles of HCLK, which
 * stay right when the clock changes; the others are absolute. */
enum {
    WAIT_SYSTICK,
    WAIT_TIM1,
    WAIT_TIM2,
    WAIT_SEND,
    WAIT_RECEIVE,
    WAIT_I2C,
    WAIT_ADC,
    WAIT_ADC_DELAY,
    WAIT_DMA,
    WAIT_WWDG,
    WAIT_SWITCH, /* of the system clock */
    CLOCKED,
    WAIT_START = CLOCKED, /* of the core after a reset */
    WAIT_PLL,
    WAIT_LSI,
    WAIT_IWDG,
    WAIT_AWU,
    WAIT_PVD,
    WAIT_CORE, /* a reset, a trap or an interrupt has to be looked at */
    WAITS,
};

/* Bits of RCC_RSTSCKR that say why the chip started. */
#define RESET_PIN BIT(26)
#define RESET_POWER BIT(27)
#define RESET_SOFTWARE BIT(28)
#define RESET_IWDG BIT(29)
#define RESET_WWDG BIT(30)

/* The slow oscillator, RM 3.4.9 */
#define LSION BIT(0)
#define LSIRDY BIT(1)

/* Clock enables, RM 3.4.6 to 3.4.8. The resets of RM 3.4.4 and 3.4.5 have the
 * same bits. */
#define AHB_DMA BIT(0)
#define AHB_SRAM BIT(2)
#define APB2_AFIO BIT(0)
#define APB2_GPIOA BIT(2)
#define APB2_GPIOC BIT(4)
#define APB2_GPIOD BIT(5)
#define APB2_ADC BIT(9)
#define APB2_TIM1 BIT(11)
#define APB2_SPI BIT(12)
#define APB2_USART BIT(14)
#define APB1_TIM2 BIT(0)
#define APB1_WWDG BIT(11)
#define APB1_I2C BIT(21)
#define APB1_PWR BIT(28)

typedef struct timer {
    /* As written. chctlr holds CHCTLR2 in its upper half. */
    uint32_t ctlr1, ctlr2, smcfgr, dier, chctlr, ccer, bdtr, dmacfgr;
    uint32_t psc, arr, repeat, ccr[4];
    /* As in use, in what the manual calls shadow registers. */
    uint32_t psc_now, arr_now, repeat_left, ccr_now[4], chctlr_now, ccer_now;
    uint32_t flags;
    uint32_t requests; /* to the DMA controller that wait, bits as in `flags` */
    uint32_t cnt;
    uint32_t tick;       /* clocks since the last count, up to psc_now */
    uint64_t base;       /* the cycle for which all this is true */
    uint64_t turned[4];  /* when OCxREF changed, for the dead time */
    uint64_t broke;      /* when MOE went away, likewise */
    uint64_t settles[5]; /* when the filter of an input lets its new level through */
    uint8_t raw, input;  /* before and after the filters; bits 0 to 3: TIx, bit 4: ETR */
    uint8_t ref;         /* bit x - 1: OCxREF */
    uint8_t captured[4]; /* edges in the prescalers of the inputs */
    uint8_t divided;     /* edges in the prescaler of ETR */
    bool down, trigger, breaking, locked;
} timer;

typedef struct chip {
    nh_cpu cpu; /* has to be first */
    uint8_t ram[RAM_BYTES];

    /* The moment of the callback under way. */
    nh_time now;
    uint64_t cycle;
    /* Cycle `clock_cycle` of HCLK began at `clock_time`. A period of 0 stands
     * for a clock that stands still. */
    nh_time clock_time;
    uint64_t clock_cycle, period_fs;
    uint32_t wait; /* states of the flash that the runtime knows of */
    nh_time asked; /* the wake-up asked for */
    bool replan;   /* something in `due` has changed */

    uint32_t raw;        /* levels at the input cells, bit = pad */
    uint8_t drive[PADS]; /* what the pads do now, as nh_out */
    uint8_t pull[PADS];
    uint32_t reset_flags; /* RCC_RSTSCKR 31:26 */
    uint32_t reset_wanted;
    /* DATA0 and DATA1 of the debug module. That a reset of the chip leaves them is an assumption. */
    uint32_t debug_data[2];
    double amps;
    nh_time lsi_tick; /* of the slow oscillator */
    bool powering_up; /* the reset pin is not looked at yet */

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    /* Core and interrupts. Sets of interrupts have bit = vector number. */
    uint32_t mstatus, mtvec, mscratch, mepc, mcause, intsyscr, dbgmcu;
    uint32_t outer_mepc, outer_mcause; /* of level 1 while level 2 runs */
    uint64_t enabled, pending, line;
    uint8_t priority[IRQ_COUNT];
    uint8_t level, running[2];
    uint32_t sctlr, vtfidr, vtfaddr[2];
    uint32_t bus_error; /* mcause of one that waits to be taken, or 0 */
    bool bad_access;    /* set by the last access to a bus that found nothing */
    bool event;         /* the event register of WFE */
    enum { AWAKE, IN_WFI, IN_WFE, HALTED } sleep;
    bool standby;
    uint32_t stk_ctlr, stk_cnt, stk_cmp;
    bool stk_flag;
    uint64_t stk_base; /* cycle at which stk_cnt was true */

    /* Clocks, flash, power */
    uint32_t rcc_ctlr, cfgr0, rcc_intr, rstsckr;
    uint32_t apb2_reset, apb1_reset, ahb_on, apb2_on, apb1_on;
    uint32_t open; /* units that take accesses, bit = number of the unit */
    uint32_t latency;
    uint32_t pwr_ctlr, awucsr, awuwr, awupsc;
    uint32_t exten;  /* bits of EXTEN_CTR that differ from its value after a reset */
    bool low_supply; /* output of the voltage detector */

    /* Pins; index = port */
    uint32_t cfglr[3], outdr[3], lckr[3];
    uint8_t lock_step[3];
    uint32_t special[3], drains[3], digital; /* see port_sort() */
    uint32_t seen;  /* levels as the digital part sees them, bit = pad; GPIOx_INDR is a byte of it */
    uint32_t heard; /* pads_heard(), or 0 when a register has changed since */
    uint32_t pcfr1, exticr;
    uint32_t inten, even, rten, ften, extif;

    timer tim[2];

    struct {
        uint32_t statr, ctlr1, ctlr2, ctlr3, brr, gpr;
        uint32_t tdr, rdr;
        uint32_t read_flags;    /* STATR as it was last read */
        uint32_t frame, halves; /* levels being sent, lowest bit first; length in half bits */
        uint64_t frame_start;
        bool sending, high, preamble, idles; /* what it sends is the idle frame */
        uint32_t got, taken;                 /* bits received and their number */
        uint64_t start;                      /* of the frame being received */
        uint64_t quiet;                      /* last change of the line, or end of the last frame */
        bool receiving, line, noisy, idle_told;
        uint64_t edge;           /* the last one */
        uint32_t nearest, alike; /* cycles between the closest two edges, and how often they were that close */
        int port;                /* 1 more than the pin at which the runtime has the port of the transmitter, or 0 */
    } usart;

    struct {
        uint32_t ctlr1, ctlr2, oaddr1, oaddr2, star1, star2, ckcfgr;
        uint32_t txdr, rxdr, shift, pec;
        uint32_t read_flags; /* STAR1 as it was last read */
        uint8_t state, job, stage;
        uint8_t bit;             /* rising edges of SCL in the present byte */
        bool scl, sda;           /* levels on the wires */
        bool pull_scl, pull_sda; /* what the controller holds low */
        bool placed;             /* SDA has its level for the present pulse */
        bool answered;           /* the last byte sent was acknowledged */
        bool next_ack;           /* for the byte after the present one, see POS */
        bool loaded;             /* the shift register waits for the clock */
        bool refused;            /* the last byte was not acknowledged, by whoever took it */
        bool full;               /* the shift register holds a byte that DATAR has no room for */
        bool selected;           /* by a 10-bit address */
        bool late;               /* as slave that may not stretch: DATAR has had nothing for this byte */
        uint64_t since;          /* start of the present phase of SCL */
        uint64_t free_at;        /* when the next START may come */
    } i2c;

    struct {
        uint32_t statr, ctlr1, ctlr2, samptr1, samptr2, offset[4], high, low, rsqr[3], isqr, injected[4], data, dlyr;
        uint32_t error;    /* in steps, until the converter has been calibrated */
        uint64_t on_since; /* the cycle of ADON */
        nh_time stable;    /* when it may be used after that */
        uint32_t code;     /* what the present conversion will give */
        uint8_t doing;     /* a conversion of a group, or calibration */
        uint8_t rank[2];   /* the next conversion of the regular and the injected group */
        uint8_t left[2];   /* conversions until the present run of each group ends */
        uint8_t last;      /* group of the last conversion */
        bool follows;      /* that one ends as the next begins */
        bool sampled;      /* the input has been taken, the conversion goes on */
        bool request;      /* to the DMA controller */
        bool pins[2];      /* levels of the trigger inputs */
    } adc;

    struct {
        uint32_t intfr, cfgr[7], cntr[7], paddr[7], maddr[7];
        uint32_t block[7]; /* what CNTR was set to */
        uint32_t done[7];  /* transfers since the start of the block */
    } dma;

    struct {
        uint32_t pscr, rldr, pscr_now, rldr_now;
        nh_time pscr_at, rldr_at; /* when written values arrive, or 0 */
        uint32_t count;
        nh_time base; /* when `count` was true */
        bool unlocked, running, reload;
    } iwdg;

    struct {
        uint32_t ctlr, cfgr, statr;
        uint64_t base;
    } wwdg;
} chip;

/* soc.c: every callback stands between begin() and finish(). */
static void begin(nh_part *p, chip *c);
static inline void finish(nh_part *p, chip *c);
static void settle(nh_part *p, chip *c); /* finish() where the registers of the core may change */
static void wait_for(chip *c, int what, uint64_t when);
static nh_time time_of(const chip *c, uint64_t cycle);
static void set_clock(nh_part *p, chip *c, uint64_t period_fs, uint32_t wait);
static void units_open(nh_part *p, chip *c);
static uint32_t bus_read(nh_part *p, chip *c, uint32_t addr, int bytes);
static void bus_write(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes);
static uint32_t assemble(const uint8_t *from, int bytes);
static uint32_t lanes(int bytes);
static uint32_t merged(uint32_t word, uint32_t value, uint32_t at, int bytes);
static void stays(nh_part *p, const chip *c, uint64_t change);
static void refuse(nh_part *p, const char *what);
static void no_register(nh_part *p, const char *unit, uint32_t reg);

/* core.c */
static void irq_line(chip *c, int n, bool on);
static void core_access(chip *c, uint32_t cause);
static void core_event(chip *c);
static void core_look(nh_part *p, chip *c);
static void systick_due(nh_part *p, chip *c);

/* clock.c */
static void clock_update(nh_part *p, chip *c);
static void switch_due(nh_part *p, chip *c);
static void pll_due(nh_part *p, chip *c);
static void lsi_due(nh_part *p, chip *c);
static void lsi_update(nh_part *p, chip *c);
static void lsi_tune(nh_part *p, chip *c);
static double hclk(const chip *c);

/* power.c */
static void ask_reset(chip *c, uint32_t cause);
static void chip_reset(nh_part *p, chip *c, uint32_t cause);
static void start_due(nh_part *p, chip *c);
static void reset_pin(nh_part *p, chip *c, bool high);
static void pwr_reset(nh_part *p, chip *c);
static void enter_standby(nh_part *p, chip *c);
static void leave_standby(nh_part *p, chip *c);
static void pvd_due(nh_part *p, chip *c);
static void awu_plan(chip *c);
static void awu_due(nh_part *p, chip *c);
static void supply_current(nh_part *p, chip *c);

/* pins.c */
static void pads_refresh(nh_part *p, chip *c);
static void pad_refresh(nh_part *p, chip *c, int pad);
static void pad_level(nh_part *p, chip *c, int pad, bool high);
static void pins_inputs(nh_part *p, chip *c);
static void gpio_reset(nh_part *p, chip *c, int port);
static void afio_reset(nh_part *p, chip *c);
static void exti_edge(chip *c, int line, bool high);

/* The peripherals. units_switched() in clock.c tells them when their clock is
 * about to come or go. */
static void timer_init(timer *t);
static bool timer_clocked(const chip *c, int n);
static void timer_reset(nh_part *p, chip *c, int n);
static void timer_due(nh_part *p, chip *c, int n);
static void timer_sync(nh_part *p, chip *c, int n);
static void timer_plan(chip *c, int n);
static void timer_input(nh_part *p, chip *c, int n, int channel, bool high);
static bool timer_may_break(const chip *c); /* whether TIM1 looks at its break input */
static void timer_break(nh_part *p, chip *c, bool high);
static void input_settles(nh_part *p, chip *c, int n, int input);
static nh_out timer_out(const chip *c, int n, int channel, bool second);

static void usart_reset(nh_part *p, chip *c);
static void usart_unwire(nh_part *p, chip *c);
static void send_due(nh_part *p, chip *c);
static void receive_due(nh_part *p, chip *c);
static void usart_line(nh_part *p, chip *c, bool high);
static nh_out usart_out(const chip *c);

static void i2c_reset(nh_part *p, chip *c);
static void i2c_due(nh_part *p, chip *c);
static void i2c_lines(nh_part *p, chip *c, bool scl, bool sda);
static nh_out i2c_out(const chip *c, bool scl);

static void adc_reset(nh_part *p, chip *c);
static void adc_due(nh_part *p, chip *c);
static void adc_delay_due(nh_part *p, chip *c);
enum { REGULAR, INJECTED };
static void adc_trigger(nh_part *p, chip *c, int group, int source);
static void adc_pin(nh_part *p, chip *c, int group, bool high);
static uint32_t adc_listens(const chip *c, int n);

static void dma_look(chip *c);
static uint32_t dma_left(const chip *c, int channel);
static void dma_due(nh_part *p, chip *c);

static bool iwdg_running(const chip *c);
static void iwdg_clocked(chip *c);
static void iwdg_due(nh_part *p, chip *c);
static void wwdg_due(nh_part *p, chip *c);

#endif
