/* shared.h - what the models of the STM32F4 and of the AT32M41x have in common. Artery made its chips so that
 * programs for ST's find most registers where they were: the files beside this one hold the blocks that are alike once,
 * for both, and the chapters that they name (RM, DS) are those of the manuals of the STM32F405. In what way the two
 * differ is told by constants, lists and small functions, which each of them has in its own files.
 *
 * A block of registers is a line in a list of blocks (B) with its address, the enable of its clock and
 * its kind; the kind is a table of functions below. The skeleton answers for a block that has no clock, is
 * held in reset or does not exist; the functions of a kind are only called for one that lives. What a
 * block waits for is a line in one of two lists of alarms (W): name, function, number.
 */
#ifndef SHARED_H
#define SHARED_H

#define TEXT_(a) #a
#define TEXT(a) TEXT_(a)
SOC_DECLARE();

#define BIT(n) (1u << (n))
#define NEVER UINT64_MAX

#define IRQ_NUMBER(name, n) IRQ_##name = n,
enum { IRQ_LIST(IRQ_NUMBER) };

/* A pad is port * 16 + bit. */
enum { PORTS = 9, PADS = 16 * PORTS, NO_PAD = 0xff, NO_PIN = 0xff };
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define PORT_PADS(P, port) \
    P(port, 0) P(port, 1) P(port, 2) P(port, 3) P(port, 4) P(port, 5) P(port, 6) P(port, 7) \
    P(port, 8) P(port, 9) P(port, 10) P(port, 11) P(port, 12) P(port, 13) P(port, 14) P(port, 15)
#define PAD_LIST(P) \
    PORT_PADS(P, A) PORT_PADS(P, B) PORT_PADS(P, C) PORT_PADS(P, D) PORT_PADS(P, E) PORT_PADS(P, F) \
    PORT_PADS(P, G) PORT_PADS(P, H) PORT_PADS(P, I)
/* clang-format on */
#define PAD_NUMBER(port, bit) P##port##bit = (#port[0] - 'A') * 16 + bit,
enum { PAD_LIST(PAD_NUMBER) };

/* The signals of a block, each kind counts its own from 0. The last one stands for those that
 * nothing here knows. */
enum { SIGNALS = 12, SIG_OTHER = SIGNALS - 1 };
enum { SIG_CH1, SIG_CH2, SIG_CH3, SIG_CH4, SIG_CH1N, SIG_CH2N, SIG_CH3N, SIG_ETR, SIG_BKIN, SIG_CH4N, SIG_BKIN2 };
enum { SIG_TX, SIG_RX, SIG_CTS, SIG_RTS, SIG_CK };
enum { SIG_SCK, SIG_MISO, SIG_MOSI, SIG_NSS };
enum { SIG_SCL, SIG_SDA, SIG_SMBA };
enum { SIG_DP, SIG_DM, SIG_ID };
/* Debuggers are not modelled, but their pins are set up after a reset. */
enum { SIG_JTMS_SWDIO, SIG_JTCK_SWCLK, SIG_JTDI, SIG_JTDO_SWO, SIG_JTRST };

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

#define BLOCK_NUMBER(name, ...) B_##name,
enum {
    BLOCK_LIST(BLOCK_NUMBER) /* registers end here */
    REGISTER_BLOCKS,
    B_SYS = REGISTER_BLOCKS, /* debugging, and whatever nothing here knows */
    BLOCKS,
};

/* Bits of RCC_CSR that say why the chip started, RM 7.3.21 */
#define RESET_PIN BIT(26)
#define RESET_POWER BIT(27)
#define RESET_SOFTWARE BIT(28)
#define RESET_IWDG BIT(29)
#define RESET_WWDG BIT(30)

typedef struct port {
    uint32_t moder, otyper, ospeedr, pupdr, odr, lckr, afr[2];
    uint16_t idr;     /* levels as the digital part sees them */
    uint16_t heard;   /* pads whose edges mean something to a peripheral or EXTI */
    uint16_t plain;   /* pads that put out their bit of ODR and do nothing else */
    uint16_t digital; /* pads whose Schmitt trigger is on */
    uint8_t lock_step;
    uint16_t hdrv; /* GPIOx_HDRV of an AT32 */
} port;

/* A timer: four channels, the external trigger and the break */
enum { INPUTS = 6 };
typedef struct timer {
    uint32_t cr1, cr2, smcr, dier, flags, ccmr[2], ccer, bdtr, dcr;
    uint32_t cnt, psc, arr, repeat, ccr[4];
    uint32_t psc_now, arr_now, repeat_left, ccr_now[4], ccmr_now[2], ccer_now; /* preloaded ones in use */
    uint32_t top;                                                              /* the highest count it can hold */
    uint32_t divider;   /* cycles of HCLK per clock of the prescaler */
    uint32_t tick;      /* cycles, or edges of an external clock, since the last count */
    uint64_t base;      /* cycle */
    uint64_t turned[4]; /* cycles in which OCxREF changed */
    uint64_t broke;     /* cycle in which MOE went */
    uint64_t settles[INPUTS];
    uint8_t ref;                  /* OCxREF */
    uint8_t oc;                   /* levels of the outputs as told to others */
    uint8_t raw, input;           /* inputs before and after their filters */
    uint8_t captured[4], divided; /* edges since the last that counted */
    bool breaking;                /* the break input is active */
    bool clocked, down, trigger, told_cen;
} timer;

typedef struct usart {
    uint32_t cr1, cr2, cr3, brr, gtpr;
    uint32_t flags;         /* those of SR that something sets; TXE and RXNE follow from the rest */
    uint32_t seen;          /* those that the first step of clearing them has read, RM 30.6.1 */
    bool calls;             /* its interrupt */
    uint64_t bit_fs;        /* 0 while it has no clock */
    uint16_t tx, rx;        /* TDR and RDR */
    bool waiting, received; /* a character in each of them */
    uint8_t sends;          /* what it sends now, TX_.. */
    nh_time ends;           /* what it sends */
    bool on_wire;           /* the runtime carries it, and will say that it is over */
    bool preamble;          /* an idle frame is still to be sent */
    nh_time quiet;          /* the end of the last character */
    bool cts, awaits_idle;
} usart;

typedef struct spi {
    uint32_t cr1, cr2, crcpr;
    uint32_t flags;              /* those of SR that something sets */
    uint16_t tx, rx;             /* the frame that waits and the one received */
    bool waits, received;        /* whether there are such */
    bool busy, on_wire;          /* a frame is on its way; the runtime carries it */
    bool mosi, last_bit;         /* the level between frames, and what it will be */
    bool status_read, data_read; /* the first steps of clearing MODF and OVR */
    bool calls;                  /* its interrupt */
    uint64_t ends;               /* the cycle in which the frame is over */
    bool selected, holds;        /* as a target: it answers; its last bit stays until SCK is back at rest */
    bool astray;                 /* it was selected while the clock was not at rest */
    bool sck, sck_there, miso;   /* levels, and whether a pad has SCK */
    uint32_t sent, in, count;    /* the frame that goes out, the one that comes and how many of its bits */
    uint64_t chosen;             /* the cycle in which NSS came */
    nh_time rose;                /* the first edge of the last bit */
} spi;

typedef struct iwdg {
    struct {
        uint32_t pr, rlr;
    } now, next;      /* `next` is what the program has written, while `updating` */
    uint8_t updating; /* bits of IWDG_SR */
    bool on, open;
    uint32_t count; /* the counter at the time `from` */
    nh_time from;
    uint64_t step; /* fs, 0 while it stands still */
} iwdg;

typedef struct wwdg {
    uint32_t cfr;
    uint8_t count; /* in the cycle `from` */
    bool on, warned, calls;
    uint64_t from, step;
} wwdg;

/* Only a loss of the supply or BDRST puts it back. `count` is a number of periods of its clock. */
typedef struct rtc {
    uint32_t prer, wutr, cr, tr, dr, backup[20];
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

/* A signal that a function brings to a pad; the list of a chip is in its functions.c. */
typedef struct function {
    uint8_t pad, number, block, signal;
    const char *name;
} function;
#define PAD_AF(pad, number, block, signal) {pad, number, B_##block, SIG_##signal, #block "_" #signal},
/* One that nothing here knows */
#define PAD_OTHER(pad, number, signal) {pad, number, B_SYS, SIG_OTHER, #signal},

/* frame.c */
typedef struct block {
    uint32_t base, size;
    uint8_t bus, bit;
    int n;
    const block_kind *kind;
    const char *name;
} block;

static const block blocks[BLOCKS];
static void begin(nh_part *p, chip *c); /* a callback begins, and ends with the other */
static void settle(nh_part *p, chip *c);
static void wait_cycle(chip *c, int what, uint64_t cycle); /* NEVER for not at all */
static void wait_time(chip *c, int what, nh_time when);
static bool block_on(const chip *c, int block); /* clocked and not held in reset */
static void irq_line(nh_part *p, chip *c, int irq, bool on);
static void core_nmi(nh_part *p, chip *c);
/* The same for a line that several have; `who` is below 32. */
static void irq_share(nh_part *p, chip *c, int irq, int who, bool on);
static void stays(nh_part *p, const chip *c, uint64_t change); /* see soc.c */
static void refuse(nh_part *p, const char *what);              /* "... is not modelled" */
static void no_register(nh_part *p, const char *unit, uint32_t reg);
static uint32_t merged(uint32_t word, uint32_t value, uint32_t at, int bytes);
static uint32_t lanes(int bytes);
static uint32_t assemble(const uint8_t *from, int bytes);
static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes);
static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);
extern const nh_cortex_chip SOC_(_arm);
#define arm SOC_(_arm)

/* clock.c, for rcc.c: SYSCLK from the PLL, whether its factors are allowed, which enables a block needs, registers
 * behind those that all chips have, and what RCC_CR refuses */
static void clocks_update(nh_part *p, chip *c);
static void pll_check(nh_part *p, const chip *c);
static uint32_t clock_bits(int block);
static void rcc_reset(nh_part *p, chip *c, int n);
static bool rcc_has_more(uint32_t reg);
static uint32_t rcc_reads_more(const chip *c, uint32_t reg);
static void rcc_writes_more(nh_part *p, chip *c, uint32_t reg, uint32_t value);
static void cr_checks(nh_part *p, const chip *c, uint32_t value);
static void blocks_open(nh_part *p, chip *c);
/* Cycles of HCLK in one of the bus of a block */
static uint32_t bus_cycles(const chip *c, int block);
static uint32_t timer_cycles(const chip *c, int block); /* and in one of a timer */

/* power.c */
static void ask_reset(nh_part *p, chip *c, uint32_t cause);
static void chip_reset(nh_part *p, chip *c, uint32_t cause);
static void supply_current(nh_part *p, chip *c);
/* The core has fallen asleep with SLEEPDEEP; and it wakes from the Stop mode, after the time returned. */
static void stop(nh_part *p, chip *c);
static nh_time go_on(nh_part *p, chip *c);

/* power.c: what else goes with the domain of RTC. flash.c: whether it takes a program */
static void backup_clears(chip *c);
static bool flash_programs(const chip *c);

/* rtc.c: its domain is reset */
static void rtc_clear(nh_part *p, chip *c);
static void nrst_edge(nh_part *p, chip *c, bool high);

/* pins.c */
static void pads_refresh(nh_part *p, chip *c);
static void pad_level(nh_part *p, chip *c, int pad, bool high);
/* A block does something else with one of its signals. */
static void pad_out(nh_part *p, chip *c, int block, int signal);
static bool pad_connected(const chip *c, int block, int signal);
/* The level of a signal that comes in. */
static bool pad_seen(const chip *c, int block, int signal);
static void port_sort(chip *c, int n);
static void ports_sort(chip *c);
static void port_puts(nh_part *p, chip *c, port *port, uint32_t levels);
/* A line of EXTI has another level: 0 to 15 are pads. */
static void exti_edge(nh_part *p, chip *c, int line, bool high);

/* syscfg.c: what a port holds after a reset, registers behind those that all chips have, whether a block listens to a
 * pad that has no function, which it then hears; and the interrupt of a line of EXTI */
static void port_starts(port *port, int n);
static bool port_has_more(uint32_t reg);
static uint32_t port_reads_more(const port *port, uint32_t reg);
static void port_writes_more(nh_part *p, chip *c, port *port, uint32_t reg, uint32_t value, int bytes);
static bool pad_minds(const chip *c, int pad);
static void pad_minded(nh_part *p, chip *c, int pad);
static int exti_irq(int line);

/* dma.c: a request that is a level, one that has just happened, and one that is taken back */
static void dma_ask(nh_part *p, chip *c, int request, bool on);
static void dma_pulse(nh_part *p, chip *c, int request);
static void dma_forget(chip *c, int request);
/* Items that the stream which serves a request still has to move, ~0 without one */
static uint32_t dma_left(const chip *c, int request);

/* adc.c: a timer tells something, see there; which of it somebody waits for; a line of EXTI; the DMA
 * has made the last transfer of a block for a request. */
static void adc_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges);
static uint32_t adc_listens(const chip *c, int timer);
static void dac_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges);
static uint32_t dac_listens(const chip *c, int timer);
static void adc_line(nh_part *p, chip *c, int line);
static void dac_line(nh_part *p, chip *c, int line);
static void adc_moved(nh_part *p, chip *c, int request);

#endif
