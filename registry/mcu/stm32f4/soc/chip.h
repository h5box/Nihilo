/* chip.h - state of the model of an STM32F4 and what its parts tell each other.
 *
 * Written after the reference manual RM0090 Rev 23 (RM), where it speaks of the STM32F405, and the datasheet
 * DS8626 Rev 12 (DS). Where they say nothing, a comment names the assumption. What has an effect on
 * the real chip and none here is refused with a fault, so that nobody comes to rely on it.
 *
 * A block of registers is a line in a list of blocks (B) with its address, the enable of its clock and
 * its kind; the kind is a table of functions below. The skeleton answers for a block that has no clock, is
 * held in reset or does not exist; the functions of a kind are only called for one that lives. What a
 * block waits for is a line in one of two lists of alarms (W): name, function, number.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

#define TEXT_(a) #a
#define TEXT(a) TEXT_(a)
SOC_DECLARE();

#define BIT(n) (1u << (n))
#define NEVER UINT64_MAX

/* SRAM1 and SRAM2 follow each other; the CCM RAM hangs at the core's bus for data alone (RM 2.3.1), so
 * it holds no code and DMA does not reach it. */
enum { RAM_BYTES = 0x20000, CCM_BYTES = 0x10000, FLASH_BYTES = 0x100000 };
#define RAM_BASE 0x20000000u
#define CCM_BASE 0x10000000u
#define FLASH_BASE 0x08000000u

/* Registers of RCC with resets, enables: the order of RM 7.3.5 and 7.3.10. FREE: always clocked. */
enum { AHB1, AHB2, AHB3, APB1 = 4, APB2, FREE, BUSES };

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
enum { SIG_CH1, SIG_CH2, SIG_CH3, SIG_CH4, SIG_CH1N, SIG_CH2N, SIG_CH3N, SIG_ETR, SIG_BKIN };
enum { SIG_TX, SIG_RX, SIG_CTS, SIG_RTS };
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

/* Those of the first list are due in a cycle of HCLK and stay right when the clock changes, those of
 * the second at a moment. */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define CLOCKED_LIST(W) \
    W(SWITCH, switch_due, 0) \
    W(TIM, timer_due, 0) W(TIM2, timer_due, 1) W(TIM3, timer_due, 2) W(TIM4, timer_due, 3) W(TIM5, timer_due, 4) \
    W(TIM6, timer_due, 5) W(TIM7, timer_due, 6) W(TIM8, timer_due, 7) W(TIM9, timer_due, 8) W(TIM10, timer_due, 9) \
    W(TIM11, timer_due, 10) W(TIM12, timer_due, 11) W(TIM13, timer_due, 12) W(TIM14, timer_due, 13) \
    W(DMA1, dma_due, 0) W(DMA2, dma_due, 1) W(ADC1, adc_due, 0) W(ADC2, adc_due, 1) W(ADC3, adc_due, 2) \
    W(SPI1_END, spi_unheard, 0) W(SPI2_END, spi_unheard, 1) W(SPI3_END, spi_unheard, 2) \
    W(I2C1, i2c_due, 0) W(I2C2, i2c_due, 1) W(I2C3, i2c_due, 2) W(WWDG, wwdg_due, 0)
#define TIMED_LIST(W) \
    W(START, start_due, 0) W(RELEASE, release_due, 0) W(HSI, oscillator_due, 0) W(HSE, oscillator_due, 1) \
    W(PLL, oscillator_due, 2) W(LSI, oscillator_due, 3) W(LSE, oscillator_due, 4) W(RTC, rtc_due, 0) W(VOLTAGE, voltage_due, 0) \
    W(RESET, reset_due, 0) \
    W(USART1_TX, usart_send_due, 0) W(USART2_TX, usart_send_due, 1) W(USART3_TX, usart_send_due, 2) \
    W(UART4_TX, usart_send_due, 3) W(UART5_TX, usart_send_due, 4) W(USART6_TX, usart_send_due, 5) \
    W(USART1_RX, usart_receive_due, 0) W(USART2_RX, usart_receive_due, 1) W(USART3_RX, usart_receive_due, 2) \
    W(UART4_RX, usart_receive_due, 3) W(UART5_RX, usart_receive_due, 4) W(USART6_RX, usart_receive_due, 5) \
    W(CAN1, can_due, 0) W(CAN2, can_due, 1) W(DAC1, dac_due, 0) W(DAC2, dac_due, 1) \
    W(FLASH, flash_due, 0) W(IWDG, iwdg_due, 0) W(IWDG_UPDATE, iwdg_updated, 0) \
    W(USB_RESET, usb_reset_due, 0) W(USB_QUIET, usb_quiet_due, 0) \
    W(CRYSTAL, crystal_due, 0) W(FUNCTIONS, functions_due, 0)
/* clang-format on */
#define WAIT_NUMBER(name, ...) WAIT_##name,
enum { CLOCKED_LIST(WAIT_NUMBER) CLOCKED, BEFORE_TIMED = CLOCKED - 1, TIMED_LIST(WAIT_NUMBER) WAITS };

/* Bits of RCC_CSR that say why the chip started, RM 7.3.21 */
#define RESET_BOR BIT(25)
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
} port;

/* TIM1 to TIM14, counted from 0; four channels, the external trigger and the break */
enum { TIMERS = 14, INPUTS = 6 };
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

/* What asks for DMA, by the names of tables 43 and 44; those of a timer in the order of the bits of its
 * SR. Whether a stream hears it is a matter of dma.c. */
#define TIMER_REQUESTS(timer)                                                                                          \
    REQ_##timer##_UP, REQ_##timer##_CH1, REQ_##timer##_CH2, REQ_##timer##_CH3, REQ_##timer##_CH4, REQ_##timer##_COM,   \
        REQ_##timer##_TRIG
enum {
    REQ_NONE,
    TIMER_REQUESTS(TIM1),
    TIMER_REQUESTS(TIM2),
    TIMER_REQUESTS(TIM3),
    TIMER_REQUESTS(TIM4),
    TIMER_REQUESTS(TIM5),
    REQ_TIM6_UP,
    REQ_TIM7_UP,
    TIMER_REQUESTS(TIM8),
    REQ_ADC1,
    REQ_ADC2,
    REQ_ADC3,
    REQ_USART1_TX, /* six in the order of the ports, then the other way */
    REQ_USART1_RX = REQ_USART1_TX + 6,
    REQ_SPI1_TX = REQ_USART1_RX + 6,
    REQ_SPI1_RX = REQ_SPI1_TX + 3,
    REQ_I2C1_TX = REQ_SPI1_RX + 3,
    REQ_I2C1_RX = REQ_I2C1_TX + 3,
    REQ_DAC1 = REQ_I2C1_RX + 3,
    REQ_DAC2,
    REQ_OTHER, /* of a peripheral that is not modelled */
    REQUESTS,
};

/* A stream of a DMA controller */
enum { STREAMS = 8 };
typedef struct stream {
    uint32_t cr, left, par, mar[2], fcr; /* `left` is NDTR */
    uint32_t written;                    /* what software last put there */
    uint32_t block;                      /* items of the block under way */
    uint32_t stored;                     /* bytes of it, or of the next, that the memory's side has seen */
    bool ahead;                          /* that is the next block */
    uint8_t fifo[16], first, filled;     /* where its oldest byte lies, and how many there are */
} stream;

enum { ADCS = 3 };
typedef struct adc {
    uint32_t sr, cr1, cr2, smpr[2], jofr[4], htr, ltr, sqr[3], jsqr, jdr[4], dr;
    uint8_t doing;
    bool sampled;
    bool asks, frozen;        /* a request for DMA; it makes no more of them */
    uint8_t left[2], rank[2]; /* conversions, for each group */
    uint32_t code;            /* the last sample */
    nh_time steady;           /* when it is awake after ADON */
    uint64_t begun, period;   /* the cycle in which its present step ends; its clock, in fs */
    uint64_t checked;         /* the clock that has been compared with its limits */
    uint32_t digital;         /* channels whose pins are not analog, which has been told */
} adc;

enum { DAC_CHANNELS = 2 };
typedef struct dac {
    uint32_t cr;
    uint16_t dhr[DAC_CHANNELS], dor[DAC_CHANNELS];
    bool late[DAC_CHANNELS];     /* DMAUDRx */
    nh_time ready[DAC_CHANNELS]; /* when it is awake after ENx */
} dac;

enum { USARTS = 6 };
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

enum { SPIS = 3 };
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

enum { CANS = 2, CAN_BANKS = 28, CAN_DEEP = 3 };
typedef struct can_fifo {
    uint32_t frame[CAN_DEEP][4]; /* as the registers of a mailbox show them */
    uint8_t get, fill;           /* the oldest, and how many there are */
    uint8_t flags;               /* FULL and FOVR of its register */
} can_fifo;
typedef struct bxcan {
    uint32_t mcr, msr, tsr, ier, btr; /* of msr and tsr what software clears, and the acknowledges */
    uint32_t tx[CAN_DEEP][4];
    uint32_t asked[CAN_DEEP], requests; /* in which order the mailboxes were filled */
    can_fifo rx[2];
    nh_msg looped;           /* the frame that nobody else hears */
    uint64_t clock;          /* of its bus */
    uint16_t tec;            /* the counters of errors */
    uint8_t rec, lec;        /* and the last error */
    uint8_t pending, aborts; /* mailboxes */
    uint8_t on_wire;         /* the mailbox that the runtime has, from 1 on */
    uint8_t recovers;        /* it waits for so many times eleven recessive bits */
    uint8_t told, calls;     /* what the runtime knows of it, and its interrupts */
    bool alone;              /* the frame on its way does not leave the chip */
    bool joined, off;        /* takes part in the bus; bus-off */
    bool noted;              /* that it went off */
} bxcan;
typedef struct can_filters {
    uint32_t fmr, fm, fs, ffa, fa, bank[CAN_BANKS][2];
} can_filters;

enum { I2CS = 3 };
typedef struct i2c {
    uint32_t cr1, cr2, oar1, oar2, sr1, sr2, ccr, trise;
    uint32_t txdr, rxdr, shift, pec;
    uint32_t read_flags; /* SR1 as it was last read */
    uint8_t state, job, stage;
    uint8_t bit;             /* rising edges of SCL in the present byte */
    bool scl, sda;           /* levels on the wires */
    bool pull_scl, pull_sda; /* what the block holds low */
    bool placed;             /* SDA has its level for the present pulse */
    bool answered;           /* the last byte sent was acknowledged */
    bool next_ack;           /* for the byte after the present one, see POS */
    bool loaded;             /* the shift register waits for the clock */
    bool refused;            /* the last byte was not acknowledged, by whoever took it */
    bool full;               /* the shift register holds a byte that DR has no room for */
    bool selected;           /* by a 10-bit address */
    bool late;               /* as a target that may not stretch: DR has had nothing for this byte */
    bool calls[2];           /* its interrupts, for events and errors */
    uint64_t since;          /* start of the present phase of SCL */
    uint64_t free_at;        /* when the next START may come */
} i2c;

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

/* OTG_FS as a device: four endpoints each way, and RAM for all FIFOs */
enum { USB_ENDS = 4, USB_WORDS = 320 };
typedef struct usb_end {
    uint32_t ctl, flags; /* DxEPCTL without what acts at once, and DxEPINT without TXFE */
    uint32_t left;       /* XFRSIZ: what the program still has to put into the FIFO, or to fetch */
    uint32_t unsent;     /* what the host has not acknowledged */
    uint16_t count;      /* PKTCNT */
    uint16_t part;       /* bytes of a packet that is not complete in the FIFO */
    uint8_t packets;     /* complete ones there */
    uint8_t setups;      /* STUPCNT */
} usb_end;
typedef struct usb_fifo {
    uint16_t first, filled; /* words */
} usb_fifo;
typedef struct usb {
    uint32_t gotgint, gahbcfg, gusbcfg, gintsts, gintmsk, gccfg, cid; /* of gintsts what software clears */
    uint32_t dcfg, dctl, diepmsk, doepmsk, daintmsk, diepempmsk, pcgcctl;
    uint32_t size[1 + USB_ENDS]; /* registers with the places of the FIFOs: receiving, then each endpoint's */
    usb_fifo fifo[1 + USB_ENDS];
    uint32_t ram[USB_WORDS];
    usb_end in[USB_ENDS], out[USB_ENDS];
    uint32_t frame;
    uint16_t unread;              /* words of the packet that GRXSTSP told of */
    uint8_t flushed;              /* TXFNUM in GRSTCTL */
    uint8_t token, endpoint;      /* the last token, if it was for this device */
    uint8_t answered;             /* the IN endpoint, from 1 on, that waits for its acknowledge */
    bool setup_open;              /* the end of the SETUP stage has not been told */
    bool control_in, control_out; /* the data of the control transfer go to the host; or from it, so far */
    bool controls;                /* a control transfer from the host is under way: DAD does not count yet */
    uint8_t address;
    bool nak_told;           /* the program has read that the global OUT NAK counts */
    bool supplied, attached; /* VBUS is there; the pull-up is on */
    bool low, resets;        /* both wires are low, and have been for long enough */
    bool quiet, suspended;   /* nothing heard for 3 ms, and for 6 ms */
    bool hurried;            /* complained about TRDT */
    bool calls;              /* its interrupt */
} usb;

/* Numbers of the ports for messages, see talk.c */
enum { TALK_SPI = USARTS, TALK_CAN = TALK_SPI + SPIS, TALK_USB = TALK_CAN + CANS, TALKS };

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

#define BACKUP_BYTES 0x1000

struct chip {
    nh_cortex core; /* has to be first */
    uint8_t ram[RAM_BYTES], ccm[CCM_BYTES];

    /* The moment of the callback under way. */
    nh_time now;
    uint64_t cycle; /* of HCLK */
    nh_time asked;  /* the wake-up asked for */
    bool replan;    /* something in `due` has changed */

    uint8_t pin_of[PADS], pad_of[256];
    uint16_t raw[PORTS]; /* levels at the input cells */
    uint8_t drive[PADS]; /* what the pads do now, as nh_out */
    uint8_t pull[PADS];
    bool nrst;               /* the level of the reset pin */
    uint8_t wired[TALKS][4]; /* what the runtime knows about the ports for messages, see talk.c */
    uint32_t reset_flags, reset_wanted;
    bool powered; /* the core has started once since the supply came */
    bool held;    /* the chip is in reset */
    rtc rtc;
    /* What VBAT may hold up: BRE, since when its regulator works, and 4 KiB that BDRST leaves alone */
    bool regulates;
    nh_time regulated;
    uint8_t backup[BACKUP_BYTES];
    uint64_t clocked_with; /* what the core has been told: the period of HCLK and the wait states */
    uint32_t waits_with;
    double amps;
    bool dac_shown[DAC_CHANNELS]; /* the pad is connected to its source, which a reset does not undo itself */
    uint32_t debug[3];            /* DBGMCU_CR, _APB1_FZ, _APB2_FZ */

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    struct {
        uint32_t cr, pllcfgr, cfgr, cir, bdcr, csr;
        uint32_t reset[BUSES], on[BUSES], in_sleep[BUSES];
        uint64_t sysclk, hclk; /* periods in femtoseconds */
        uint64_t period[5];    /* of the oscillators and of the VCO, see clock.c */
    } rcc;
    struct {
        uint32_t cr;
        bool scale2, changing; /* what the regulator gives; VOSRDY = 0 */
    } pwr;
    bool stopped;        /* in the Stop mode */
    uint64_t stopped_at; /* what RTC had counted then */
    struct {
        uint32_t acr, sr, cr;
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
    uint32_t cmpcr;
    struct {
        uint32_t imr, emr, rtsr, ftsr, swier, pr;
    } exti;
    usart usart[USARTS];
    spi spi[SPIS];
    i2c i2c[I2CS];
    iwdg iwdg;
    wwdg wwdg;
    bxcan can[CANS];
    can_filters filters; /* of both */
    usb usb;
    timer tim[TIMERS];
    struct {
        uint32_t isr[2][2];                    /* LISR and HISR of each controller */
        uint32_t asks[(REQUESTS + 31) / 32];   /* requests that are there now */
        uint32_t pulses[(REQUESTS + 31) / 32]; /* and those that happened and wait */
        stream stream[2 * STREAMS];
        bool moves, bad; /* it uses the bus now, and has met an error */
    } dma;
    adc adc[ADCS];
    uint32_t adc_ccr;
    dac dac;
    uint32_t shares[IRQS]; /* who asks for an interrupt that several have */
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

/* clock.c */
static void clocks_update(nh_part *p, chip *c);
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
/* A line of EXTI has another level: 0 to 15 are pads. */
static void exti_edge(nh_part *p, chip *c, int line, bool high);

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

/* usb.c: PA9, where VBUS may be, has another level. */
static bool usb_listens(const chip *c);
static void usb_wires(nh_part *p, chip *c);

#endif
