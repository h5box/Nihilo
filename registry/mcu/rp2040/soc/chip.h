/* chip.h - state of the model of an RP2040 and in what way its blocks differ from those of an RP2350.
 *
 * Written after the datasheet of the RP2040, build of 20 February 2025 (DS), and, for what the ROM leaves behind, after
 * its published source. Most blocks came back in the RP2350: their files are those of registry/mcu/rp2350/soc, and the
 * chapters named there are of the other datasheet. Where the documents say nothing, a comment names the assumption.
 * What has an effect on the real chip and none here is refused with a fault, so that nobody comes to rely on it.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

NH_SOC_DECLARE(rp2040);

#define BIT(n) (1u << (n))
#define NEVER UINT64_MAX
/* No access has such an offset: what the chip does not have */
#define MISSING 0x1000

/* DS 2.6: six banks of SRAM without a gap; and the flash that the board of the package has beside it. */
enum { RAM_BYTES = 0x42000, FLASH_BYTES = 0x200000, ROM_BYTES = 0x4000 };
#define RAM_BASE 0x20000000u
#define FLASH_BASE 0x10000000u
#define SIO_BASE 0xd0000000u

/* Bits of RESETS_RESET, DS 2.14.3. FREE: not among them. */
enum {
    R_ADC,
    R_BUSCTRL,
    R_DMA,
    R_I2C0,
    R_I2C1,
    R_IO_BANK0,
    R_IO_QSPI,
    R_JTAG,
    R_PADS_BANK0,
    R_PADS_QSPI,
    R_PIO0,
    R_PIO1,
    R_PLL_SYS,
    R_PLL_USB,
    R_PWM,
    R_RTC,
    R_SPI0,
    R_SPI1,
    R_SYSCFG,
    R_SYSINFO,
    R_TBMAN,
    R_TIMER,
    R_UART0,
    R_UART1,
    R_USBCTRL,
    FREE,
};
#define ALL_RESETS 0x1ffffffu

enum { PADS = 30, DIE_PADS = 30, SLICES = 8, PADDED_SLICES = 8, CHANNELS = 12, PIOS = 2, ADC_DEEP = 4 };
enum { DMA_LINES = 2, PWM_LINES = 1 };

/* ------------------------ in what way its blocks differ from those of the RP2350 */

/* Oscillators, DS 2.16 and 2.17. 6 MHz with the divider at 16, which it is after a reset. */
#define ROSC_HERTZ (16 * 6e6)
#define ROSC_FREQA_RESET 0u
#define ROSC_RANDOM_RESET 0u
#define ROSC_DIV_PASS 0xaa0u
#define ROSC_DIVIDES 32u /* which 0 stands for */
#define ROSC_DIV_RESET 16u
#define ROSC_DIV_WRONG (ROSC_DIV_PASS + 31) /* DS 2.17.8: what anything else makes of it */
#define XOSC_LOWEST                                                                                                    \
    { 1e6, 1e9, 1e9, 1e9 }
#define XOSC_HIGHEST                                                                                                   \
    { 15e6, 0, 0, 0 }
enum { ROSC_RANDOM = MISSING, ROSC_DORMANT = 0x0c, XOSC_COUNT = 0x1c, PLL_INTR = MISSING };
#define LPOSC_HERTZ 0
/* Generators, DS 2.15 */
enum { CLK_FRACTION = 8, CLK_RESUS_CTRL = 0x78, CLK_SYS_RESET = 0 };
#define CLK_ENABLED 0u
#define CLOCKS_KNOWN 0x7fffu /* of WAKE_EN1 */

/* PSM, DS 2.13: its 17 stages, of which the last is core 1 */
#define PSM_ALL 0x1ffffu
#define PSM_WITHOUT_OSCILLATORS (PSM_ALL & ~3u) /* ROSC and XOSC */
#define PSM_PROC1 BIT(16)

/* Timer and watchdog, DS 4.6 and 4.7. Erratum RP2040-E1: it counts down twice with each tick. */
enum { TIMER_LOCKED = MISSING, TIMER_SOURCE = MISSING + 4, TIMER_INTR = 0x34, DOG_STEPS = 2 };
#define DOG_TICKS_AT "WATCHDOG_TICK"

/* Pads, DS 2.19 */
#define PAD_ISO 0u
#define PAD_RESET 0x56u
#define PAD_SWCLK_RESET 0xdau
#define PAD_FUNCTIONS "DS table 280"
enum { OUTOVER_SHIFT = 8, OEOVER_SHIFT = 12, IO_SUMMARY = MISSING, IO_INTR0 = 0x0f0, IO_END = 0x190 };

/* The converter, DS 4.9: AINSEL has three bits, RROBIN five */
#define CS_BITS 0x1f700bu

/* DMA, DS 2.5.7 */
enum {
    DMA_TO_AT = 5, /* bits of CTRL */
    DMA_WAYS = 1,
    DMA_RING_AT = 6,
    DMA_CHAIN_AT = 11,
    DMA_REQUEST_AT = 15,
    DMA_QUIET_AT = 21,
    DMA_TIMER0 = 0x420,
    DMA_TRIGGER = 0x430,
    DMA_SNIFF_CTRL = 0x434,
    DMA_SNIFF_DATA = 0x438,
    DMA_LEVELS = 0x440,
    DMA_ABORT = 0x444,
    DMA_N_CHANNELS = 0x448,
    DMA_SECCFG = MISSING,
    DMA_SECCFG_IRQ0 = MISSING,
    DMA_SECCFG_MISC = MISSING,
    DMA_MPU = MISSING,
    DMA_MPU_END = MISSING,
    DMA_MODES = false, /* TRANS_COUNT has all of its 32 bits for the count */
    DMA_ABORT_CHAINS = false,
};
#define DMA_EMPTY_CHAINS "DS 2.5.2.3"

/* PIO, DS 3 */
#define PIO_VERSION 0u
#define PIO_INT_BITS 0xfffu
#define SHIFT_BITS 0xffff0000u
#define STATUS_SEL(exec) ((exec) >> 4 & 1)
#define STATUS_N(exec) ((exec) & 15)
enum { PIO_PUTGET = MISSING, PIO_BASE = 2 * MISSING, PIO_INTR = 0x128 };

/* USB, DS 4.1 */
#define PHY_ISO 0u
#define SIE_OTHERS (15u << 15)
#define USB_STATUS 0xff0f0f1du
#define USB_INTERRUPTS 0xfffffu
#define USB_SLOW "RP2040-E16"
enum { USB_TUNING = MISSING, USB_STAMP_RAW = MISSING };

/* ------------------------------------------------------------------------ */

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
    W(PWM6, pwm_due, 6)                                                                                                \
    W(PWM7, pwm_due, 7)                                                                                                \
    W(I2C0, i2c_due, 0)                                                                                                \
    W(I2C1, i2c_due, 1)                                                                                                \
    W(PIO, pio_due, 0)                                                                                                 \
    W(DMA, dma_due, 0)                                                                                                 \
    W(SSI, ssi_due, 0)                                                                                                 \
    W(ROM, rom_due, 0)                                                                                                 \
    W(PADS, pads_due, 0)
#define TIMED_LIST(W)                                                                                                  \
    W(START, start_due, 0)                                                                                             \
    W(REGULATOR, regulator_due, 0)                                                                                     \
    W(RESET, reset_due, 0)                                                                                             \
    W(XOSC, xosc_due, 0)                                                                                               \
    W(PLL_SYS, pll_due, 0)                                                                                             \
    W(PLL_USB, pll_due, 1)                                                                                             \
    W(COUNTER, counter_due, 0)                                                                                         \
    W(TIMER0, timer_due, 0)                                                                                            \
    W(WATCHDOG, watchdog_due, 0)                                                                                       \
    W(UART0_TX, uart_send_due, 0)                                                                                      \
    W(UART1_TX, uart_send_due, 1)                                                                                      \
    W(SPI0, spi_due, 0)                                                                                                \
    W(SPI1, spi_due, 1)                                                                                                \
    W(SPI0_QUIET, spi_quiet_due, 0)                                                                                    \
    W(SPI1_QUIET, spi_quiet_due, 1)                                                                                    \
    W(UART0_RX, uart_quiet_due, 0)                                                                                     \
    W(UART1_RX, uart_quiet_due, 1)                                                                                     \
    W(ADC, adc_due, 0)                                                                                                 \
    W(ADC_PACE, adc_pace_due, 0)                                                                                       \
    W(FLASH, flash_due, 0)                                                                                             \
    W(XIP, xip_due, 0)                                                                                                 \
    W(USB_RESET, usb_reset_due, 0)                                                                                     \
    W(USB_QUIET, usb_quiet_due, 0)                                                                                     \
    W(USB_ANSWER, usb_answer_due, 0)
/* clang-format on */

/* Bits of CHIP_RESET that say why the chip started, DS 2.12.8; and one of the model for the watchdog, whose own
 * register REASON tells that */
#define HAD_POR BIT(8)
#define HAD_RUN BIT(16)
#define HAD_WATCHDOG BIT(31)

/* Clock generators, in the order of their registers; and what they and others are made from. */
enum { GPOUT0, GPOUT1, GPOUT2, GPOUT3, CLK_REF, CLK_SYS, CLK_PERI, CLK_USB, CLK_ADC, CLK_RTC, GENERATORS };
enum { ROSC = GENERATORS, XOSC, LPOSC, PLL_SYS, PLL_USB, GPIN, NO_CLOCK, SOURCES };
/* Whom a tick generator serves: there is one for all */
enum { TICK_TIMER0, TICK_WATCHDOG };

/* Who asks for a transfer, DS table 120 */
enum {
    DREQ_PIO_END = 16, /* four to send and four to receive for each block */
    DREQ_SPI0_TX = 16,
    DREQ_UART0_TX = 20,
    DREQ_PWM_WRAP0 = 24,
    DREQ_I2C0_TX = 32,
    DREQ_ADC = 36,
    DREQ_TIMER0 = 59,
    DREQ_ALWAYS = 63,
};

/* What the shared files call by the names of the RP2350, which has two timers and two lines for PWM */
#define IRQ_TIMER0_0 IRQ_TIMER_0
#define IRQ_PWM_WRAP_0 IRQ_PWM_WRAP
#define B_TIMER0 B_TIMER

#include "mcu/rp2350/soc/shared.h"

/* SSI, see flash.c. What the select line of the flash does: what SSI says, or what a program wants by hand */
enum { SSI_DEEP = 16 };
enum { SELECT_BY_SSI, SELECT_LOW, SELECT_HIGH };
typedef struct words {
    uint32_t word[SSI_DEEP];
    uint8_t first, filled;
} words;
typedef struct ssi {
    uint32_t ctrlr0, ctrlr1, baud, ser, spi, sample;
    uint32_t fill; /* cycles for a line of the cache */
    words tx, rx;
    uint8_t forced;
    bool on, shifts, overrun;
    bool reads; /* it is set so that XIP reads the flash */
} ssi;

struct chip {
    nh_cortex core; /* has to be first */
    uint8_t ram[RAM_BYTES];
    NH_CACHE(4096) lines;

    /* The moment of the callback under way. */
    nh_time now;
    uint64_t cycle; /* of clk_sys */
    nh_time asked;  /* the wake-up asked for */
    bool replan;    /* something in `due` has changed */

    uint8_t pin_of[PADS], pad_of[256];
    uint32_t raw; /* levels at the input cells */
    struct {
        uint32_t seen;  /* what io.seen was up to .. */
        uint64_t until; /* .. this cycle; the latest first */
    } before[3];
    uint8_t drive[PADS]; /* what the pads do now, as nh_out */
    uint8_t pull[PADS];
    uint32_t unlatched[2];   /* all: here no pad can be isolated */
    bool run;                /* the level of the pin RUN */
    uint8_t wired[TALKS][4]; /* what the runtime knows about the ports for messages, see talk.c */
    uint32_t cause;          /* a reset is due, with these bits of CHIP_RESET */
    bool powered;            /* the core has started once since the supply came */
    bool supplied;           /* DVDD is high enough for the core */
    bool held;               /* the core is in reset, or in its ROM */
    bool to_drive;           /* the next start shows the drive, whatever there is to start */
    bool loaded;             /* a program for the RAM has been started since the supply came */
    uint32_t start[2];       /* for the core that starts: its stack and its first instruction */
    uint64_t clocked_with;   /* what the core has been told */
    double amps, core_volts;

    struct {
        uint32_t ctrl, bod;
        double volts; /* what its source gives */
        bool good;    /* ROK */
        nh_time looked;
    } regulator;
    uint32_t reason; /* CHIP_RESET */
    /* A reset by PSM may spare these. */
    kept_state kept;
    xosc_state xosc;
    rosc_state rosc;

    /* What the flash itself is at, which no reset of the chip reaches */
    struct {
        uint32_t bytes, address; /* since it was selected */
        uint8_t command;
        bool enabled;    /* WEL */
        bool continuous; /* it takes the next address without a command */
    } memory;

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    clock_state clk;
    pll pll[2];
    uint32_t tick;                      /* WATCHDOG_TICK */
    uint32_t held_blocks, resets_wdsel; /* RESETS */
    uint32_t psm_wdsel, psm_off, psm_on;
    struct {
        uint32_t nmi[2], config, bypass[2], debug;
    } syscfg;
    ssi ssi;
    struct {
        uint32_t ctrl[6];
        uint8_t pad[7];
    } qspi;
    uint8_t command_div; /* the clock of the commands that the ROM sends to the flash */
    flash_state flash;
    rom_state rom;

    pads_state io;
    struct {
        uint32_t out[2], oe[2], fifo, locks;
    } sio;
    struct {
        uint32_t dividend, divisor, quotient, rest;
        uint64_t ready;
        bool dirty;
    } divider;
    timer timer[1];
    dog_state dog;
    uart uart[UARTS];
    spi spi[SPIS];
    i2c i2c[I2CS];
    pwm_state pwm;
    adc adc;
    dma_state dma;
    pio_unit pio;
    usb usb;
};

extern const nh_cortex_chip rp2040_arm;

/* power.c */
static void quiet_current(nh_part *p, const chip *c);
static void waits_for_program(nh_part *p, chip *c);

#endif
