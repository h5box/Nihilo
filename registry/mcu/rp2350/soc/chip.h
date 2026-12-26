/* chip.h - state of the model of an RP2350 and what its parts tell each other.
 *
 * Written after the datasheet of the RP2350 of 19 November 2026 (DS), and, for what the ROM leaves behind,
 * after its published source. Where they say nothing, a comment names the assumption. What has an effect on
 * the real chip and none here is refused with a fault, so that nobody comes to rely on it.
 * What the parts tell each other, and what the RP2040 has likewise, is in shared.h.
 */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

NH_SOC_DECLARE(rp2350);

#define BIT(n) (1u << (n))
#define NEVER UINT64_MAX
#define MISSING 0x1000

/* DS 2.2: ten banks of SRAM without a gap; the flash is inside the package of an RP2354. */
enum { RAM_BYTES = 0x82000, FLASH_BYTES = 0x200000, ROM_BYTES = 0x8000 };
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

/* What there is of each kind. The package has 30 pads; the registers are those of the die, which has 48. */
enum { PADS = 30, DIE_PADS = 48, SLICES = 12, PADDED_SLICES = 8, CHANNELS = 16, PIOS = 3, ADC_DEEP = 8 };
enum { DMA_LINES = 4, PWM_LINES = 2 };

/* ------------------------ in what way its blocks differ from those of the RP2040 */

/* Oscillators, DS 8.2 and 8.3. 11 MHz with the divider at 8, which it is after a reset; the range is LOW then. */
#define ROSC_HERTZ (8 * 11e6)
#define ROSC_FREQA_RESET 0x88u
#define ROSC_RANDOM_RESET 0x3f04b16du
#define ROSC_DIV_PASS 0xaa00u
#define ROSC_DIVIDES 256u /* which 0 stands for */
#define ROSC_DIV_RESET 8u
#define ROSC_DIV_WRONG ROSC_DIV_PASS /* DS 8.3.10: what anything else makes of it */
#define XOSC_LOWEST                                                                                                    \
    { 1e6, 10e6, 25e6, 40e6 }
#define XOSC_HIGHEST                                                                                                   \
    { 15e6, 30e6, 60e6, 100e6 }
enum { ROSC_RANDOM = 0x0c, ROSC_DORMANT = 0x10, XOSC_COUNT = 0x10, PLL_INTR = 0x10 };
/* DS 8.4: how far it is off is left out. */
#define LPOSC_HERTZ 32768
/* Generators, DS 8.1: bits behind the point of a divider. From stepping A3 on it starts with the ring oscillator
 * itself. */
enum { CLK_FRACTION = 16, CLK_RESUS_CTRL = 0x84, CLK_SYS_RESET = 0x41 };
#define CLK_ENABLED BIT(28)
#define CLOCKS_KNOWN 0x7fffffffu /* of WAKE_EN1 */

/* PSM, DS 7.4: its 25 stages, of which the last is core 1 */
#define PSM_ALL 0x1ffffffu
#define PSM_PROC1 BIT(24)

/* Timers and watchdog, DS 12.8 and 12.9 */
enum { TIMER_LOCKED = 0x34, TIMER_SOURCE = 0x38, TIMER_INTR = 0x3c, DOG_STEPS = 1 };
#define DOG_TICKS_AT "TICKS_WATCHDOG_CTRL"

/* Pads, DS 9.11 */
#define PAD_ISO BIT(8)
#define PAD_RESET 0x116u
#define PAD_SWCLK_RESET 0x5au
#define PAD_FUNCTIONS "DS table 678"
enum { OUTOVER_SHIFT = 12, OEOVER_SHIFT = 14, IO_SUMMARY = 0x200, IO_INTR0 = 0x230, IO_END = 0x320 };

/* The converter, DS 12.4: AINSEL has four bits, RROBIN nine */
#define CS_BITS 0x1fff00bu

/* DMA, DS 12.6.10 */
enum {
    DMA_TO_AT = 6, /* bits of CTRL */
    DMA_WAYS = 3,
    DMA_RING_AT = 8,
    DMA_CHAIN_AT = 13,
    DMA_REQUEST_AT = 17,
    DMA_QUIET_AT = 23,
    DMA_TIMER0 = 0x440,
    DMA_TRIGGER = 0x450,
    DMA_SNIFF_CTRL = 0x454,
    DMA_SNIFF_DATA = 0x458,
    DMA_LEVELS = 0x460,
    DMA_ABORT = 0x464,
    DMA_N_CHANNELS = 0x468,
    DMA_SECCFG = 0x480,
    DMA_SECCFG_IRQ0 = 0x4c0,
    DMA_SECCFG_MISC = 0x4d0,
    DMA_MPU = 0x500,
    DMA_MPU_END = 0x544,
    DMA_MODES = true, /* TRANS_COUNT has a MODE */
    DMA_ABORT_CHAINS = true,
};
#define DMA_EMPTY_CHAINS "erratum RP2350-E8"

/* PIO, DS 11 */
#define PIO_VERSION 1u
#define PIO_INT_BITS 0xffffu
#define SHIFT_BITS 0xffffc01fu
#define STATUS_SEL(exec) ((exec) >> 5 & 3)
#define STATUS_N(exec) ((exec) & 31)
enum { PIO_PUTGET = 0x128, PIO_BASE = 0x168, PIO_INTR = 0x16c };

/* USB, DS 12.7 */
#define PHY_ISO BIT(2)
#define SIE_OTHERS (31u << 15)
#define USB_STATUS 0xff8f1811u
#define USB_INTERRUPTS 0xffffffu
#define USB_SLOW "RP2350-E12"
enum { USB_TUNING = 0x088, USB_STAMP_RAW = 0x100 };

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
/* Bits of POWMAN_CHIP_RESET that say why the chip started, DS 6.4 */
#define HAD_POR BIT(16)
#define HAD_BOR BIT(17)
#define HAD_RUN_LOW BIT(18)
#define HAD_WATCHDOG_POWMAN_ASYNC BIT(22)
#define HAD_WATCHDOG_POWMAN BIT(23)
#define HAD_WATCHDOG_SWCORE BIT(24)
#define HAD_WATCHDOG_PSM BIT(28)
#define HAD_WATCHDOG_PSM_POWMAN BIT(31) /* not in the register: POWMAN_WDSEL has asked for it */

/* Clock generators, in the order of their registers; and what they and others are made from. */
enum { GPOUT0, GPOUT1, GPOUT2, GPOUT3, CLK_REF, CLK_SYS, CLK_PERI, CLK_HSTX, CLK_USB, CLK_ADC, GENERATORS };
enum { ROSC = GENERATORS, XOSC, LPOSC, PLL_SYS, PLL_USB, GPIN, NO_CLOCK, SOURCES };
/* Whom a tick generator serves */
enum { TICK_PROC0, TICK_PROC1, TICK_TIMER0, TICK_TIMER1, TICK_WATCHDOG, TICK_RISCV, TICKERS };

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

/* The numbers of the coprocessors. DS 3.6.2: 5 is the unit of the state that is not secure, for one who saves
 * its registers. */
enum { PINS_PORT = 0, DOUBLES_PORT = 4, OTHER_DOUBLES_PORT = 5, REDUNDANCY_PORT = 7 };

#include "shared.h"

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
    /* A reset by PSM may spare these. */
    kept_state kept;
    xosc_state xosc;
    rosc_state rosc;

    /* Everything from here on returns to its initial value on a reset. */
    uint64_t due[WAITS];

    clock_state clk;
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
    flash_state flash;
    rom_state rom;

    pads_state io;
    struct {
        uint32_t out[2], oe[2], fifo, locks, bells, softirq;
        uint32_t mtime_ctrl, compare[2];
        counter mtime;
    } sio;
    timer timer[2];
    dog_state dog;
    uart uart[UARTS];
    spi spi[SPIS];
    i2c i2c[I2CS];
    pwm_state pwm;
    adc adc;
    dma_state dma;
    pio_unit pio;
    usb usb;
    doubler doubler[2];
    struct {
        uint64_t salt;   /* its lower 40 bits */
        uint32_t random; /* what has become of the others */
        uint8_t count;
        bool failed;
    } rcp;
};

extern const nh_cortex_chip rp2350_arm;

/* power.c */
static void quiet_current(nh_part *p, const chip *c);

/* flash.c */
static void flash_boots(nh_part *p, chip *c);
static void flash_maintains(nh_part *p, chip *c, uint32_t addr); /* a write to that space of XIP */

/* redundancy.c */
static void redundancy_reset(chip *c);
static bool redundancy_does(nh_part *p, chip *c, uint32_t w);

#endif
