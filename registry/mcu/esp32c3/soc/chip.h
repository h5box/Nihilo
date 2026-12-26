/* chip.h - state of the ESP32-C3 model and what its parts tell each other.
 *
 * Written after the Technical Reference Manual V1.4 (TRM) and the datasheet of the chip V2.5 (DS).
 * Where they say nothing, a comment names the assumption. What has an effect on the real chip and
 * none here is refused with a fault, so that nobody comes to rely on it. What the ROM does before
 * the program was seen in Espressif's emulator, which runs the true one.
 *
 * All times are picoseconds. The peripherals have clocks of their own - 40 MHz from the crystal, 80
 * MHz from the PLL - whose periods are whole numbers of them.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cpu.h"

NH_SOC_DECLARE(esp32c3);

#define BIT(n) (1u << (n))
#define BIT64(n) (1ull << (n))
#define NEVER NH_NEVER

/* Registers of the core, as the ABI names them */
enum { RA = 1, SP = 2, T0 = 5, T1, T2 };

/* TRM tables 3.3-1 and 3.3-2 */
enum { RAM_BYTES = 384 << 10, FLASH_BYTES = 4 << 20, FAST_BYTES = 8 << 10 };
#define RAM_DATA 0x3fc80000u
#define RAM_CODE 0x40380000u
#define FLASH_DATA 0x3c000000u
#define FLASH_CODE 0x42000000u
#define FAST_BASE 0x50000000u

#define XTAL_PS 25000u /* 40 MHz */

enum { PADS = 22 };

/* Interrupt sources, TRM table 8.3-1 */
enum {
    SOURCE_GPIO = 16,
    SOURCE_SPI2 = 19,
    SOURCE_UART0 = 21,
    SOURCE_UART1 = 22,
    SOURCE_LEDC = 23,
    SOURCE_TWAI = 25,
    SOURCE_USB = 26,
    SOURCE_RTC = 27,
    SOURCE_RMT = 28,
    SOURCE_I2C = 29,
    SOURCE_TG0_T0 = 32,
    SOURCE_TG0_WDT,
    SOURCE_TG1_T0,
    SOURCE_TG1_WDT,
    SOURCE_SYSTIMER = 37, /* the first of three */
    SOURCE_ADC = 43,
    SOURCE_DMA = 44, /* the first of three */
    SOURCES = 62,
};

/* Signals of the GPIO matrix, TRM table 5.11-1 */
enum {
    SIGNAL_U0RXD = 6,
    SIGNAL_U0TXD = 6,
    SIGNAL_U1RXD = 9,
    SIGNAL_U1TXD = 9,
    SIGNAL_I2SO_BCK = 13,
    SIGNAL_I2SO_WS,
    SIGNAL_I2S_SD,    /* in and out */
    SIGNAL_LEDC = 45, /* the first of six */
    SIGNAL_SPI_CLK = 63,
    SIGNAL_SPI_Q = 64,
    SIGNAL_SPI_D = 65,
    SIGNAL_RMT = 51,
    SIGNAL_TWAI = 74, /* in and out */
    SIGNAL_GPIO = 128,
    INPUTS = 128,
};

/* What the chip waits for. */
enum {
    WAIT_SYSTIMER,
    WAIT_ALARMS = WAIT_SYSTIMER + 3,
    WAIT_TIMER = WAIT_ALARMS, /* the general timers */
    WAIT_SEND = WAIT_TIMER + 2,
    WAIT_RECEIVE = WAIT_SEND + 2,
    WAIT_MWDT = WAIT_RECEIVE + 2,
    WAIT_RWDT = WAIT_MWDT + 2,
    WAIT_SWD,
    WAIT_CALIBRATION,
    WAIT_LEDC_TIMER,
    WAIT_LEDC_CHANNEL = WAIT_LEDC_TIMER + 4,
    WAIT_ADC = WAIT_LEDC_CHANNEL + 6,
    WAIT_USB,
    WAIT_TWAI,
    WAIT_RMT,
    WAIT_SPI2,
    WAIT_SPI1,
    WAIT_SPI0,  /* the registers of the cache have settled */
    WAIT_FLASH, /* the end of erasing or programming */
    WAIT_LINES, /* what the flash draws is counted anew */
    WAIT_RTC_TIMER,
    WAIT_RISE,  /* the end of a sleep: the crystal swings again */
    WAIT_START, /* the program in the ROM goes on */
    WAIT_ROM,   /* a function of the ROM does */
    WAIT_CORE,  /* a reset, a trap or an interrupt has to be looked at */
    WAITS,
};

/* Codes of resets, TRM table 6.1-1 */
enum {
    RESET_CHIP = 0x01,
    RESET_SOFTWARE = 0x03,
    RESET_MWDT0 = 0x07,
    RESET_MWDT1 = 0x08,
    RESET_RWDT_CORE = 0x09,
    RESET_MWDT0_CPU = 0x0b,
    RESET_SOFTWARE_CPU = 0x0c,
    RESET_RWDT_CPU = 0x0d,
    RESET_RWDT = 0x10,
    RESET_MWDT1_CPU = 0x11,
    RESET_SWD = 0x12,
    RESET_USB_UART = 0x15,
};

/* A register, or `count` alike in a row: what it holds after a reset, and the bits a program can
 * change. Others that it writes with another value than they have are refused. */
typedef struct reg {
    uint16_t at, count; /* at: offset / 4 */
    enum {
        PLAIN,    /* holds what was written */
        SHOWN,    /* tells something: its unit is asked for the value */
        ACTS = 2, /* does something when it is written, and reads as 0 */
    } kind;
    uint32_t reset, can;
    const char *name;
} reg;

/* Instead of bit 31, which is reserved in both. */
#define SECOND BIT(31)

typedef struct unit {
    uint32_t base, size;
    const reg *regs;
    uint32_t count;
    size_t at;       /* where its values lie in the chip */
    uint32_t enable; /* its bit in PERIP_CLK_EN0 and PERIP_RST_EN0; from EN1 with SECOND */
    const char *name;
} unit;

enum { UART_WORDS = 0x84 / 4, GPIO_WORDS = 0x630 / 4, MUX_WORDS = 0x100 / 4 };
enum { SYSTEM_WORDS = 0x5c / 4, MATRIX_WORDS = 0x198 / 4, RTC_WORDS = 0x130 / 4 };
enum { SYSTIMER_WORDS = 0x74 / 4, TIMG_WORDS = 0x100 / 4, USB_WORDS = 0x4c / 4 };
enum { LEDC_WORDS = 0xd4 / 4, LEDC_TIMERS = 4, LEDC_CHANNELS = 6 };
enum { ADC_WORDS = 0x58 / 4, ANALOG_WORDS = 0x4c / 4, EFUSE_WORDS = 0x7c / 4 };
enum { WATCH_WORDS = 0x9c / 4, SENSITIVE_WORDS = 0x174 / 4 };
enum { SPI_WORDS = 0xec / 4, I2S_WORDS = 0x70 / 4, I2S_FIFO = 64 /* words, TRM 29.4 */ };
enum { DMA_WORDS = 0x284 / 4, DMA_CHANNELS = 3, DMA_FOR_I2S = 3 /* TRM table 2.4-1 */ };
enum { FLASH_BUFFER = 64, SPI1_WORDS = 0xe0 / 4, SPI0_WORDS = 0xe4 / 4, SYSCON_WORDS = 0xb4 / 4, LONE_REGS = 7 };
enum { FIFO_BYTES = 128 };
enum { EXTMEM_WORDS = 0x104 / 4, TABLE_PAGES = 128, SEEN_PAGES = 64 /* of 64 KiB, as many as the flash has */ };

/* Ports of the runtime */
enum { USB_PORT = NH_CHIP_PORT, SPI_PORT, CAN_PORT, I2S_PORT, UART_PORT /* and the next */ };

typedef struct uart {
    uint32_t r[UART_WORDS];
    uint32_t clkdiv, conf0; /* as of the last REG_UPDATE, which brings them into force */
    uint8_t tx[FIFO_BYTES], rx[FIFO_BYTES];
    uint8_t tx_first, tx_count, rx_first, rx_count;
    uint64_t bit_fs;    /* length of a bit in femtoseconds, 0 while there is none */
    nh_time ends;       /* of the frame being sent */
    nh_time sent_until; /* end of the last one with the gap after it */
    bool sending;
    bool on_wire; /* the runtime says when that is over, not an alarm */
    bool line;    /* at the input of the receiver */
    nh_wire kind; /* of the port, and its pads */
    uint8_t pads[2];
    nh_msg listens; /* what nh_listen() was told, bit_ps 0 for nothing */
    nh_time quiet;  /* end of the last frame received */
    bool may_tell;  /* a byte has come since the last time-out */
} uart;

/* What the USB port and the computer at its other end have agreed on */
typedef struct usb_port {
    bool attached, pulls, configured;
    uint8_t address, next_address;
    uint8_t token, endpoint; /* of the transaction under way; 0: none for this device */
    uint8_t in[64], out[64]; /* to and from the computer */
    uint8_t in_count, out_first, out_count;
    bool in_ready; /* the computer may fetch it */
    bool toggle_in, toggle_out, toggle_control;
    enum { CONTROL_IDLE, CONTROL_SENDS, CONTROL_TAKES, CONTROL_AGREES, CONTROL_STALLS } control;
    uint8_t reply[128], reply_count, reply_at, sent;
    uint32_t slow;           /* frames in a row for which the clock was too slow */
    bool download, restarts; /* what the lines RTS and DTR of the serial port have asked for */
} usb_port;

typedef struct ledc_timer {
    bool runs, asked; /* asked: settings wait for the end of the period */
    uint8_t bits;     /* of the counter */
    uint32_t divider; /* in 1/256 */
    nh_time since;    /* start of a pattern of 256 counts */
    uint64_t first;   /* count since then with which the period has begun */
    nh_time end;      /* of the period */
} ledc_timer;

typedef struct ledc_channel {
    bool asked;
    uint32_t conf, hpoint, duty; /* in force, as in the registers */
    uint32_t up, width;          /* of the pulse in this period, in counts */
    uint32_t turn;               /* of 16 periods with pulses that differ by one count */
} ledc_channel;

enum { TWAI_WORDS = 0x80 / 4, TWAI_FIFO = 64, TWAI_FRAMES = 64, FRAME_BYTES = 13 };

typedef struct twai_frame {
    uint8_t bytes[FRAME_BYTES], length; /* as in the receive buffer, and how much of the FIFO it takes */
    bool missed;                        /* there was no room for all of it */
} twai_frame;

typedef struct twai {
    uint32_t r[TWAI_WORDS];
    uint32_t raw;    /* interrupts */
    uint32_t bit_ps; /* length of a bit */
    nh_time since;   /* when it went to the bus */
    bool attached;   /* its pins are a port of the runtime */
    bool joined;     /* it has seen 11 recessive bits and takes part */
    bool off;        /* too many errors, or on the way back from there */
    bool noted;      /* that it went off */
    bool pending;    /* the transmit buffer waits, or is being sent */
    bool complete;   /* the last request has been done */
    bool overrun;
    uint16_t tec;
    uint8_t rec;
    uint8_t filter[8]; /* code and mask */
    uint8_t tx[FRAME_BYTES];
    twai_frame rx[TWAI_FRAMES];
    uint8_t first, count;
    uint32_t used; /* bytes of the FIFO */
} twai;

enum { RMT_BLOCK = 48 /* words */, RMT_WORDS = 0x100 + 4 * RMT_BLOCK };

typedef struct rmt {
    uint32_t r[RMT_WORDS];
    uint32_t conf; /* what RMT_CONF_UPDATE_CH0 has brought into force */
    bool sending, high;
    uint16_t next; /* code, fetched already */
    uint32_t at;   /* the one to be fetched after it */
    uint32_t sent; /* codes since the last interrupt for their number */
    nh_time tick;  /* of the clock in front of the divider of the channel */
    nh_time until; /* the end of the code that is sent */
} rmt;

/* One direction of a channel of GDMA: the descriptor in use, as it was read, and the bytes moved by it */
typedef struct dma_way {
    bool runs;
    uint32_t at, first, buffer, next;
    uint32_t size, done;
} dma_way;

typedef struct watchdog {
    nh_time since; /* start of the stage */
    uint8_t stage;
} watchdog;

/* The general timer of a timer group */
typedef struct timer {
    uint64_t count;
    nh_time since; /* when it had that, less what its divider had counted by then */
    nh_time tick;  /* what a count lasts, 0 while it stands */
    nh_time into;  /* what the divider has counted, while it stands */
} timer;

typedef struct chip {
    nh_cpu cpu; /* has to be first */
    uint8_t ram[RAM_BYTES];
    uint8_t fast[FAST_BYTES];
    NH_CACHE(16384 / 32) cache;
    uint64_t lines_before; /* that had come into it when the current was last computed */
    double line_amps;

    nh_time now; /* moment of the callback under way */
    nh_time due[WAITS];
    nh_time asked;     /* the wake-up asked for */
    bool replan;       /* something in `due` has changed */
    bool enabled;      /* level of the pin EN */
    nh_time supplied;  /* when the supply had come up */
    uint32_t saved_pc; /* where a reset caught the program */
    /* ROM_LOADS: it waits for a program from the computer; ROM_COPIES: it loads the image in the flash */
    enum { RUNNING, ROM_BEGINS, ROM_SPOKE, ROM_ADDED, ROM_LOADS, ROM_COPIES } boot;
    uint32_t said, loaded; /* so much of its text, and where the image begins */
    uint32_t cause;        /* of the last reset */
    bool loads;            /* the last one over USB was for the loader */
    uint32_t raw;          /* levels at the input cells, bit = pad */
    uint32_t seen;         /* those that the digital part sees */
    uint8_t drive[PADS];   /* what the pads do now, as nh_out */
    uint8_t pull[PADS];
    uint32_t strapping;
    uint32_t reset_wanted;
    nh_time slow_tick; /* of the slow oscillator */

    /* Core */
    uint32_t mstatus, mtvec, mscratch, mepc, mcause, mtval, mpcer, mpcmr;
    uint32_t pmpcfg[4], pmpaddr[16], tselect, tcontrol, tdata1[8], tdata2[8];
    uint32_t mpccr; /* count of cycles up to the time `counted_at` */
    nh_time counted_at;
    nh_time period;   /* of the core */
    uint64_t sources; /* that ask, bit = number */
    uint32_t lines;   /* interrupts of the core that a source asks for */
    uint32_t latched; /* rising edges of those, for the type `edge` */
    enum { AWAKE, IN_WFI, HALTED } sleep;
    /* The core is in a function of the ROM: it computes, or waits for a moment, or for room for what it sends,
     * or it is done with a part */
    enum { ROM_NOTHING, ROM_WORKS, ROM_WAITS, ROM_SENDS, ROM_STEPS } rom;
    bool rom_alone; /* no computer has fetched what it sent */

    /* The mode Light-sleep: the core is HALTED in it */
    enum { NO_DOZE, DOZING, RISING } dozes;
    bool dozing;          /* the program has asked for it */
    nh_time dozed;        /* since */
    nh_time held[WAITS];  /* what would have come while the crystal stands still */
    bool pll_set;         /* since it was switched on */
    uint64_t rtc_counted; /* by the timer of the RTC until `rtc_since` */
    nh_time rtc_since;

    uint32_t system[SYSTEM_WORDS], matrix[MATRIX_WORDS], rtc[RTC_WORDS];
    uint32_t gpio[GPIO_WORDS], mux[MUX_WORDS];
    uint32_t usb[USB_WORDS];
    uint32_t watch[WATCH_WORDS], sensitive[SENSITIVE_WORDS];
    uint32_t random; /* the last number, 0 before the first */
    usb_port port;
    uint32_t heard;    /* pads to which something listens */
    uint32_t inputs;   /* levels of the inputs in listeners[] */
    uint32_t gpio_was; /* bit = pad: the level seen when an edge was last looked for */

    uart uarts[2];

    struct {
        uint32_t r[SYSTIMER_WORDS];
        uint32_t length[3]; /* of a period, as loaded */
        uint64_t count[2];  /* of the units at the time `since` */
        nh_time since[2];
        uint64_t target[3]; /* in force; with PERIOD_MODE the next one */
        nh_time valid[2];   /* when what a unit was asked for can be read */
        bool missed[3];     /* a period ended while the target was off */
        bool stuck[3];      /* its next period had ended before it was asked for */
    } systimer;
    uint32_t timg[2][TIMG_WORDS];
    nh_time calibrates_since;
    struct {
        uint32_t r[LEDC_WORDS];
        ledc_timer timers[LEDC_TIMERS];
        ledc_channel channels[LEDC_CHANNELS];
        bool high[LEDC_CHANNELS];
        nh_time tick; /* of the clock of all timers */
    } ledc;
    struct {
        uint32_t r[SPI_WORDS];
        bool stale;    /* settings wait for SPI_UPDATE */
        bool attached; /* to these pins */
        int pins[4];
        uint8_t flags; /* of the transfer under way: mode and order of bits */
        uint32_t bit_ps;
        uint32_t bytes, said, got; /* all, given to the wire, and answered */
    } spi;
    struct {
        uint32_t r[I2S_WORDS];
        uint32_t stale; /* settings wait for UPDATE: bit 0 of the receiver, bit 1 of the sender */
        uint32_t fifo[I2S_FIFO], first, count;
        uint32_t last[2]; /* the frame sent last */
        uint32_t waiting; /* frames given to the runtime */
        uint32_t words;   /* received since the last end */
        uint32_t bit_ps;
        bool hears; /* the frame under way began when the receiver was on */
    } i2s;
    struct {
        uint32_t r[DMA_WORDS];
        dma_way ways[DMA_CHANNELS][2]; /* to memory, and from it */
    } dma;
    twai twai;
    rmt rmt;
    uint32_t extmem[EXTMEM_WORDS], table[TABLE_PAGES];
    uint16_t pages[SEEN_PAGES]; /* for the runtime */
    uint32_t hash[8];           /* what the SHA accelerator has reached, in its order of bytes */
    uint32_t spi1[SPI1_WORDS], spi0[SPI0_WORDS];
    struct {
        nh_time until;              /* the end of the command on the wire, 0 if there is none */
        uint8_t single;             /* the command under way if the controller makes it itself */
        bool dropped;               /* the command under way never reaches the flash */
        bool enabled;               /* write enable latch */
        uint32_t at, bytes;         /* of the operation under way, 0 bytes: none */
        bool erases;                /* it does not program */
        uint8_t data[FLASH_BUFFER]; /* to be programmed */
    } flash;
    uint32_t adc[ADC_WORDS], analog[ANALOG_WORDS], efuse[EFUSE_WORDS];
    uint8_t sar[8]; /* analog registers: of the converter, the regulators and the PLL */
    uint8_t regulators[16], pll[16], reference[16];
    uint32_t syscon[SYSCON_WORDS], lone[LONE_REGS];
    uint32_t adc_code; /* of the conversion under way */
    timer timers[2];
    watchdog mwdt[2], rwdt;
    nh_time swd_fed;
} chip;

/* soc.c: every callback stands between begin() and finish(). */
static void begin(nh_part *p, chip *c);
static void finish(nh_part *p, chip *c);
static void settle(nh_part *p, chip *c);
static void wait_for(chip *c, int what, nh_time when);
static void refuse(nh_part *p, const char *what);
static void lone_reset(chip *c);
static uint32_t bus_read(nh_part *p, chip *c, uint32_t addr, int bytes);

/* power.c */
static void ask_reset(chip *c, uint32_t cause);
static uint32_t line_cycles(const chip *c);
static void chip_reset(nh_part *p, chip *c, uint32_t cause);
static void supply_current(nh_part *p, chip *c);
static nh_time apb_period(const chip *c);
static bool from_pll(const chip *c);
static uint32_t rubbish(uint32_t n);

/* time.c, uart.c, ledc.c: the clock of the bus has changed */
static void watchdogs_plan(chip *c);
static void uart_clock(nh_part *p, chip *c, int n);
static void ledc_clock(nh_part *p, chip *c);

/* sleep.c */
static void sleep_begin(nh_part *p, chip *c);
static void sleep_look(chip *c);
static void rtc_alarm_plan(chip *c);
static double sleep_amps(nh_part *p, const chip *c);

/* pins.c */
static void pad_refresh(nh_part *p, chip *c, int pad);
static void signal_changed(nh_part *p, chip *c, int output);

/* uart.c */
static void uart_line(nh_part *p, chip *c, int n, bool high);

#endif
