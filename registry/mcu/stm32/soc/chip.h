/* chip.h - state of the model of an STM32 and what its parts tell each other.
 *
 * Written after the reference manual RM0440 Rev 9 (RM) and the datasheet DS12589 Rev 6 (DS) of the
 * STM32G4; the files for the STM32G0 alone, *_g0.c, after RM0444 Rev 6 and DS12992 Rev 4. What both
 * families share is described in the same words in both manuals, and comments cite the first. Where
 * they say nothing, a comment names the assumption. What has an effect on the real chip and none
 * here is refused with a fault, so that nobody comes to rely on it.
 *
 * One file per chip, such as g431.c, says what that chip has and includes soc.c. A block of
 * registers is a line in a list of blocks (B) with its address, the enable of its clock and its
 * kind; the kind is a table of functions below. The skeleton answers for a block that has no clock,
 * is held in reset or does not exist; the functions of a kind are only called for one that lives.
 * What a block waits for is a line in one of two lists of alarms (W): name, function, number.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

#define TEXT_(a) #a
#define TEXT(a) TEXT_(a)
SOC_DECLARE();

#define BIT(n) (1u << (n))
/* Tables of the datasheet have the numbers of DS12589 in here, that of the STM32G431. Those of the electrical
 * characteristics that the messages name come six later in DS12288, that of the STM32G474. */
#ifdef CHIP_IS_BIG
#define DS_TABLE(n) ((n) + 6)
#else
#define DS_TABLE(n) (n)
#endif

/* The place in the reference manual and in the datasheet of the family at hand */
#ifdef CHIP_IS_G0
#define CITE(g4, g0) "RM " g0
#define DS_(g4, g0) "DS " g0
#else
#define CITE(g4, g0) "RM " g4
#define DS_(g4, g0) "DS " g4
#endif
/* For blocks that not every chip has */
#define OFFERED static __attribute__((unused))
#define NEVER UINT64_MAX

/* SRAM1, SRAM2 and CCM SRAM follow each other from 0x20000000 on; CCM SRAM is also at 0x10000000
 * (RM 2.4), and there DMA does not reach it. */
enum { RAM_BYTES = SRAM1_BYTES + SRAM2_BYTES + CCM_BYTES, CCM_AT = SRAM1_BYTES + SRAM2_BYTES };
#define RAM_BASE 0x20000000u
#define CCM_BASE 0x10000000u
#define FLASH_BASE 0x08000000u

/* Registers of RCC with resets, enables: the order of RM 7.4.8 and 7.4.14, or of RM0444 5.4.9 and
 * 5.4.13. FREE: always clocked. */
#ifdef CHIP_IS_G0
enum { IOP, AHB1, APB1, APB2, FREE, BUSES };
#else
enum { AHB1, AHB2, AHB3, APB1 = 4, APB1_2, APB2, FREE, BUSES };
#endif

#define IRQ_NUMBER(name, n) IRQ_##name = n,
enum { IRQ_LIST(IRQ_NUMBER) };

/* A pad is port * 16 + bit. */
enum { PORTS = 7, PADS = 16 * PORTS, NO_PAD = 0xff, NO_PIN = 0xff };
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define PORT_PADS(P, port) \
    P(port, 0) P(port, 1) P(port, 2) P(port, 3) P(port, 4) P(port, 5) P(port, 6) P(port, 7) \
    P(port, 8) P(port, 9) P(port, 10) P(port, 11) P(port, 12) P(port, 13) P(port, 14) P(port, 15)
/* clang-format on */
#define PAD_LIST(P)                                                                                                    \
    PORT_PADS(P, A) PORT_PADS(P, B) PORT_PADS(P, C) PORT_PADS(P, D) PORT_PADS(P, E) PORT_PADS(P, F) PORT_PADS(P, G)
#define PAD_NUMBER(port, bit) P##port##bit = (#port[0] - 'A') * 16 + bit,
enum { PAD_LIST(PAD_NUMBER) };

/* The signals of a block, each kind counts its own from 0. The last one stands for those that
 * nothing here knows. */
enum { SIGNALS = 16, SIG_OTHER = SIGNALS - 1 };
enum {
    SIG_CH1,
    SIG_CH2,
    SIG_CH3,
    SIG_CH4,
    SIG_CH1N,
    SIG_CH2N,
    SIG_CH3N,
    SIG_CH4N,
    SIG_ETR,
    SIG_BKIN,
    SIG_BKIN2,
};
enum { SIG_TX, SIG_RX, SIG_CTS, SIG_RTS };
enum { SIG_SCK, SIG_MISO, SIG_MOSI, SIG_NSS };
enum { SIG_SCL, SIG_SDA, SIG_SMBA };
enum { SIG_OUT };
/* Debuggers are not modelled, but their pins are set up after a reset. */
enum { SIG_JTMS_SWDIO, SIG_JTCK_SWCLK, SIG_JTDI, SIG_JTDO_SWO, SIG_JTRST };

enum { DMA_ALL = DMAS * DMA_CHANNELS }; /* channels of all controllers */

typedef struct chip chip;

/* What a kind of block does. `n` is its number among its kind. Anything but read and write may be
 * NULL. */
typedef struct block_kind {
    uint32_t (*read)(nh_part *p, chip *c, int n, uint32_t reg, int bytes);
    void (*write)(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes);
    /* The registers as after a reset; also called once for each block when the chip is reset, in
     * the order of the list, with the state all zero. */
    void (*reset)(nh_part *p, chip *c, int n);
    /* Its clock has come or gone, or a clock of the chip has another frequency. */
    void (*clock)(nh_part *p, chip *c, int n);
    /* What it does to one of its signals that a pad brings out, and a new level at one of them. */
    nh_out (*out)(chip *c, int n, int signal);
    void (*in)(nh_part *p, chip *c, int n, int signal, bool high);
    uint16_t idle; /* signals that are high while no pad brings them */
} block_kind;

#include "comms.h"

#define BLOCK_NUMBER(name, ...) B_##name,
enum {
    MOTOR_BLOCKS(BLOCK_NUMBER) COMMS_BLOCKS(BLOCK_NUMBER) /* registers end here */
    REGISTER_BLOCKS,
    B_SYS = REGISTER_BLOCKS, /* debugging, trace, events */
#ifdef CHIP_IS_G0
    B_I2S1,
    B_I2S,
    B_TIM15,
#else
    B_COMP1,
    B_COMP2,
    B_COMP3,
    B_COMP4,
    B_I2S,
    B_I2S2,
    B_I2S3,
#ifdef CHIP_IS_BIG
    B_COMP5,
    B_COMP6,
    B_COMP7,
    B_FMC,
    B_QUADSPI1,
#endif
#endif
    BLOCKS,
};

/* Those of the first list are due in a cycle of HCLK and stay right when the clock changes, those of
 * the second at a moment. */
#define MOTOR_CLOCKED(W)                                                                                               \
    W(SWITCH, switch_due, 0)                                                                                           \
    CHIP_TIMERS(W) CHIP_ADCS(W) W(DMA1, dma_due, 0) CHIP_OTHERS(W) /* that of DMA2 has to be next */
#ifdef CHIP_IS_G0
#define CHIP_MOTOR_TIMED(W)
#else
#define CHIP_MOTOR_TIMED(W)                                                                                            \
    W(COMP, comp_due, 0)                                                                                               \
    W(LPTIM, lptim_due, 0)                                                                                             \
    W(LPTIM_SYNC, lptim_synced, 0)                                                                                     \
    W(SLOW_LSI, slow_due, 0) W(SLOW_LSE, slow_due, 1) W(SLOW_HSE, slow_due, 2) W(CRYSTAL, crystal_due, 0)
#endif
#define MOTOR_TIMED(W)                                                                                                 \
    W(START, start_due, 0)                                                                                             \
    W(RELEASE, release_due, 0)                                                                                         \
    W(HSI, oscillator_due, 0)                                                                                          \
    W(HSE, oscillator_due, 1)                                                                                          \
    W(PLL, oscillator_due, 2)                                                                                          \
    W(HSI48, oscillator_due, 3)                                                                                        \
    W(LSI, oscillator_due, 4)                                                                                          \
    W(LSE, oscillator_due, 5)                                                                                          \
    W(RTC, rtc_due, 0)                                                                                                 \
    W(VOLTAGE, voltage_due, 0)                                                                                         \
    W(RESET, reset_due, 0)                                                                                             \
    W(FLASH, flash_due, 0) W(FUNCTIONS, functions_due, 0) CHIP_MOTOR_TIMED(W)
#define WAIT_NUMBER(name, ...) WAIT_##name,
enum {
    MOTOR_CLOCKED(WAIT_NUMBER) COMMS_CLOCKED(WAIT_NUMBER) CLOCKED,
    BEFORE_TIMED = CLOCKED - 1,
    MOTOR_TIMED(WAIT_NUMBER) COMMS_TIMED(WAIT_NUMBER) WAITS
};

/* Bits of RCC_CSR that say why the chip started, RM 7.4.28 */
#define RESET_PIN BIT(26)
#define RESET_BOR BIT(27)
#define RESET_SOFTWARE BIT(28)
#define RESET_IWDG BIT(29)
#define RESET_WWDG BIT(30)

typedef struct port {
    uint32_t moder, otyper, ospeedr, pupdr, odr, lckr, afr[2];
    uint16_t idr;     /* levels as the digital part sees them */
    uint16_t heard;   /* pads whose edges mean something to a peripheral, EXTI or the reset */
    uint16_t plain;   /* pads that put out their bit of ODR and do nothing else */
    uint16_t digital; /* pads whose Schmitt trigger is on */
    uint8_t lock_step;
} port;

/* A timer, with its counter as it stood in cycle `base` */
enum { INPUTS = 7 }; /* four channels, ETR, two breaks */
typedef struct timer {
    uint32_t cr1, cr2, smcr, dier, flags, ccmr[3], ccer, bdtr, dtr2, tisel, or1, af1, af2;
    uint32_t cnt, psc, arr, repeat, ccr[6];
    uint32_t psc_now, arr_now, repeat_left, ccr_now[6], ccmr_now[3], ccer_now; /* preloaded ones in use */
    uint32_t top;                                                              /* the highest count it can hold */
    uint32_t divider;   /* cycles of HCLK per clock of the prescaler */
    uint32_t tick;      /* cycles, or edges of an external clock, since the last count */
    uint64_t base;      /* cycle */
    uint64_t turned[4]; /* cycles in which OCxREFC changed */
    uint64_t broke;     /* cycle in which MOE went */
    uint64_t settles[INPUTS];
    uint8_t ref, refc;            /* OCxREF and OCxREFC, six channels */
    uint8_t oc;                   /* levels of the outputs as told to others */
    uint8_t raw, input;           /* inputs before and after their filters */
    uint8_t captured[4], divided; /* edges since the last that counted */
    uint8_t breaking;             /* the break input that is active, 1 or 2 */
    bool clocked, down, trigger, told_cen;
    /* Outputs that are told as pulse trains, see trains_follow(): bit i for channel i, bit 4 + i for its
     * complement. In cycles, how long each is high, and the period; when it began, in fs of a cycle. */
    uint8_t trains, middles; /* middles: the pulse is in the middle of the period, else at its ends */
    uint64_t period, high[8], since, cycle_fs;
} timer;

#ifdef CHIP_IS_G0
typedef struct adc {
    uint32_t isr, ier, cr, cfgr1, cfgr2, smpr, tr[3], chselr, dr, awdcr[2], calfact;
    bool sampled, asks;
    uint8_t doing, rank;  /* the place in the sequence */
    uint32_t code;        /* the last sample */
    nh_time steady;       /* its regulator */
    nh_time rested;       /* since when it waits for a start */
    uint64_t begun;       /* cycle */
    uint64_t span, clock; /* fs, since then until something is due; and of one clock */
} adc;
#else
typedef struct adc {
    uint32_t isr, ier, cr, cfgr, cfgr2, smpr[2], tr[3], sqr[4], dr, jsqr, ofr[4], jdr[4], awdcr[2], difsel, calfact,
        gcomp;
    uint32_t next_jsqr; /* waits in the queue */
    uint8_t contexts;   /* in the queue and not used up */
    uint8_t doing;
    bool sampled, calibrated, asks, frozen;
    uint8_t left[2], rank[2];                    /* conversions, for each group */
    uint32_t code, seen;                         /* the last sample; what the watchdogs look at */
    uint32_t outside;                            /* conversions in a row */
    uint32_t sum, taken;                         /* the oversampler: what it has added up, and how many */
    uint64_t samples;                            /* since it came on */
    nh_time steady;                              /* its regulator */
    uint64_t calibrated_at, begun, halves, half; /* cycles, halves of a clock, their length in fs */
} adc;
#endif

typedef struct opamp {
    uint32_t csr;
    nh_time ready; /* when it works */
} opamp;

/* LSI, LSE and HSE / 32 as inputs of timers */
typedef struct slow_clock {
    bool high;
    uint32_t rest; /* fs by which its next edge is later than its alarm */
} slow_clock;

/* DAC1 and DAC3, then DAC2 and DAC4 */
#define DAC_IDLE 7
typedef struct dac {
    uint32_t cr, mcr;
    uint32_t idle[DAC_IDLE]; /* registers that act only in modes that are refused */
    uint16_t dhr[2], dor[2];
    nh_time ready[2];
    bool late[2]; /* a request for DMA came before the last one was served */
} dac;

typedef struct comparator {
    uint32_t csr;
    bool wants, high, told; /* what the inputs say; what the stage puts out; and after blanking and polarity */
    nh_time ready, scaled;  /* when it works, and its inner reference */
    nh_time follows;        /* when `high` becomes `wants` */
    nh_time looked;
    double above; /* V, at that time */
} comparator;

#ifndef CHIP_IS_G0
typedef struct lptim {
    uint32_t isr, ier, cfgr, cr, cmp, arr, cmp_now, arr_now; /* limits as written, and as the counter has them */
    uint32_t writes;                                         /* flags that come when limits have got there */
    uint32_t base;                                           /* the count at the time `from` */
    int32_t seen;                                            /* the last count that was looked at, -1 for none */
    uint64_t period;                                         /* fs, of the counter */
    nh_time from;
    bool runs, single, high, calls;
} lptim;

enum { CACHE_LINES = 1024 / 8, DATA_CACHE_LINES = 256 / 8 };
#endif

/* Only a loss of the supply or BDRST puts it back. `count` is a number of periods of its clock. */
typedef struct rtc {
    uint32_t prer, wutr, cr, tr, dr;
    uint64_t period; /* fs, 0 while it stands still */
    uint64_t count;  /* at the time `from` */
    nh_time from;
    uint64_t zero;         /* the count from which the calendar goes */
    uint64_t start;        /* what it was set to, in seconds since 2000 began */
    uint32_t weekday;      /* of that first day of 2000, as the calendar was set: 1 for a Monday */
    uint64_t next;         /* when the wake-up timer is at 0 */
    nh_time stands, opens; /* INITF; WUTWF */
    uint64_t shown;        /* the copy for programs */
    nh_time fresh;         /* RSF: from then on it follows */
    uint8_t keys;
    bool init, locked, wakes, calls;
} rtc;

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
    uint8_t drive[PADS]; /* what the pads do now, as nh_out, or PULSES */
    uint8_t heard[PADS]; /* whether pulse trains are: 0 unknown, 1 no, 2 yes */
    uint8_t pull[PADS];
    uint8_t wired[24][4]; /* what the runtime knows about the ports for messages, see talk.c */
    uint32_t reset_flags, reset_wanted;
    bool powered; /* the core has started once since the supply came */
    bool held;    /* the chip is in reset */
    bool empty;   /* the flash was when the supply came; of an STM32G0 */
#ifndef CHIP_IS_G0
    bool dac_shown[DACS][2]; /* the pad is connected to the converter's source, which a reset does not undo itself */
#endif
    rtc rtc;
    uint32_t debug[4];     /* DBGMCU_CR and what stands still while a debugger halts the core, RM 47.16 */
    uint32_t pwr_cr5;      /* only a loss of the supply resets it, RM 6.4.22 */
    uint64_t clocked_with; /* what the core has been told: the period of HCLK and the wait states */
    uint32_t waits_with, fills_with, data_with;
    double amps;

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    struct {
        uint32_t cr, icscr, cfgr, pllcfgr, cier, cifr, ccipr, ccipr2, bdcr, csr, crrcr;
        uint32_t reset[BUSES], on[BUSES], in_sleep[BUSES];
        uint64_t sysclk, hclk, pclk[2]; /* periods in femtoseconds, 0 while they stand still */
        uint64_t period[6];             /* of the oscillators and of the VCO, see clock.c */
    } rcc;
    struct {
        uint32_t cr1, cr2, cr3, cr4, cr5, sr1;
        uint32_t pulls[2 * CHIP_PORTS]; /* PWR_PUCRA, PDCRA, PUCRB ... */
        bool range2, changing;          /* the regulator is in range 2; VOSF */
    } pwr;
    bool stopped;        /* in a Stop mode */
    uint64_t stopped_at; /* what RTC had counted then */
    struct {
        uint32_t acr, sr, cr;
        uint8_t keys;             /* right ones so far */
        bool jammed;              /* a wrong one came: locked until the next reset */
        bool half;                /* the first word of two has been written */
        uint32_t at, word[2];     /* the double word */
        nh_time busy;             /* until then */
        uint32_t erases, erasing; /* bytes from where, and how many; 0 while it programs */
    } flash;
    uint32_t open[(BLOCKS + 31) / 32]; /* blocks that take accesses, bit = number of the block */

    port port[PORTS];
    uint8_t pads_of[BLOCKS][SIGNALS][2]; /* pads + 1 that bring a signal, or 0 */

    struct {
        uint32_t cfgr1, exticr[4], cfgr2, swpr;
    } syscfg;
    struct {
        uint32_t imr[2], emr[2], rtsr[2], ftsr[2], pr[2];
    } exti;

    uint32_t shares[IRQS]; /* who asks for an interrupt that several blocks have */
    timer tim[TIMERS];
    struct {
        uint32_t isr[DMAS], ccr[DMA_ALL], left[DMA_ALL], par[DMA_ALL], mar[DMA_ALL];
        uint32_t mux[DMA_ALL], block[DMA_ALL], done[DMA_ALL];
        uint32_t asks[4], pulses[4]; /* requests by number */
        bool moves, bad;             /* it is on the bus; and has met no answer */
    } dma;
    adc adc[ADCS];
    uint32_t adc_ccr[2]; /* of ADC1 and ADC2, and of the others */
#ifndef CHIP_IS_G0
    NH_CACHE(CACHE_LINES) cache;
    NH_CACHE(DATA_CACHE_LINES) data_cache;
    dac dac[DACS];
    comparator comp[COMPARATORS];
    opamp opamp[OPAMPS];
    lptim lptim;
    slow_clock slow[3];
    struct {
        uint32_t csr, with; /* as written, and for the calculation under way or done */
        uint32_t arg[2], result[2];
        uint64_t done;       /* cycle */
        uint8_t got, unread; /* arguments of the next, results of the last */
        bool runs, pending;  /* one is calculated; the next waits for it */
        bool given, stale;   /* the second argument was written; and for another function */
    } cordic;
    struct {
        uint32_t sum, idr, cr, init, polynomial;
    } crc;
    struct {
        int16_t memory[256];
        uint32_t x1, x2, y, param, cr, errors; /* registers; OVFL, UNFL and SAT */
        uint32_t first, held;                  /* the oldest sample in use, counted in X1, and how many there are */
        uint32_t next, unread;                 /* where the next result goes, counted in Y; results nobody has read */
        uint32_t loaded;                       /* words of a buffer that is filled */
        bool runs;
    } fmac;
#endif

    comms comms;
};

/* soc.c */
typedef struct block {
    uint32_t base, size;
    uint8_t bus, bit;
    int n;
    const block_kind *kind;
    const char *name;
} block;

static const block blocks[BLOCKS];
static void plan(nh_part *p, chip *c);
static void wait_cycle(chip *c, int what, uint64_t cycle); /* NEVER for not at all */
static void wait_time(chip *c, int what, nh_time when);
static bool block_on(const chip *c, int block); /* clocked and not held in reset */
static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes);
static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);
static void irq_line(nh_part *p, chip *c, int irq, bool on);
#ifndef CHIP_IS_G0
static void core_nmi(nh_part *p, chip *c);
#endif
/* The same for one of several, `who` from 0 to 31, whose lines meet in one interrupt */
static void irq_share(nh_part *p, chip *c, int irq, int who, bool on);
static void stays(nh_part *p, const chip *c, uint64_t change); /* see soc.c */
/* The runtime tells each wording once for a part, so each of these is one of its own. */
#define refuse(p, what) nh_fault(p, what " is not modelled")
static void no_register(nh_part *p, const char *unit, uint32_t reg);
static uint32_t merged(uint32_t word, uint32_t value, uint32_t at, int bytes);
static uint32_t lanes(int bytes);
extern const nh_cortex_chip SOC_(_arm);
#define arm SOC_(_arm)

/* clock.c */
static void clocks_update(nh_part *p, chip *c);
static void blocks_open(nh_part *p, chip *c);
/* Length of a cycle in femtoseconds of the clock that RCC_CCIPR selects for a block, or of the one
 * of its bus; 0 while it stands still. */
OFFERED uint64_t kernel_fs(const chip *c, int block);
/* Cycles of HCLK in one of the bus of a block, and in one of its counter if it is a timer. */
OFFERED uint32_t bus_cycles(const chip *c, int block);
OFFERED uint32_t timer_cycles(const chip *c, int block);

/* dma.c: a peripheral asks for a transfer as long as `on`; its number is from the table of requests.
 * It takes the request back when its data register is used, and may set it again at once. */
static void dma_ask(nh_part *p, chip *c, int request, bool on);
/* Something has happened that asks for one transfer; and it is forgotten again. */
static void dma_pulse(nh_part *p, chip *c, int request);
static void dma_forget(chip *c, int request);

/* timer.c */
static void timer_due(nh_part *p, chip *c, int n);
static void timer_sync(nh_part *p, chip *c, int n);
static void timer_plan(nh_part *p, chip *c, int n);
/* Whether a signal of timer n is told as a pulse train; the pads of some may have changed. */
static bool timer_pulses(const chip *c, int n, int signal);
static void timers_rewired(nh_part *p, chip *c);
static const block_kind timer_kind;
#ifndef CHIP_IS_G0
/* The output of a comparator, by number from 0, has changed. */
static void timers_hear_comp(nh_part *p, chip *c, int comp);
#endif

/* adc.c: a timer tells something, see there; which of it somebody waits for; a line of EXTI; the DMA
 * has made the last transfer for a request. */
static void adc_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges);
static uint32_t adc_listens(const chip *c, int timer);
static void adc_line(nh_part *p, chip *c, int line);
static void adc_moved(nh_part *p, chip *c, int request);
#ifndef CHIP_IS_G0
static void dac_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges);
static uint32_t dac_listens(const chip *c, int timer);
static void dac_line(nh_part *p, chip *c, int line);
/* comp.c: a converter to analog has moved; the channels of timer n that blank a comparator, as bits; one of
 * them has changed. */
static void comp_moved(nh_part *p, chip *c);
static uint32_t comp_blanks(const chip *c, int n);
static void comp_tells(nh_part *p, chip *c);
#endif

/* usb.c and crs.c: whether USB has this pad, a new level at one of its pads, and the part by which HSI48 is
 * trimmed */
#ifndef CHIP_IS_G0
static bool usb_has(const chip *c, int pad);
static bool usb_powered(const chip *c);
static void usb_line(nh_part *p, chip *c);
static double crs_trim(const chip *c);
#endif

/* power.c */
static void ask_reset(nh_part *p, chip *c, uint32_t cause);
static void chip_reset(nh_part *p, chip *c, uint32_t cause);
static void nrst_edge(nh_part *p, chip *c, bool high);
static void supply_current(nh_part *p, chip *c);
/* The core has fallen asleep with SLEEPDEEP; and it wakes from a Stop mode, after the time returned. */
static void stop(nh_part *p, chip *c);
static nh_time go_on(nh_part *p, chip *c);

/* rtc.c: its domain is reset */
static void rtc_clear(nh_part *p, chip *c);

/* flash.c: a program writes there. */
static void flash_store(nh_part *p, chip *c, uint32_t at, uint32_t value, int bytes);

/* pins.c */
/* What a pad does while somebody hears of its pulses as a whole */
#define PULSES ((nh_out)0x55)
static void pads_refresh(nh_part *p, chip *c);
static void pad_level(nh_part *p, chip *c, int pad, bool high);
/* A block does something else with one of its signals. */
OFFERED void pad_out(nh_part *p, chip *c, int block, int signal);
/* The level of a signal that comes in. */
OFFERED bool pad_seen(const chip *c, int block, int signal);
OFFERED bool pad_connected(const chip *c, int block, int signal);
/* exti_g4.c or exti_g0.c: the port that a line of EXTI listens to; it has another level: 0 to 15 are pads. */
static uint32_t exti_ports(const chip *c, int line);
static void exti_edge(nh_part *p, chip *c, int line, bool high);
/* The request of the wake-up timer; and whether a line keeps the chip out of a Stop mode. */
static void exti_rtc(nh_part *p, chip *c, bool on);
static bool exti_pending(const chip *c);

#endif
