/* chip.h - state of the model of an RP2350 and what its parts tell each other.
 *
 * Written after the datasheet of the RP2350 of 19 November 2026 (DS), and, for what the ROM leaves behind,
 * after its published source. Where they say nothing, a comment names the assumption. What has an effect on
 * the real chip and none here is refused with a fault, so that nobody comes to rely on it.
 *
 * A block of registers is a line in the list of blocks (B) with its address, its bit in the registers RESETS
 * and its kind; the kind is a table of functions below. The skeleton answers for a block that is held in
 * reset or does not exist; the functions of a kind are only called for one that lives. What a block waits
 * for is a line in one of two lists of alarms (W): name, function, number.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

NH_SOC_DECLARE(rp2350);

#define BIT(n) (1u << (n))
#define NEVER UINT64_MAX

/* DS 2.2: ten banks of SRAM without a gap; the flash is inside the package of an RP2354. */
enum { RAM_BYTES = 0x82000, FLASH_BYTES = 0x200000 };
#define RAM_BASE 0x20000000u
#define FLASH_BASE 0x10000000u
#define SIO_BASE 0xd0000000u

/* Bits of RESETS_RESET, DS 7.5.3. FREE: not among them. */
enum {
    R_ADC,
    R_BUSCTRL,
    R_DMA,
    R_HSTX,
    R_I2C0,
    R_I2C1,
    R_IO_BANK0,
    R_IO_QSPI,
    R_JTAG,
    R_PADS_BANK0,
    R_PADS_QSPI,
    R_PIO0,
    R_PIO1,
    R_PIO2,
    R_PLL_SYS,
    R_PLL_USB,
    R_PWM,
    R_SHA256,
    R_SPI0,
    R_SPI1,
    R_SYSCFG,
    R_SYSINFO,
    R_TBMAN,
    R_TIMER0,
    R_TIMER1,
    R_TRNG,
    R_UART0,
    R_UART1,
    R_USBCTRL,
    FREE,
};
#define ALL_RESETS 0x1fffffffu

#define IRQ_NUMBER(name, n) IRQ_##name = n,
enum { IRQ_LIST(IRQ_NUMBER) };

/* The package has 30 pads; the registers are those of the die, which has 48. */
enum { PADS = 30, DIE_PADS = 48, NO_PAD = 0xff };

/* What the pads bring to and from peripherals, DS table 678. After them those that nothing here knows. */
enum {
    SIG_UART0_TX,
    SIG_UART0_RX,
    SIG_UART0_CTS,
    SIG_UART0_RTS,
    SIG_UART1_TX,
    SIG_UART1_RX,
    SIG_UART1_CTS,
    SIG_UART1_RTS,
    SIG_SPI0_RX,                    /* then CSN, SCK and TX, and the same of SPI1 */
    SIG_I2C0_SDA = SIG_SPI0_RX + 8, /* then SCL, and the same of I2C1 */
    SIG_PWM = SIG_I2C0_SDA + 4,     /* slice * 2, and 1 for its output B */
    SIG_USB_VBUS = SIG_PWM + 16,
    SIG_PIO0, /* and one for each block: any of its 32 outputs, by the number of the pad */
    SIGNALS = SIG_PIO0 + 3,
    SIG_SIO = SIGNALS,
    SIG_NONE,
    SIG_OTHER,
};

typedef struct chip chip;

/* The upper two bits of the offset in a block say what becomes of a register that is written, DS 2.1.3. */
typedef enum { PUT, FLIP, SET, CLEAR } how;

/* What a kind of block does. `n` is its number among its kind. Registers are 32 bits wide (DS 2.1.5). Anything
 * but read and write may be NULL. */
typedef struct block_kind {
    uint32_t (*read)(nh_part *p, chip *c, int n, uint32_t reg);
    void (*write)(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how);
    /* The registers as after a reset; also called once for each block when the chip is reset, in
     * the order of the list, with the state all zero. */
    void (*reset)(nh_part *p, chip *c, int n);
    /* A clock of the chip has another frequency, or the block has come out of its reset. */
    void (*clock)(nh_part *p, chip *c, int n);
} block_kind;

#define BLOCK_NUMBER(name, ...) B_##name,
enum { BLOCK_LIST(BLOCK_NUMBER) BLOCKS };

/* Those of the first list are due in a cycle of clk_sys and stay right when the clock changes, those of
 * the second at a moment. */
/* clang-format would find another layout for such a list each time. */
/* clang-format off */
#define CLOCKED_LIST(W)                                                                                                \
    W(PWM0, pwm_due, 0)                                                                                                \
    W(PWM1, pwm_due, 1)                                                                                                \
    W(PWM2, pwm_due, 2)                                                                                                \
    W(PWM3, pwm_due, 3)                                                                                                \
    W(PWM4, pwm_due, 4)                                                                                                \
    W(PWM5, pwm_due, 5)                                                                                                \
    W(PWM6, pwm_due, 6) W(PWM7, pwm_due, 7) W(PWM8, pwm_due, 8) W(PWM9, pwm_due, 9) W(PWM10, pwm_due, 10)              \
        W(PWM11, pwm_due, 11) W(I2C0, i2c_due, 0) W(I2C1, i2c_due, 1) W(PIO, pio_due, 0) W(DMA, dma_due, 0) W(ROM, rom_due, 0)
#define TIMED_LIST(W)                                                                                                  \
    W(START, start_due, 0)                                                                                             \
    W(REGULATOR, regulator_due, 0)                                                                                     \
    W(RESET, reset_due, 0)                                                                                             \
    W(XOSC, xosc_due, 0)                                                                                               \
    W(PLL_SYS, pll_due, 0)                                                                                             \
    W(PLL_USB, pll_due, 1)                                                                                             \
    W(COUNTER, counter_due, 0) W(TIMER0, timer_due, 0) W(TIMER1, timer_due, 1) W(MTIME, mtime_due, 0)                  \
        W(WATCHDOG, watchdog_due, 0) W(UART0_TX, uart_send_due, 0) W(UART1_TX, uart_send_due, 1)                       \
            W(SPI0, spi_due, 0) W(SPI1, spi_due, 1) W(SPI0_QUIET, spi_quiet_due, 0) W(SPI1_QUIET, spi_quiet_due, 1) W(UART0_RX, uart_quiet_due, 0) W(UART1_RX, uart_quiet_due, 1) W(ADC, adc_due, 0)                           \
                W(ADC_PACE, adc_pace_due, 0) W(FLASH, flash_due, 0)                                    \
                    W(USB_RESET, usb_reset_due, 0) W(USB_QUIET, usb_quiet_due, 0) W(USB_ANSWER, usb_answer_due, 0)
/* clang-format on */
#define WAIT_NUMBER(name, ...) WAIT_##name,
enum { CLOCKED_LIST(WAIT_NUMBER) CLOCKED, BEFORE_TIMED = CLOCKED - 1, TIMED_LIST(WAIT_NUMBER) WAITS };

/* Bits of POWMAN_CHIP_RESET that say why the chip started, DS 6.4 */
#define HAD_POR BIT(16)
#define HAD_BOR BIT(17)
#define HAD_RUN_LOW BIT(18)
#define HAD_WATCHDOG_POWMAN_ASYNC BIT(22)
#define HAD_WATCHDOG_POWMAN BIT(23)
#define HAD_WATCHDOG_SWCORE BIT(24)
#define HAD_WATCHDOG_PSM BIT(28)
#define HAD_WATCHDOG_PSM_POWMAN BIT(31) /* not in the register: POWMAN_WDSEL has asked for it */

/* Something that counts up with the ticks of a period, see time.c */
typedef struct counter {
    uint64_t held; /* what it was at `since` */
    nh_time since;
    uint64_t tick; /* femtoseconds, 0 while it stands */
} counter;

/* Clock generators, in the order of their registers; and what they and others are made from. */
enum { GPOUT0, GPOUT1, GPOUT2, GPOUT3, CLK_REF, CLK_SYS, CLK_PERI, CLK_HSTX, CLK_USB, CLK_ADC, GENERATORS };
enum { ROSC = GENERATORS, XOSC, LPOSC, PLL_SYS, PLL_USB, GPIN, NO_CLOCK, SOURCES };
/* Whom a tick generator serves */
enum { TICK_PROC0, TICK_PROC1, TICK_TIMER0, TICK_TIMER1, TICK_WATCHDOG, TICK_RISCV, TICKERS };

typedef struct pll {
    uint32_t cs, pwr, feedback, prim;
    bool locked;
} pll;

/* TIMER0 and TIMER1 */
typedef struct timer {
    counter time;
    uint32_t alarm[4], low, high; /* TIMELW until TIMEHW is written; what TIMEHR shows */
    uint32_t armed, raw, enable, force;
    uint32_t source;
    bool paused, locked;
} timer;

enum { UARTS = 2, UART_DEEP = 32 };
typedef struct fifo {
    uint16_t word[UART_DEEP];
    uint8_t first, filled;
} fifo;
typedef struct uart {
    uint32_t ibrd, fbrd, lcr, cr, ifls, imsc, dma;
    uint32_t ibrd_now, fbrd_now; /* a rate counts once LCR_H has been written */
    uint32_t raw;                /* RIS */
    uint32_t errors;             /* RSR */
    uint64_t bit_fs;             /* 0 while it has no clock */
    fifo tx, rx;
    nh_time ends; /* the character that it sends */
    bool sends;
    bool on_wire; /* the runtime carries it, and will say that it is over */
    bool overrun; /* the next word that finds room is to say so */
    bool cleared; /* CTS was low when it was last looked at */
} uart;

enum { SPIS = 2 };
typedef struct spi {
    uint32_t cr0, cr1, cpsr, imsc, dma;
    uint32_t raw; /* of RIS what does not follow from the FIFOs */
    uint64_t half_fs;
    fifo tx, rx; /* of which SPI_DEEP words are used */
    nh_time ends;
    uint16_t word;
    uint8_t phase; /* spi_phase */
    bool last_bit, on_wire;
} spi;

enum { I2CS = 2 };
typedef struct i2c {
    uint32_t con, tar, sar, ss_high, ss_low, fs_high, fs_low, spikes, hold, setup, general, nack_only;
    uint32_t mask, rx_level, tx_level, enable, dma, dma_tx, dma_rx;
    uint32_t raw; /* of IC_RAW_INTR_STAT what does not follow from the FIFOs */
    uint32_t source;
    fifo tx, rx;      /* of which I2C_DEEP words are used */
    uint64_t free_at; /* the cycle from which on the bus counts as free; NEVER while a line is low */
    uint16_t command; /* the one under way */
    uint8_t state, job, bit, shift;
    bool working; /* the byte of `command` is not through */
    bool addresses, first, arrived, acknowledges, refused;
    bool pull_scl, pull_sda, scl, sda; /* what this unit does, and what the pads show */
} i2c;

enum { SLICES = 12 };
typedef struct slice {
    uint32_t csr, div, cc, top;
    uint32_t cc_now, top_now; /* since the last wrap */
    uint64_t at;              /* cycle up to which it has been counted */
    uint64_t gone;            /* sixteenths of a cycle in the period under way */
    bool b;                   /* the level at its input B */
} slice;

enum { ADC_DEEP = 8, SENSOR = 4 };
typedef struct adc {
    uint32_t cs, fcs, div, inte, intf, result;
    uint16_t fifo[ADC_DEEP];
    uint8_t first, filled, channel; /* channel: the one that is converted */
    bool busy, pending;             /* a start of its pacing timer came while it was at work */
    uint16_t result_next;           /* what the conversion under way will give */
    uint32_t part;                  /* of the pacing timer, 1/256 */
} adc;

enum { CHANNELS = 16 };
typedef struct channel {
    uint32_t from, to, count; /* count: what TRANS_COUNT was last set to */
    uint32_t ctrl, errors;    /* CTRL without its flags, and those of errors */
    uint32_t left;
    uint64_t ticks; /* of its pacing timer that have been counted */
    uint8_t mode, credits;
} channel;
/* Who asks for a transfer, DS table 1254 */
enum {
    DREQ_PIO_END = 24, /* four to send and four to receive for each block */
    DREQ_SPI0_TX = 24,
    DREQ_UART0_TX = 28,
    DREQ_PWM_WRAP0 = 32,
    DREQ_I2C0_TX = 44,
    DREQ_ADC = 48,
    DREQ_TIMER0 = 59,
    DREQ_ALWAYS = 63,
};

/* PIO, see pio.c */
enum { PIOS = 3, MACHINES_EACH = 4, MACHINES = PIOS * MACHINES_EACH };
typedef struct machine {
    uint32_t wait; /* until it executes, in 1/256 cycles; while it sleeps: until the tick of its divider, at `slept` */
    uint8_t pc, in_count, out_count, delay; /* delay: ticks that were left when it was put to sleep */
    uint32_t x, y, in, out;
    uint8_t tx_first, tx, rx_first, rx;
    uint16_t latch;                        /* an instruction from elsewhere than the memory, if `latched` */
    bool latched, forced, raised, stalled; /* forced: it came through INSTR; raised: IRQ WAIT has set its flag */
    uint32_t fifo[8];
    uint32_t stuck[4]; /* OUT_STICKY: masks and values for levels and directions */
    uint64_t slept;
} machine;
typedef struct pio_state {
    machine machine[MACHINES];
    uint64_t at;            /* the cycles before this one are done */
    uint32_t in, coming[2]; /* what the pads bring behind their synchronisers, and before */
    uint32_t out[PIOS], oe[PIOS], debug[PIOS];
    uint32_t odd;   /* an instruction that means nothing has been executed */
    uint16_t awake; /* machines that execute with the next tick of their divider */
    uint8_t flags[PIOS];
    bool stirred;
} pio_state;
typedef struct pio_registers {
    uint16_t code[32];
    uint32_t enabled, bypass, base, div[MACHINES_EACH], exec[MACHINES_EACH], shift[MACHINES_EACH], pins[MACHINES_EACH];
    uint32_t inte[2], intf[2];
} pio_registers;

/* The numbers of the coprocessors. DS 3.6.2: 5 is the unit of the state that is not secure, for one who saves
 * its registers. */
enum { PINS_PORT = 0, DOUBLES_PORT = 4, OTHER_DOUBLES_PORT = 5, REDUNDANCY_PORT = 7 };

/* The coprocessor for doubles, see coprocessor.c */
typedef struct unpacked {
    uint64_t mantissa; /* Q62 */
    int32_t exponent;  /* with the bias of double precision */
    uint32_t flags;
} unpacked;
typedef struct doubler {
    unpacked x, y;
    uint8_t shift, order;
    bool engaged;
} doubler;

/* USB as a device, see usb.c. Words with a bit for each endpoint are in the order of BUFF_STATUS. */
enum { USB_MEMORY = 0x1000 };
typedef struct usb {
    uint8_t memory[USB_MEMORY]; /* has to be first */
    uint32_t address, main, sie, status, muxing, pwr, inte, intf;
    uint32_t host_ends;          /* INT_EP_CTRL */
    uint32_t latched;            /* interrupts that no other register shows */
    uint32_t abort, aborted;     /* EP_ABORT and EP_ABORT_DONE */
    uint32_t aborting;           /* the second is still to follow */
    uint32_t stall_arm, told;    /* EP_STALL_ARM, EP_STATUS_STALL_NAK */
    uint32_t second;             /* the second buffer is the next */
    uint32_t done, which, again; /* BUFF_STATUS, which buffer that was, and that the other one is done too */
    uint32_t tx_error, rx_error, frame, stamp;
    uint8_t line;         /* LINE_STATE */
    uint8_t token, end;   /* the last token, if data are to follow it for this device, and for whom */
    uint8_t answered;     /* 1 + the endpoint that waits for its acknowledge */
    bool attached, up;    /* the pull-up is on; and the wires have followed it */
    bool warned, hurried; /* told about VBUS, and about the clocks */
} usb;

/* Numbers of the ports for messages, see talk.c */
enum { TALK_SPI0 = UARTS, TALK_USB = TALK_SPI0 + SPIS, TALKS };

struct chip {
    nh_cortex core; /* has to be first */
    uint8_t ram[RAM_BYTES];
    NH_CACHE(2048) lines;

    /* The moment of the callback under way. */
    nh_time now;
    uint64_t cycle; /* of clk_sys */
    nh_time asked;  /* the wake-up asked for */
    bool replan;    /* something in `due` has changed */

    uint8_t pin_of[PADS], pad_of[256];
    uint32_t raw;        /* levels at the input cells */
    uint8_t drive[PADS]; /* what the pads do now, as nh_out: also what is isolated */
    uint8_t pull[PADS];
    uint32_t unlatched[2];   /* pads that are not isolated: ISO is 0 */
    bool run;                /* the level of the pin RUN */
    uint8_t wired[TALKS][4]; /* what the runtime knows about the ports for messages, see talk.c */
    uint32_t cause;          /* a reset is due, with these bits of POWMAN_CHIP_RESET */
    bool powered;            /* the core has started once since the supply came */
    bool supplied;           /* DVDD is high enough for the core */
    bool held;               /* the core is in reset, or in its ROM */
    uint64_t clocked_with;   /* what the core has been told */
    double amps, core_volts;

    struct {
        uint32_t ctrl, vsel;
        double volts, wanted; /* what its source gives, and the voltage that it is after now */
        double back, asked,
            held; /* VREG_FB, and the current for the difference: at once, and for as long as it lasts */
        bool on;
        nh_time looked;  /* when last */
        nh_time changed; /* what the core draws, and .. */
        double told;     /* .. as much of it as the source knows */
        bool good;       /* VOUT_OK */
    } regulator;
    /* POWMAN keeps these over all resets but those of the supply, of RUN, and its own. */
    struct {
        uint32_t reset, wdsel, scratch[12], bad;
    } powman;
    /* Of the watchdog and the oscillators, which a reset by PSM may spare */
    struct {
        uint32_t reason, scratch[8];
    } kept;
    struct {
        uint32_t ctrl, startup;
        bool stable;
    } xosc;
    struct {
        uint32_t ctrl, freqa, freqb, random, div, phase;
        bool bad;
    } rosc;

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    struct {
        uint32_t ctrl[GENERATORS], div[GENERATORS];
        uint32_t wake[2], sleep[2], inte, intf;
        uint8_t ref_from, sys_from; /* where the switches without glitches stand */
        uint32_t reference, least, most, delay, interval, source, status, result; /* the frequency counter */
        uint64_t period[SOURCES];                                                 /* femtoseconds, 0 for none */
    } clk;
    pll pll[2];
    struct {
        uint32_t on, cycles[TICKERS];
    } ticks;
    uint32_t held_blocks, resets_wdsel; /* RESETS */
    uint32_t psm_wdsel, psm_off, psm_on;
    struct {
        uint32_t bypass[2], debug, memories, aux;
    } syscfg;
    struct {
        uint8_t ram[1024];
        uint32_t once[2], locks;
    } boot;
    uint32_t qmi[21];               /* its registers, by their offset */
    uint8_t read_mode, command_div; /* how the flash is read, and the clock of its commands */
    struct {
        uint32_t at, from, left; /* what is still to do; from: in the RAM */
        uint32_t now;            /* so many bytes of it are under way; 0: nothing is */
        nh_time until;           /* when all is done */
        bool erases, blocks;     /* blocks: 64 KB at once where that fits */
        bool watched;            /* the core is not in the ROM, see flash_watches() */
        uint8_t data[256];
    } flash;
    struct {
        uint32_t at, back; /* the function that takes longer, and where to it returns; 0: none */
        bool inside;       /* the core is there and not at an interrupt */
        uint64_t left;     /* cycles that it still takes after an interrupt; 0 if the flash says when it is ready */
    } rom;

    struct {
        uint32_t ctrl[DIE_PADS], pad[DIE_PADS];
        uint32_t edges[6], inte[6], intf[6];
        uint32_t volts, swclk, swd;
        uint32_t seen;          /* what the blocks behind a pad see */
        uint32_t heard;         /* pads whose edges mean something to more than the registers */
        uint32_t with[SIGNALS]; /* pads that have this signal */
    } io;
    struct {
        uint32_t out[2], oe[2], fifo, locks, bells, softirq;
        uint32_t mtime_ctrl, compare[2];
        counter mtime;
    } sio;
    timer timer[2];
    struct {
        uint32_t ctrl, load;
        counter gone;
    } dog;
    uart uart[UARTS];
    spi spi[SPIS];
    i2c i2c[I2CS];
    struct {
        slice slice[SLICES];
        uint32_t raw, inte[2], intf[2];
    } pwm;
    adc adc;
    struct {
        channel channel[CHANNELS];
        uint32_t busy, raw, inte[4], intf[4], locked; /* a bit for each channel */
        uint32_t pace[4], sniff, sum;
        uint64_t paced_since[4]; /* the cycle in which a timer was set */
        uint64_t until;          /* the cycle in which the last item was through */
        uint8_t now, bunch;      /* the channel at work, and how many items it moves together */
        uint8_t last;            /* the one that has written last */
    } dma;
    struct {
        pio_registers block[PIOS];
        pio_state now, ahead, mark;          /* ahead: what will be; mark: to recognise a loop */
        uint64_t loop;                       /* cycles after which the state of `ahead` comes back, or 0 */
        uint32_t patience;                   /* steps */
        bool tired;                          /* it ended for lack of that */
        bool polled, asked;                  /* somebody reads registers of state; and has since the last wake-up */
        uint32_t minded;                     /* machines whose FIFOs somebody looks at */
        uint32_t lines, out[PIOS], oe[PIOS]; /* what the core and the pads have been told */
        uint32_t eyes;                       /* pads that a program looks at */
        uint64_t moved;                      /* the cycle in which a pad last had another level */
        uint32_t inverted, low, high;        /* INOVER */
    } pio;
    usb usb;
    doubler doubler[2];
    struct {
        uint64_t salt;   /* its lower 40 bits */
        uint32_t random; /* what has become of the others */
        uint8_t count;
        bool failed;
    } rcp;
};

/* soc.c */
typedef struct block {
    uint32_t base;
    uint8_t reset;
    int n;
    const block_kind *kind;
    const char *name;
} block;

static const block blocks[BLOCKS];
static void wait_cycle(chip *c, int what, uint64_t cycle); /* NEVER for not at all */
static void wait_time(chip *c, int what, nh_time when);
static bool block_on(const chip *c, int block); /* not held in reset */
static void irq_line(nh_part *p, chip *c, int irq, bool on);
static void stays(nh_part *p, const chip *c, uint64_t change); /* see soc.c */
static void stays_until(nh_part *p, const chip *c, nh_time change);
static void refuse(nh_part *p, const char *what); /* "... is not modelled" */
static uint32_t no_register(nh_part *p, const char *unit, uint32_t reg);
static uint32_t put(uint32_t old, uint32_t value, how how);
extern const nh_cortex_chip rp2350_arm;

/* clock.c */
static void clocks_update(nh_part *p, chip *c);
static uint64_t ticker_period(const chip *c, int ticker); /* femtoseconds, or 0 */
static void watchdog_bites(nh_part *p, chip *c, uint32_t reason);

/* power.c */
static void ask_reset(chip *c, uint32_t cause);
static void supply_current(nh_part *p, chip *c);
static void blocks_hold(nh_part *p, chip *c, uint32_t held);
static void core_waits(nh_part *p, chip *c); /* for the end of the ROM */
static void quiet_current(nh_part *p, const chip *c);

/* pins.c */
static void pads_out(nh_part *p, chip *c, uint32_t pads);       /* they may have something else to put out */
static void signal_out(nh_part *p, chip *c, int signal);        /* the same for all that have this signal */
static bool signal_in(const chip *c, int signal);               /* the level of a signal that comes in */
static void pad_level(nh_part *p, chip *c, int pad, bool high); /* its input cell reports a new level */

/* What a block does to one of its signals that a pad brings out, and that something has become of one that
 * comes in: its level or its pads */
typedef struct wire {
    bool high, drives;
} wire;
static wire uart_out(const chip *c, int n, int signal);
static wire spi_out(const chip *c, int n, int signal);
static void uart_in(nh_part *p, chip *c, int n, int signal);
static void spi_wire(nh_part *p, chip *c, int n);
static wire i2c_out(const chip *c, int n, int signal);
static void i2c_in(nh_part *p, chip *c, int n);
static wire pwm_out(const chip *c, int signal);
static void pwm_in(nh_part *p, chip *c, int slice);

/* pio.c: something has become of a pad that it looks at, or of its INOVER; the cycles up to now are done; what the
 * others want to know has changed */
static wire pio_out(const chip *c, int block, int pad);
static void pio_in(nh_part *p, chip *c);
static void pio_overrides(nh_part *p, chip *c, int pad, uint32_t how);
static void pio_look(nh_part *p, chip *c);
static void pio_plan(chip *c);
static uint32_t pio_credits(const chip *c, uint32_t request);

/* usb.c: VBUS may be there or have gone. And its memory, by address */
static void usb_wires(nh_part *p, chip *c);
static uint32_t usb_load(nh_part *p, chip *c, uint32_t addr, int bytes);
static void usb_store(nh_part *p, chip *c, uint32_t addr, uint32_t value, int bytes);

/* flash.c */
static void flash_boots(nh_part *p, chip *c);
static void flash_breaks(nh_part *p, chip *c, bool supply);
static void flash_maintains(nh_part *p, chip *c, uint32_t addr); /* a write to that space of XIP */

/* redundancy.c */
static void redundancy_reset(chip *c);
static bool redundancy_does(nh_part *p, chip *c, uint32_t w);

/* rom.c */
/* ESTIMATE: what a call takes, for a walk through a table and for little else */
enum { LOOKUP_CYCLES = 200, CALL_CYCLES = 50 };
static void rom_done(nh_part *p, chip *c); /* the function that takes longer is ready */
static void rom_due(nh_part *p, chip *c, int n);

/* rp2350.c: the bus, and which block lies at an address, or -1 */
static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes);
static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);
static int block_at(uint32_t addr);
static uint32_t lanes(int bytes); /* a mask of so many bytes */

/* dma.c */
static bool dma_waits_for(const chip *c, uint32_t request); /* some channel does */
static void dma_pulse(chip *c, uint32_t request);           /* it has happened once more */
static void dma_look(chip *c);                              /* something may have to be moved */

#endif
