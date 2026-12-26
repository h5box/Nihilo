/* shared.h - what the models of the RP2040 and the RP2350 have in common. Most blocks of the first came back in the
 * second, some with more of the same: the files beside this one hold them once, for both, and the chapters that they
 * name (DS) are those of the datasheet of the RP2350. In what way the two differ is told by constants, which each
 * of them has in its chip.h before it includes this one. A register that a chip does not have lies at MISSING there or
 * behind it, where no access gets.
 *
 * A block of registers is a line in the list of blocks (B) with its address, its bit in the registers RESETS
 * and its kind; the kind is a table of functions below. The skeleton, frame.c, answers for a block that is held in
 * reset or does not exist; the functions of a kind are only called for one that lives. What a block waits
 * for is a line in one of two lists of alarms (W): name, function, number.
 */
#ifndef SHARED_H
#define SHARED_H

typedef struct chip chip;

#define IRQ_NUMBER(name, n) IRQ_##name = n,
enum { IRQ_LIST(IRQ_NUMBER) };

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

#define WAIT_NUMBER(name, ...) WAIT_##name,
enum { CLOCKED_LIST(WAIT_NUMBER) CLOCKED, BEFORE_TIMED = CLOCKED - 1, TIMED_LIST(WAIT_NUMBER) WAITS };

/* From this one up to but without that one. For a chip that has no such registers there are none in between. */
static bool within(uint32_t reg, uint32_t from, uint32_t to) {
    return reg >= from && reg < to;
}

enum { PAD_WORDS = (DIE_PADS + 7) / 8, NO_PAD = 0xff };

/* What the pads bring to and from peripherals, DS table 678. After them those that nothing here knows. */
enum {
    SIG_UART0_TX,                   /* then RX, CTS and RTS, and the same of UART1 */
    SIG_SPI0_RX = SIG_UART0_TX + 8, /* then CSN, SCK and TX, and the same of SPI1 */
    SIG_I2C0_SDA = SIG_SPI0_RX + 8, /* then SCL, and the same of I2C1 */
    SIG_PWM = SIG_I2C0_SDA + 4,     /* slice * 2, and 1 for its output B */
    SIG_USB_VBUS = SIG_PWM + 16,
    SIG_PIO0, /* and one for each block: any of its 32 outputs, by the number of the pad */
    SIGNALS = SIG_PIO0 + PIOS,
    SIG_SIO = SIGNALS,
    SIG_NONE,
    SIG_OTHER,
};

/* IO_BANK0 and PADS_BANK0, see pins.c */
typedef struct pads_state {
    uint32_t ctrl[DIE_PADS], pad[DIE_PADS];
    uint32_t edges[PAD_WORDS], inte[PAD_WORDS], intf[PAD_WORDS];
    uint32_t volts, swclk, swd;
    uint32_t seen;          /* what the blocks behind a pad see */
    uint32_t heard;         /* pads whose edges mean something to more than the registers */
    uint32_t with[SIGNALS]; /* pads that have this signal */
} pads_state;

/* Something that counts up with the ticks of a period, see time.c */
typedef struct counter {
    uint64_t held; /* what it was at `since` */
    nh_time since;
    uint64_t tick; /* femtoseconds, 0 while it stands */
} counter;

typedef struct xosc_state {
    uint32_t ctrl, startup;
    bool stable;
} xosc_state;

typedef struct rosc_state {
    uint32_t ctrl, freqa, freqb, random, div, phase;
    bool bad;
} rosc_state;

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

/* Of the watchdog, what a reset may spare */
typedef struct kept_state {
    uint32_t reason, scratch[8];
} kept_state;

typedef struct dog_state {
    uint32_t ctrl, load;
    counter gone;
} dog_state;

/* The generators, see generators.c */
typedef struct clock_state {
    uint32_t ctrl[GENERATORS], div[GENERATORS];
    uint32_t wake[2], sleep[2], inte, intf;
    uint8_t ref_from, sys_from; /* where the switches without glitches stand */
    uint32_t reference, least, most, delay, interval, source, status, result; /* the frequency counter */
    uint64_t period[SOURCES];                                                 /* femtoseconds, 0 for none */
} clock_state;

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
    bool loops;   /* the character under way is still to be heard by itself: */
    nh_msg looped;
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

typedef struct slice {
    uint32_t csr, div, cc, top;
    uint32_t cc_now, top_now; /* since the last wrap */
    uint64_t at;              /* cycle up to which it has been counted */
    uint64_t gone;            /* sixteenths of a cycle in the period under way */
    bool b;                   /* the level at its input B */
} slice;

typedef struct pwm_state {
    slice slice[SLICES];
    uint32_t raw, inte[PWM_LINES], intf[PWM_LINES];
} pwm_state;

enum { SENSOR = 4 }; /* its channel */
typedef struct adc {
    uint32_t cs, fcs, div, inte, intf, result;
    uint16_t fifo[ADC_DEEP];
    uint8_t first, filled, channel; /* channel: the one that is converted */
    bool busy, pending;             /* a start of its pacing timer came while it was at work */
    uint16_t result_next;           /* what the conversion under way will give */
    uint32_t part;                  /* of the pacing timer, 1/256 */
} adc;

typedef struct channel {
    uint32_t from, to, count; /* count: what TRANS_COUNT was last set to */
    uint32_t ctrl, errors;    /* CTRL without its flags, and those of errors */
    uint32_t left;
    uint64_t ticks; /* of its pacing timer that have been counted */
    uint8_t mode, credits;
} channel;
typedef struct dma_state {
    channel channel[CHANNELS];
    uint32_t busy, raw, inte[DMA_LINES], intf[DMA_LINES], locked; /* a bit for each channel */
    uint32_t pace[4], sniff, sum;
    uint64_t paced_since[4]; /* the cycle in which a timer was set */
    uint64_t until;          /* the cycle in which the last item was through */
    /* When the next read and the next write may begin, and which banks the last writes have gone to; see dma_time.c */
    uint64_t reads, writes, last_write, bridge, wrote_at[8]; /* the bridge to the APB takes one thing at a time */
    uint8_t wrote_to[8];
    uint8_t now, bunch; /* the channel at work, and how many items it moves together */
    uint8_t last;       /* the one that has written last */
} dma_state;

/* PIO, see pio.c */
enum { MACHINES_EACH = 4, MACHINES = PIOS * MACHINES_EACH };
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
typedef struct pio_unit {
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
} pio_unit;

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

/* The flash while it erases or programs, see nor.c; and a function of the ROM that takes longer, see calls.c */
typedef struct flash_state {
    uint32_t at, from, left; /* what is still to do; from: in the RAM */
    uint32_t now;            /* so many bytes of it are under way; 0: nothing is */
    nh_time until;           /* when all is done */
    bool erases, blocks;     /* blocks: 64 KB at once where that fits */
    bool watched;            /* the core is not in the ROM, see flash_watches() */
    uint8_t data[256];
} flash_state;
typedef struct rom_state {
    uint32_t at, back; /* the function that takes longer, and where to it returns; 0: none */
    bool inside;       /* the core is there and not at an interrupt */
    uint64_t left;     /* cycles that it still takes after an interrupt; 0 if the flash says when it is ready */
} rom_state;
enum { LATER = 0 };     /* a function says so that is ready when it calls rom_done() */
enum { AT_ONCE = 200 }; /* cycles after which others may want to know what the core does meanwhile */
/* ESTIMATE: what a call takes, for a walk through a table and for little else */
enum { LOOKUP_CYCLES = 200, CALL_CYCLES = 50 };

/* frame.c */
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
static void stays(nh_part *p, const chip *c, uint64_t change); /* see frame.c */
static void stays_until(nh_part *p, const chip *c, nh_time change);
static void refuse(nh_part *p, const char *what); /* "... is not modelled" */
static uint32_t no_register(nh_part *p, const char *unit, uint32_t reg);
static uint32_t put(uint32_t old, uint32_t value, how how);
static uint32_t lanes(int bytes); /* a mask of so many bytes */
static uint32_t assemble(const uint8_t *from, int bytes);

/* The file that is called like the chip: the bus, and which block lies at an address, or -1 */
static uint32_t bus_read(nh_part *p, void *state, uint32_t addr, int bytes);
static void bus_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);
static int block_at(uint32_t addr);
/* Whether the core has got to a function of the ROM, at which nothing stands here */
static bool core_calls(nh_part *p, chip *c, nh_cpu_event event, uint32_t arg);

/* generators.c, ticks.c, power.c */
static void clocks_update(nh_part *p, chip *c);
static uint64_t ticker_period(const chip *c, int ticker); /* femtoseconds, or 0 */
static void watchdog_bites(nh_part *p, chip *c, uint32_t reason);

/* resets.c, power.c */
static void ask_reset(chip *c, uint32_t cause);
static void supply_current(nh_part *p, chip *c);
static void blocks_hold(nh_part *p, chip *c, uint32_t held);
/* pins.c */
static void pads_out(nh_part *p, chip *c, uint32_t pads);       /* they may have something else to put out */
static void signal_out(nh_part *p, chip *c, int signal);        /* the same for all that have this signal */
static bool signal_in(const chip *c, int signal);               /* the level of a signal that comes in */
static void pad_level(nh_part *p, chip *c, int pad, bool high); /* its input cell reports a new level */
static void pads_irq(nh_part *p, chip *c);                      /* the interrupt line as the registers want it now */
static uint32_t overrides(const chip *c, uint32_t seen);        /* levels after INOVER */
/* sio.c of the chip: io.seen is about to change, and a pad that may interrupt has changed. */
static void pads_move(chip *c);
static void pads_ask(nh_part *p, chip *c);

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

/* The start: power.c of the chip */
static void core_waits(nh_part *p, chip *c); /* for the end of the ROM */

/* nor.c */
static bool flash_begins(nh_part *p, chip *c, bool erases, uint32_t at, uint32_t from, uint32_t bytes, bool blocks);
static void flash_breaks(nh_part *p, chip *c, bool supply);
static void flash_watches(nh_part *p, chip *c);
static void flash_watched(nh_part *p, chip *c);

/* calls.c */
static void rom_done(nh_part *p, chip *c); /* the function that takes longer is ready */
static void rom_due(nh_part *p, chip *c, int n);

/* dma.c */
static bool dma_waits_for(const chip *c, uint32_t request); /* some channel does */
static void dma_pulse(chip *c, uint32_t request);           /* it has happened once more */
static void dma_look(chip *c);                              /* something may have to be moved */

#endif
