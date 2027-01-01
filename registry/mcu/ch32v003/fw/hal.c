/* hal.c - hal.h for the CH32V003.
 *
 * A wait longer than the core takes to wake up is slept through, and every wait has a limit.
 * RM is the reference manual V1.9, QK the QingKe V2 manual V1.3, DS the datasheet V1.7. */
#include "hal.h"
#include "board.h"
#include "hal_sleep.h"

/* ---------------------------------------------------------------- registers */

#define REG(address) (*(volatile uint32_t *)(address))
#define REG16(address) (*(volatile uint16_t *)(address))

#define RCC_CTLR REG(0x40021000)
#define HSITRIM (31u << 3)
#define PLLON (1u << 24)
#define PLLRDY (1u << 25)
#define RCC_CFGR0 REG(0x40021004)
#define SW_PLL 2u
#define SWS 0xcu
#define SWS_PLL 8u
#define ADCPRE_12 (5u << 13) /* 101 in bits 15 to 13 */
#define RCC_AHBPCENR REG(0x40021014)
#define DMA1EN (1u << 0)
#define RCC_APB2PCENR REG(0x40021018)
#define PORTS (1u << 0 | 1u << 2 | 1u << 4 | 1u << 5) /* AFIO, GPIOA, GPIOC, GPIOD */
#define ADC1EN (1u << 9)
#define TIM1EN (1u << 11)
#define USART1EN (1u << 14)
#define RCC_APB1PCENR REG(0x4002101c)
#define TIM2EN (1u << 0)
#define PWREN (1u << 28)
#define RCC_RSTSCKR REG(0x40021024)
#define LSION (1u << 0)
#define LSIRDY (1u << 1)
#define RMVF (1u << 24)
#define PINRSTF (1u << 26)
#define PORRSTF (1u << 27)
#define SFTRSTF (1u << 28)
#define WATCHDOGS (3u << 29)
#define FLASH_ACTLR REG(0x40022000)
#define AFIO_PCFR1 REG(0x40010004)
#define AFIO_EXTICR REG(0x40010008)

#define EXTI_INTENR REG(0x40010400)
#define EXTI_RTENR REG(0x40010408)
#define EXTI_FTENR REG(0x4001040c)
#define EXTI_INTFR REG(0x40010414)
#define LINE_AWU (1u << 9)

#define PWR_CTLR REG(0x40007000)
#define PDDS (1u << 1)
#define PWR_AWUCSR REG(0x40007008)
#define AWUEN (1u << 1)
#define PWR_AWUWR REG(0x4000700c)
#define PWR_AWUPSC REG(0x40007010)

#define STK_CTLR REG(0xe000f000)
#define STE (1u << 0)
#define STIE (1u << 1)
#define STCLK (1u << 2)
#define STK_SR REG(0xe000f004)
#define STK_CNT REG(0xe000f008)
#define STK_CMP REG(0xe000f010)
#define PFIC_IENR1 REG(0xe000e100)
#define PFIC_IENR2 REG(0xe000e104)
#define PFIC_IPRR1 REG(0xe000e280)
#define IRQ_SYSTICK (1u << 12)
#define IRQ_EXTI (1u << 20)
#define IRQ_AWU (1u << 21)
#define IRQ_ADC (1u << 29)
#define IRQ_USART1 (1u << (32 - 32))
#define PFIC_SCTLR REG(0xe000ed10)
#define SLEEPDEEP (1u << 2)
#define WFITOWFE (1u << 3)
#define SEVONPEND (1u << 4)

typedef struct {
    volatile uint32_t cfglr, reserved, indr, outdr, bshr, bcr;
} gpio;
#define PORT(pin) ((gpio *)(0x40010800 + ((pin) >> 4 << 10)))

#define USART_STATR REG16(0x40013800)
#define PE (1u << 0)
#define FE (1u << 1)
#define ORE (1u << 3)
#define RXNE (1u << 5)
#define TC (1u << 6)
#define TXE (1u << 7)
#define USART_DATAR REG16(0x40013804)
#define USART_BRR REG16(0x40013808)
#define USART_CTLR1 REG16(0x4001380c)
#define RE (1u << 2)
#define TE (1u << 3)
#define RXNEIE (1u << 5)
#define TXEIE (1u << 7)
#define PS (1u << 9)
#define PCE (1u << 10)
#define NINE (1u << 12) /* bits, that of the parity among them */
#define UE (1u << 13)
#define USART_CTLR2 REG16(0x40013810)

#define TIM1 0x40012c00
#define TIM2 0x40000000
#define TIM_CTLR1(tim) REG16((tim) + 0x00)
#define CEN (1u << 0)
#define UDIS (1u << 1)
#define ARPE (1u << 7)
#define TIM_DMAINTENR(tim) REG16((tim) + 0x0c)
#define UDE (1u << 8)
#define TIM_INTFR(tim) REG16((tim) + 0x10)
#define UIF (1u << 0)
#define TIM_SWEVGR(tim) REG16((tim) + 0x14)
#define UG (1u << 0)
#define TIM_CHCTLR1(tim) REG16((tim) + 0x18)
#define TIM_CHCTLR2(tim) REG16((tim) + 0x1c)
#define PWM1_PRELOADED 0x6868 /* for both channels of the register */
#define TIM_CCER(tim) REG16((tim) + 0x20)
#define TIM_PSC(tim) REG16((tim) + 0x28)
#define TIM_ATRLR(tim) REG16((tim) + 0x2c)
#define TIM_CHCVR(tim, i) REG((tim) + 0x34 + 4 * (i))
#define TIM_BDTR(tim) REG16((tim) + 0x44)
#define MOE (1u << 15)

#define DMA_CHANNEL(n) (0x40020008 + 20 * ((n) - 1))
#define DMA_CFGR(channel) REG((channel) + 0x00)
#define DMA_EN (1u << 0)
#define FROM_MEMORY (1u << 4)
#define CIRC (1u << 5)
#define MINC (1u << 7)
#define BYTES_TO_HALF_WORDS (0u << 10 | 1u << 8) /* MSIZE and PSIZE */
#define VERY_HIGH (3u << 12)
#define DMA_CNTR(channel) REG((channel) + 0x04)
#define DMA_PADDR(channel) REG((channel) + 0x08)
#define DMA_MADDR(channel) REG((channel) + 0x0c)

#define ADC_STATR REG(0x40012400)
#define EOC (1u << 1)
#define ADC_CTLR1 REG(0x40012404)
#define EOCIE (1u << 5)
#define CALVOL (1u << 25) /* calibrates at half the supply; 0 would be invalid, RM 9.3.2 */
#define ADC_CTLR2 REG(0x40012408)
#define ADON (1u << 0)
#define CAL (1u << 2)
#define RSTCAL (1u << 3)
#define BY_SOFTWARE (7u << 17 | 1u << 20) /* EXTSEL and EXTTRIG */
#define SWSTART (1u << 22)
#define ADC_SAMPTR2 REG(0x40012410)
#define ADC_RSQR3 REG(0x40012434)
#define ADC_RDATAR REG(0x4001244c)

#define IWDG_CTLR REG(0x40003000)
#define IWDG_PSCR REG(0x40003004)
#define IWDG_RLDR REG(0x40003008)
#define IWDG_STATR REG(0x4000300c)

/* --------------------------------------------------------------------- time */

/* SysTick counts the cycles of the core and never stops; its compare value moves on by a
 * millisecond at a time. */
#define HERTZ 48000000
#define PER_US (HERTZ / 1000000)
#define PER_MS (HERTZ / 1000)

/* So many cycles last at least n ns, also when the oscillator is 2.2 % fast (DS table 3-11). */
#define AT_LEAST_NS(n) (((n) * (HERTZ / 1000000 * 1022ll) + 999999) / 1000000)

/* What hal_millis() says at the start. `nihilo sim --wrap` begins shortly before the count is full, which takes 49 days
 * otherwise. */
#ifndef HAL_BEGINS_MS
#define HAL_BEGINS_MS 0u
#endif
static uint32_t milliseconds = HAL_BEGINS_MS;

/* Without the fence.i an interrupt may still be taken behind the mask, RM 6.5.2. */
static uint32_t irq_off(void) {
    uint32_t old;
    __asm__ volatile(".option push\n.option arch, +zifencei\ncsrrci %0, mstatus, 8\nfence.i\n.option pop"
                     : "=r"(old)
                     :
                     : "memory");
    return old & 8;
}

static void irq_restore(uint32_t old) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(old) : "memory");
}

/* Counts the milliseconds that are over; interrupts are off. It catches up if they have
 * been off for longer, up to 44 s, in which the counter gets halfway around. */
static void count_time(void) {
    while ((int32_t)(STK_CNT - STK_CMP) >= 0) {
        STK_CMP += PER_MS;
        milliseconds++;
    }
}

__attribute__((interrupt)) void SysTick_Handler(void) {
    STK_SR = 0;
    count_time();
}

uint32_t hal_millis(void) {
    uint32_t old = irq_off();
    count_time();
    uint32_t now = milliseconds;
    irq_restore(old);
    return now;
}

uint32_t hal_micros(void) {
    uint32_t old = irq_off();
    count_time();
    uint32_t now = milliseconds, cycles = STK_CNT - (STK_CMP - PER_MS);
    irq_restore(old);
    return now * 1000 + cycles / PER_US;
}

void hal_delay_us(uint32_t us) {
    const uint32_t most = 1u << 24; /* us that the counter can tell apart */
    for (uint32_t start = STK_CNT, part; us; us -= part, start += part * PER_US) {
        part = us < most ? us : most;
        while (STK_CNT - start < part * PER_US) {
        }
    }
}

/* Waits for bits that change sooner than the core could fall asleep and wake up. False if
 * they have not after a millisecond. */
static bool turns(volatile uint32_t *reg, uint32_t mask, uint32_t value) {
    for (uint32_t start = STK_CNT; (*reg & mask) != value;)
        if (STK_CNT - start > PER_MS)
            return false;
    return true;
}

/* It runs in RAM, because the flash needs time after the core has woken up. WCH's own
 * __WFE() waits for these 19 passes at 48 MHz. */
__attribute__((section(".ramcode"), noinline)) static void sleep(void) {
    uint32_t passes = 19;
    __asm__ volatile("wfi\n"
                     "1: addi %0, %0, -1\n"
                     "bnez %0, 1b"
                     : "+r"(passes));
}

static bool stays_awake; /* for a fast serial port */

/* QK 5.2: with SEVONPEND a pending interrupt wakes the core although interrupts are off,
 * and one that came before `wfi`, even before this call, is remembered. So nothing gets
 * lost between a look at a flag and falling asleep. */
void hal_idle(void) {
    if (stays_awake)
        return;
    uint32_t old = irq_off();
    PFIC_SCTLR = SEVONPEND | WFITOWFE;
    sleep();
    /* Served here, so that time goes on where interrupts are off. Only a new request
     * ends the next sleep, therefore none may be left; one may come in between. */
    while (STK_SR) {
        STK_SR = 0;
        PFIC_IPRR1 = IRQ_SYSTICK;
    }
    count_time();
    irq_restore(old);
}

/* At least ms, and up to one more. */
void hal_sleep_ms(uint32_t ms) {
    uint32_t start = hal_millis();
    while (hal_millis() - start <= ms)
        hal_idle();
}

/* Sleeps until any interrupt. False when 20 ms have passed since `start`: no wait takes
 * longer than a byte at 733 Bd, 14 ms. */
static bool patient(uint32_t start) {
    hal_idle();
    return hal_millis() - start <= 20;
}

/* --------------------------------------------------------------------- pins */

#define DEBUG_PIN 0x31 /* PD1 */

/* CNF and MODE, RM 7.3.1.1; outputs with edges for 10 MHz */
enum {
    ANALOG = 0x0,
    PUSH_PULL = 0x1,
    FLOATING = 0x4,
    OPEN_DRAIN = 0x5,
    PULLED = 0x8,
    PERIPHERAL = 0x9,
};

static void configure(hal_pin pin, uint32_t mode) {
    uint32_t shift = (pin & 7) * 4;
    PORT(pin)->cfglr = (PORT(pin)->cfglr & ~(15u << shift)) | mode << shift;
}

void hal_pin_write(hal_pin pin, bool high) {
    PORT(pin)->bshr = (high ? 1u : 1u << 16) << (pin & 7);
}

bool hal_pin_read(hal_pin pin) {
    return PORT(pin)->indr >> (pin & 7) & 1;
}

/* An output starts with the level written last, which may be before it became one. */
void hal_pin_mode(hal_pin pin, hal_mode mode) {
    static const uint8_t modes[] = {
        [HAL_IN] = FLOATING,   [HAL_IN_PULLUP] = PULLED,          [HAL_IN_PULLDOWN] = PULLED,
        [HAL_OUT] = PUSH_PULL, [HAL_OUT_OPEN_DRAIN] = OPEN_DRAIN, [HAL_ANALOG] = ANALOG,
    };
    if (modes[mode] == PULLED) {
        configure(pin, FLOATING); /* what was an output must not drive the new level */
        hal_pin_write(pin, mode == HAL_IN_PULLUP);
    }
    configure(pin, modes[mode]);
}

/* -------------------------------------------------------------------- start */

#ifndef BOARD_REMAP_TIM1
#define BOARD_REMAP_TIM1 0
#endif
#ifndef BOARD_REMAP_TIM2
#define BOARD_REMAP_TIM2 0
#endif
#ifndef BOARD_REMAP_USART1
#define BOARD_REMAP_USART1 0
#endif
/* RM 7.3.2.1; the two bits for the serial port are not next to each other. */
#define REMAP                                                                                                          \
    (BOARD_REMAP_TIM1 << 6 | BOARD_REMAP_TIM2 << 8 | (BOARD_REMAP_USART1 & 1) << 2 | (BOARD_REMAP_USART1 >> 1) << 21)

static hal_reset_cause reset_cause;

hal_reset_cause hal_reset_reason(void) {
    return reset_cause;
}

/* The flags add up until they are cleared here. Power-on goes first, since the boot loader
 * of the factory may have ended with a software reset after it. */
static hal_reset_cause find_cause(void) {
    uint32_t flags = RCC_RSTSCKR;
    RCC_RSTSCKR = RMVF;
    if (flags & PORRSTF)
        return HAL_RESET_POWER;
    if (flags & WATCHDOGS)
        return HAL_RESET_WATCHDOG;
    if (flags & SFTRSTF)
        return HAL_RESET_SOFTWARE;
    /* None at all: a program that calls hal_init() once more has not started again. */
    return flags & PINRSTF ? HAL_RESET_PIN : reset_cause;
}

/* 48 MHz: twice the internal oscillator. */
static void start_clock(void) {
    FLASH_ACTLR = 1; /* one wait state, RM 16.3.1 */
    uint8_t trim = *(const volatile uint8_t *)0x1ffff7d4;
    if (trim != 0xff) /* what WCH measured for use with the PLL, see its SystemInit() */
        RCC_CTLR = (RCC_CTLR & ~HSITRIM) | (trim & 31u) << 3;
    RCC_CFGR0 = ADCPRE_12;
    RCC_CTLR |= PLLON;
    if (!turns(&RCC_CTLR, PLLRDY, PLLRDY))
        __builtin_trap(); /* startup.c tries again */
    RCC_CFGR0 = ADCPRE_12 | SW_PLL;
    if (!turns(&RCC_CFGR0, SWS, SWS_PLL))
        __builtin_trap();
}

void hal_init(void) {
    reset_cause = find_cause();
    STK_CTLR = STE | STCLK;
    start_clock();
    RCC_APB2PCENR = PORTS;
    AFIO_PCFR1 = REMAP;
    hal_pin_mode(DEBUG_PIN, HAL_IN_PULLUP); /* it must not float */
    STK_CNT = 0;
    STK_CMP = PER_MS;
    STK_SR = 0;
    STK_CTLR = STE | STCLK | STIE;
    PFIC_IENR1 = IRQ_SYSTICK | IRQ_ADC;
    PFIC_IENR2 = IRQ_USART1;
    irq_restore(8);
}

/* --------------------------------------------------------------- deep sleep */

/* Standby, RM 2.3.3. The only clock left is the slow oscillator, 100 to 150 kHz (DS table 3-12), so its rate is
 * measured. It ends a sleep through AWU, whose counter cannot be read. */
#define MEASURED 64u /* ticks */
static struct {
    uint32_t hertz; /* of the slow oscillator, 0 before it was measured */
    uint32_t used;  /* ticks slept since */
    uint32_t rest;  /* ticks slept that do not make a millisecond yet */
    uint32_t pins;  /* that end a sleep, by their lines */
} slow;

/* Only a new request ends a sleep, so none is left behind (see hal_idle()). */
static void lines_forget(uint32_t lines) {
    EXTI_INTFR = lines;
    PFIC_IPRR1 = IRQ_EXTI | IRQ_AWU;
}

/* RM 2.4.4 and 2.4.5: it runs out after window * divider ticks, again and again. */
static void slow_start(uint32_t code, uint32_t window) {
    PWR_AWUCSR = 0;
    PWR_AWUPSC = code;
    PWR_AWUWR = window - 1;
    lines_forget(LINE_AWU);
    PWR_AWUCSR = AWUEN;
}

/* From one end to the next, twice half a millisecond */
static bool slow_measure(void) {
    uint32_t at[2];
    slow_start(0, MEASURED);
    for (int i = 0; i < 2; i++) {
        if (!turns(&EXTI_INTFR, LINE_AWU, LINE_AWU))
            return false;
        at[i] = STK_CNT;
        lines_forget(LINE_AWU);
    }
    slow.hertz = MEASURED * HERTZ / (at[1] - at[0]);
    slow.used = 0;
    return true;
}

/* A window has 6 bits. The first piece of a sleep takes at least 32 / 33 of it, and the next, which is rounded up,
 * the rest. Returns the ticks, and 0 if a pin has ended them. */
static uint32_t slow_wait(uint32_t ticks, bool up) {
    uint32_t code = 0, divider = 1;
    while (ticks > 64 * divider && code < 15) {
        code++;
        divider = code == 15 ? 61440 : code == 14 ? 10240 : 1u << (code - 1);
    }
    uint32_t window = (ticks + (up ? divider - 1 : 0)) / divider;
    if (window > 64)
        window = 64;
    slow_start(code, window);
    while (!(EXTI_INTFR & (LINE_AWU | slow.pins))) {
        PFIC_SCTLR = SEVONPEND | WFITOWFE | SLEEPDEEP;
        sleep();
    }
    return EXTI_INTFR & LINE_AWU ? window * divider : 0;
}

/* Ticks to whole milliseconds; what is left counts the next time. */
static uint32_t slow_count(uint32_t ticks, uint32_t *rest) {
    uint32_t rate = slow.hertz, all = *rest + ticks, part = all % rate, ms = part * 1000 / rate;
    slow.used += ticks;
    *rest = part - (ms * rate + 999) / 1000;
    return all / rate * 1000 + ms;
}

uint32_t hal_sleep_deep(uint32_t ms) {
    if (!ms)
        return 0;
    if (RCC_APB2PCENR & USART1EN)
        while (!(USART_STATR & TC)) {
        }
    RCC_APB1PCENR |= PWREN;
    RCC_RSTSCKR |= LSION;
    PWR_CTLR |= PDDS;
    EXTI_RTENR |= LINE_AWU;
    EXTI_INTENR |= LINE_AWU;
    uint32_t old = irq_off(), slept = 0, rest = 0;
    count_time();
    /* The rate follows the temperature, but to measure it costs as much as half a second of sleep. */
    if (!turns(&RCC_RSTSCKR, LSIRDY, LSIRDY) || ((!slow.hertz || slow.used > 60 * slow.hertz) && !slow_measure()))
        __builtin_trap(); /* startup.c tries again */
    for (bool on = true; on && slept < ms;) {
        uint32_t piece = ms - slept < 20000 ? ms - slept : 20000; /* 32 bits hold no more */
        uint32_t need = piece / 1000 * slow.hertz + piece % 1000 * slow.hertz / 1000 + 1, gone = 0;
        while (on && gone < need) {
            uint32_t ticks = slow_wait(need - gone, gone);
            gone += ticks;
            on = ticks;
        }
        slept += slow_count(gone, &rest);
    }
    /* What earlier sleeps have left must not make this one shorter, so it joins in here. */
    slow.used -= slow.rest;
    slept += slow_count(slow.rest, &rest);
    slow.rest = rest;
    PWR_AWUCSR = 0;
    EXTI_INTENR &= ~LINE_AWU;
    lines_forget(LINE_AWU | slow.pins);
    start_clock();
    milliseconds += slept;
    irq_restore(old);
    return slept;
}

int hal_pin_wakes(hal_pin pin, bool on) {
    uint32_t line = pin & 7, bit = 1u << line;
    bool same = (AFIO_EXTICR >> 2 * line & 3) == pin >> 4;
    if (!on) {
        if (same) {
            EXTI_INTENR &= ~bit;
            slow.pins &= ~bit;
        }
        return HAL_OK;
    }
    if ((slow.pins & bit) && !same)
        return HAL_ERANGE;
    AFIO_EXTICR = (AFIO_EXTICR & ~(3u << 2 * line)) | (uint32_t)(pin >> 4) << 2 * line;
    EXTI_RTENR |= bit;
    EXTI_FTENR |= bit;
    EXTI_INTENR |= bit;
    slow.pins |= bit;
    lines_forget(bit);
    return HAL_OK;
}

/* ---------------------------------------------------------------------- I2C */

/* The lines are driven by software. The controller of this chip has no setting for how
 * long SDA stays after SCL has fallen, but the display needs 300 ns; and a sequence that
 * looks at the bus at every step has no state that can get stuck. Half a clock is far
 * shorter than waking up, so the core stays with a transfer. Interrupts only stretch the
 * clock.
 *
 * SDA moves SDA_HOLD after SCL has fallen. `low` is the time from there to the rise of SCL,
 * `high` the time for which SCL has then been seen up; both in cycles. */
static struct {
    uint32_t low, high;
} i2c;
#define SDA_HOLD AT_LEAST_NS(400) /* SCL itself takes time to fall */
#define AROUND 40                 /* cycles that a clock takes in addition to its phases, or more */
#define STRETCH_MS 5

static inline void pause(uint32_t since, uint32_t cycles) {
    while (STK_CNT - since < cycles) {
    }
}

/* Waits until SCL is up, which a target may delay. */
static int scl_rises(hal_i2c bus) {
    for (uint32_t since = STK_CNT; !hal_pin_read(bus.scl);) {
        uint32_t waited = STK_CNT - since;
        if (waited > STRETCH_MS * PER_MS)
            return HAL_ETIMEOUT;
        if (waited > 50 * PER_US)
            hal_idle();
    }
    return HAL_OK;
}

/* Nine clocks, from SCL low to SCL low: sends the lowest nine bits of `word` and returns what
 * was on SDA. */
static int i2c_shift(hal_i2c bus, uint32_t word) {
    gpio *const clock = PORT(bus.scl), *const data = PORT(bus.sda);
    const uint32_t scl = 1u << (bus.scl & 7), sda = 1u << (bus.sda & 7);
    const uint32_t low = i2c.low, high = i2c.high;
    uint32_t fell = STK_CNT;
    word |= 1u << 22; /* nine shifts take this mark to the top */
    do {
        uint32_t level = word & 0x100 ? sda : sda << 16;
        __asm__ volatile("" : "+r"(level)); /* worked out before the pause, not after it */
        pause(fell, SDA_HOLD);
        data->bshr = level;
        pause(STK_CNT, low);
        clock->bshr = scl;
        for (uint32_t since = STK_CNT; !(clock->indr & scl);)
            if (__builtin_expect(STK_CNT - since > 2 * PER_US, 0) && scl_rises(bus))
                return HAL_ETIMEOUT;
        pause(STK_CNT, high);
        uint32_t seen = data->indr;
        clock->bcr = scl;
        fell = STK_CNT;
        word = word << 1 | ((seen & sda) != 0);
    } while (!(word >> 31));
    return word & 0x1ff;
}

static int i2c_put(hal_i2c bus, uint8_t byte) {
    int seen = i2c_shift(bus, byte << 1 | 1);
    if (seen >= 0 && seen >> 1 != byte)
        return HAL_EBUS;
    return seen < 0 ? seen : seen & 1 ? HAL_ENACK : HAL_OK;
}

static int i2c_get(hal_i2c bus, bool last) {
    int seen = i2c_shift(bus, 0x1fe | last);
    if (seen >= 0 && (seen & 1) != last)
        return HAL_EBUS;
    return seen < 0 ? seen : seen >> 1;
}

/* A target in the middle of a byte may hold SDA low against the STOP. It lets go for an
 * acknowledge, at the latest at the ninth clock, and then the STOP gets through. */
static int i2c_stop(hal_i2c bus) {
    for (int clock = 0; clock < 9; clock++) {
        hal_pin_write(bus.scl, false);
        pause(STK_CNT, SDA_HOLD);
        hal_pin_write(bus.sda, false);
        pause(STK_CNT, i2c.low);
        hal_pin_write(bus.scl, true);
        int e = scl_rises(bus);
        pause(STK_CNT, i2c.high);
        hal_pin_write(bus.sda, true);
        if (e)
            return e;
        pause(STK_CNT, SDA_HOLD + i2c.low); /* free for a whole low phase before the next START */
        if (hal_pin_read(bus.sda))
            return HAL_OK;
    }
    return HAL_EBUS;
}

/* START and the address. Somebody may still hold a line, for example because the last
 * transfer ended with a reset of this chip. */
static int i2c_start(hal_i2c bus, uint32_t address) {
    int e = scl_rises(bus);
    if (!e && !hal_pin_read(bus.sda))
        e = i2c_stop(bus);
    if (e)
        return e;
    pause(STK_CNT, SDA_HOLD + i2c.low);
    hal_pin_write(bus.sda, false);
    pause(STK_CNT, i2c.high);
    hal_pin_write(bus.scl, false);
    return i2c_put(bus, address);
}

/* What went wrong first counts, but a clock that is stuck explains everything else. */
static int i2c_end(hal_i2c bus, int e) {
    int stopped = e == HAL_ETIMEOUT ? e : i2c_stop(bus);
    hal_pin_write(bus.sda, true); /* in every case nothing is held any more */
    hal_pin_write(bus.scl, true);
    return e && stopped != HAL_ETIMEOUT ? e : stopped;
}

void hal_i2c_init(hal_i2c bus, uint32_t hertz) {
    hertz = hertz > 400000 ? 400000 : hertz < 1000 ? 1000 : hertz;
    /* UM10204 table 10 wants SCL low for 1.3 us at least, or for 4.7 up to 100 kHz, where half
     * a period is more. It wants SCL high for 0.6 or 4 us, counted from 70 % of the supply. A
     * wire that rises as slowly as allowed gets there up to 0.34 or 1.14 us after the pin has
     * seen it high. The program itself takes 0.2 us or more. */
    uint32_t period = (uint32_t)AT_LEAST_NS(1000000000) / hertz + 1;
    uint32_t low = period / 2;
    uint32_t high = hertz > 100000 ? AT_LEAST_NS(600 + 340 - 200) : AT_LEAST_NS(4000 + 1140 - 200);
    if (low < AT_LEAST_NS(1300))
        low = AT_LEAST_NS(1300);
    if (high < period - low - AROUND)
        high = period - low - AROUND;
    i2c.low = low - SDA_HOLD;
    i2c.high = high;
    hal_pin_write(bus.sda, true);
    hal_pin_write(bus.scl, true);
    configure(bus.sda, OPEN_DRAIN);
    configure(bus.scl, OPEN_DRAIN);
}

int hal_i2c_write(hal_i2c bus, uint8_t address, const uint8_t *data, size_t n) {
    int e = i2c_start(bus, address << 1);
    while (!e && n--)
        e = i2c_put(bus, *data++);
    return i2c_end(bus, e);
}

int hal_i2c_read(hal_i2c bus, uint8_t address, uint8_t *data, size_t n) {
    int e = i2c_start(bus, address << 1 | 1);
    while (!e && n--) {
        int byte = i2c_get(bus, n == 0);
        if (byte < 0)
            e = byte;
        else
            *data++ = (uint8_t)byte;
    }
    return i2c_end(bus, e);
}

int hal_i2c_write_read(hal_i2c bus, uint8_t address, const uint8_t *out, size_t n, uint8_t *in, size_t m) {
    int e = i2c_start(bus, address << 1);
    while (!e && n--)
        e = i2c_put(bus, *out++);
    if (e)
        return i2c_end(bus, e);
    /* Another START needs both lines up. This chip has let go of SDA for the last acknowledge,
     * and hal_i2c_read() waits for SCL. */
    pause(STK_CNT, SDA_HOLD + i2c.low);
    if (!hal_pin_read(bus.sda))
        return i2c_end(bus, HAL_EBUS);
    hal_pin_write(bus.scl, true);
    return hal_i2c_read(bus, address, in, m);
}

/* ------------------------------------------------------------- serial port */

static volatile struct {
    uint8_t head, tail; /* where the next byte comes in, and where it leaves */
    uint8_t bytes[HAL_UART_BUFFER];
    uint32_t damaged;
} received;
_Static_assert(HAL_UART_BUFFER <= 256 && !(HAL_UART_BUFFER & (HAL_UART_BUFFER - 1)), "a power of two");

__attribute__((interrupt)) void USART1_IRQHandler(void) {
    uint32_t status = USART_STATR;
    if (status & (RXNE | ORE)) {
        uint8_t byte = (uint8_t)USART_DATAR; /* which also clears the flags of errors */
        uint8_t next = (received.head + 1) % HAL_UART_BUFFER;
        if (status & (PE | FE)) {
            received.damaged++;
        } else if ((status & RXNE) && next != received.tail) {
            received.bytes[received.head] = byte;
            received.head = next;
        }
    }
    if (status & TXE)
        USART_CTLR1 &= ~TXEIE;
}

int hal_uart_get(hal_uart port) {
    (void)port;
    if (received.tail == received.head)
        return -1;
    uint8_t byte = received.bytes[received.tail];
    received.tail = (received.tail + 1) % HAL_UART_BUFFER;
    return byte;
}

/* Does not sleep: only the next beat of the clock would end that, up to 1 ms late. */
static void sent(void) {
    for (uint32_t start = hal_millis(); !(USART_STATR & TC);)
        if (hal_millis() - start > 40) /* two characters of 12 bits at 733 Bd */
            break;
}

static bool is_open(void) {
    return (RCC_APB2PCENR & USART1EN) && (USART_CTLR1 & UE);
}

void hal_uart_init(hal_uart port, uint32_t baud) {
    uint32_t divider = (HERTZ + baud / 2) / baud;
    RCC_APB2PCENR |= USART1EN;
    sent(); /* at the rate before */
    USART_CTLR1 = 0;
    USART_CTLR2 = 0;
    received.damaged = 0;
    USART_BRR = divider > 0xffff ? 0xffff : divider < 16 ? 16 : divider;
    USART_CTLR1 = UE | TE | RE | RXNEIE;
    stays_awake = baud > 115200;
    /* The transmitter is on before the pin follows it, so the line does not go low. */
    configure(port.tx, PERIPHERAL);
    hal_pin_mode(port.rx, HAL_IN_PULLUP);
}

int hal_uart_format(hal_uart port, char parity, int stop_bits) {
    if ((parity != 'N' && parity != 'E' && parity != 'O') || stop_bits < 1 || stop_bits > 2 || !is_open())
        return HAL_ERANGE;
    sent();
    hal_pin_mode(port.tx, HAL_IN_PULLUP);
    USART_CTLR1 = 0;
    USART_CTLR2 = (uint16_t)((stop_bits - 1) << 13);
    USART_CTLR1 = (uint16_t)(UE | TE | RE | RXNEIE | (parity == 'N' ? 0 : NINE | PCE) | (parity == 'O' ? PS : 0));
    configure(port.tx, PERIPHERAL);
    return HAL_OK;
}

uint32_t hal_uart_damaged(hal_uart port) {
    (void)port;
    return received.damaged;
}

void hal_uart_stop(hal_uart port) {
    bool was_on = is_open();
    if (was_on)
        sent();
    hal_pin_mode(port.tx, HAL_IN_PULLDOWN);
    hal_pin_mode(port.rx, HAL_IN_PULLDOWN);
    if (!was_on)
        return;
    USART_CTLR1 = 0;
    stays_awake = false;
}

void hal_uart_write(hal_uart port, const void *data, size_t n) {
    (void)port;
    if (!is_open())
        return;
    for (const uint8_t *byte = data; n; n--) {
        for (uint32_t start = hal_millis(); !(USART_STATR & TXE);) {
            USART_CTLR1 |= TXEIE;
            if (!patient(start))
                return;
        }
        USART_DATAR = *byte++;
    }
}

void hal_uart_puts(hal_uart port, const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    hal_uart_write(port, text, n);
}

/* ---------------------------------------------------------------------- PWM */

static uint16_t duties[2][4]; /* of all channels, in 1/1000 */

/* All channels in PWM mode 1, which is active below the compare value: at 0 never. */
static void start_timer(uint32_t tim) {
    if (tim == TIM1) {
        RCC_APB2PCENR |= TIM1EN;
        TIM_BDTR(tim) = MOE;
    } else {
        RCC_APB1PCENR |= TIM2EN;
    }
    TIM_CHCTLR1(tim) = PWM1_PRELOADED;
    TIM_CHCTLR2(tim) = PWM1_PRELOADED;
}

static bool is_started(uint32_t tim) {
    return tim == TIM1 ? RCC_APB2PCENR & TIM1EN : RCC_APB1PCENR & TIM2EN;
}

/* CCxE or CCxNE. A complementary output alone is not inverted, RM figure 10-3. */
#define OUTPUT_ON(out) (1u << (4 * (out).channel - ((out).complementary ? 2 : 4)))

static void set_period(uint32_t tim, uint32_t hertz) {
    uint32_t cycles = (HERTZ + hertz / 2) / hertz;
    if (cycles < 2)
        cycles = 2;
    uint32_t prescaler = cycles >> 16;
    TIM_PSC(tim) = prescaler;
    TIM_ATRLR(tim) = cycles / (prescaler + 1) - 1; /* at most 65534, so that a compare value above it exists */
}

void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t duty_permille) {
    uint32_t tim = out.timer == HAL_TIM1 ? TIM1 : TIM2;
    uint16_t *duty = duties[out.timer];
    bool starts = !is_started(tim);
    if (starts)
        start_timer(tim);
    duty[out.channel - 1] = !hertz ? 0 : duty_permille > 1000 ? 1000 : (uint16_t)duty_permille;
    /* The timer takes over all values together at the end of a period; UDIS holds that off
     * until they are complete. */
    TIM_CTLR1(tim) = ARPE | CEN | UDIS;
    if (hertz)
        set_period(tim, hertz);
    uint32_t steps = TIM_ATRLR(tim) + 1u;
    for (int i = 0; i < 4; i++)
        TIM_CHCVR(tim, i) = (duty[i] * steps + 500) / 1000;
    TIM_CTLR1(tim) = ARPE | CEN;
    TIM_CCER(tim) |= OUTPUT_ON(out);
    configure(out.pin, PERIPHERAL);
    if (starts)
        TIM_SWEVGR(tim) = UG; /* there is no running period to wait for */
}

/* ------------------------------------------------------------------- pulses */

/* The DMA gives a timer in PWM mode a new compare value in every period, as in WCH's example
 * TIM_DMA. When a period ends the timer takes over the length of the next pulse and asks for
 * the one after it, so there is a whole period to fetch that. The lengths come from a ring
 * that the core fills up while it is sent. If the core is late old lengths are sent again; it
 * can tell by the time. */
#define RING 64

/* Everything about one call. Lengths are in steps of the timer. */
typedef struct {
    uint8_t (*next)(void *state);
    void *state;
    uint32_t at;  /* the number of the length that goes into the ring next */
    uint32_t end; /* and of the first after the data */
    uint32_t tim, dma;
    uint32_t eight; /* cycles for the pulses of a byte */
    uint32_t due;   /* when the DMA may come to where the next byte goes */
    uint16_t values[6];
    uint32_t zeros, differ; /* four times the length of a zero, and where a one is different */
    volatile uint32_t ring[RING / 4];
} train;

/* The number of cycles nearest to a time, 2 * n / 125. That is where (2 * n + 3 * q) / 128
 * comes to rest from above, after a few passes; the division of builtins.c takes 32. */
__attribute__((noinline)) static uint32_t cycles_in(uint32_t ns) {
    _Static_assert(HERTZ == 48000000, "6 cycles in 125 ns");
    uint32_t n = 3 * ns + 31, q = n >> 5, last;
    do {
        last = q;
        q = (2 * n + 3 * q) >> 7;
    } while (q != last);
    return q;
}

/* The same in steps of 2^shift cycles. */
static uint32_t steps_in(uint32_t cycles, uint32_t shift) {
    return (cycles + (1u << shift >> 1)) >> shift;
}

static uint32_t four_times(uint32_t byte) {
    byte |= byte << 8;
    return byte | byte << 16;
}

/* Whether there can be such a pulse: nothing, or at least half a cycle. */
static bool can_be(uint32_t ns, uint32_t period_ns) {
    return !ns || (ns > 10 && ns <= period_ns);
}

/* Finds the steps, for times in ns. Not inlined: what it needs for that must not stay on the
 * stack. */
__attribute__((noinline)) static bool plan(train *t, uint32_t zero, uint32_t one, uint32_t period) {
    if (period < 800 || period > 100000000 || !can_be(zero, period) || !can_be(one, period))
        return false;
    zero = cycles_in(zero);
    one = cycles_in(one);
    period = cycles_in(period);
    uint32_t shift = 0;
    while (steps_in(zero, shift) > 255 || steps_in(one, shift) > 255 || steps_in(period, shift) > 65536)
        shift++;
    if ((zero && !steps_in(zero, shift)) || (one && !steps_in(one, shift)))
        return false;
    zero = steps_in(zero, shift);
    one = steps_in(one, shift);
    period = steps_in(period, shift);
    t->zeros = four_times(zero);
    t->differ = four_times(zero ^ one);
    t->eight = period << shift << 3;
    t->values[0] = (uint16_t)((1u << shift) - 1);
    t->values[1] = (uint16_t)(period - 1);
    t->values[2] = t->values[3] = t->values[4] = t->values[5] = 0;
    return true;
}

/* Prescaler, period and the four compare values of a timer change places with these. The
 * timer goes by them after the running period, whose end sets UIF. */
static void change(uint32_t tim, uint16_t values[6]) {
    static const uint8_t registers[] = {0x28, 0x2c, 0x34, 0x38, 0x3c, 0x40};
    TIM_CTLR1(tim) |= UDIS;
    TIM_INTFR(tim) = 0; /* now, or a period that ends right after this would not be noticed */
    for (int i = 0; i < 6; i++) {
        volatile uint16_t *reg = &REG16(tim + registers[i]);
        uint16_t old = *reg;
        *reg = values[i];
        values[i] = old;
    }
    if (!(TIM_CTLR1(tim) & CEN)) { /* there is none */
        TIM_CTLR1(tim) = ARPE | CEN;
        TIM_SWEVGR(tim) = UG;
    }
    TIM_CTLR1(tim) = ARPE | CEN;
}

/* Waits until a period has ended since UIF was cleared; it is a second long at the most.
 * Outputs may be resting for that, so the core does not sleep where a millisecond counts. */
static void period_ends(uint32_t tim) {
    for (uint32_t start = STK_CNT; !(TIM_INTFR(tim) & UIF);) {
        uint32_t waited = STK_CNT - start;
        if (waited > HERTZ + HERTZ / 8)
            break;
        if (waited > 2 * PER_MS)
            hal_idle();
    }
}

/* The lengths for the lowest four bits, the highest of them in the first byte. */
static uint32_t lengths(const train *t, uint32_t bits) {
    uint32_t ones = (bits >> 3 | bits << 6 | bits << 15 | bits << 24) & 0x01010101;
    return t->zeros ^ (((ones << 8) - ones) & t->differ);
}

/* Puts the next bytes into the ring, and periods without a pulse if there are none left.
 * Returns false if the DMA may have come first. */
static bool fill(train *t, uint32_t bytes) {
    for (; bytes; bytes--) {
        volatile uint32_t *to = t->ring + t->at / 4 % (RING / 4);
        uint32_t first = 0, second = 0;
        if (t->at < t->end) {
            uint32_t byte = t->next(t->state);
            first = lengths(t, byte >> 4);
            second = lengths(t, byte);
        }
        to[0] = first;
        to[1] = second;
        t->at += 8;
        if ((int32_t)(STK_CNT - t->due) >= 0)
            return false;
        t->due += t->eight;
    }
    return true;
}

/* How many lengths the DMA has fetched from number `at` on, one round later included. */
static uint32_t fetched(const train *t, uint32_t at) {
    return (RING - DMA_CNTR(t->dma) - at) % RING;
}

/* Lets the DMA get on. Returns false if it must have done so by now. */
static bool wait(const train *t) {
    int32_t left = (int32_t)(t->due - STK_CNT);
    if (left > 2 * PER_MS) /* it sleeps for a millisecond at a time */
        hal_idle();
    return left > 0;
}

/* Sends what is in the ring and all the rest, and a ring full of nothing after it. */
static int send(train *t) {
    bool in_time = true;
    uint32_t old = irq_off(); /* or it might start long after the time has been taken */
    /* A period less than the ring is long: it is not documented whether the DMA fetches the
     * first length at the end of the running period, or at once because UIF is set. */
    t->due = STK_CNT + RING / 8 * t->eight - t->eight / 8;
    TIM_DMAINTENR(t->tim) = UDE;
    irq_restore(old);
    while (in_time && t->at < t->end + RING) {
        uint32_t bytes = fetched(t, t->at) / 8;
        in_time = bytes ? fill(t, bytes) : wait(t);
    }
    /* From when a length is fetched until its period is over two others are fetched. */
    while (fetched(t, t->end) < 2 && wait(t)) {
    }
    TIM_DMAINTENR(t->tim) = 0;
    TIM_INTFR(t->tim) = 0;
    period_ends(t->tim); /* by then the DMA has answered the last request */
    return in_time ? HAL_OK : HAL_ELATE;
}

int hal_pulses_from(hal_pwm out, uint8_t (*next)(void *state), void *state, size_t n, uint32_t zero_ns, uint32_t one_ns,
                    uint32_t period_ns) {
    train t;
    if (n >> 28 || !plan(&t, zero_ns, one_ns, period_ns))
        return HAL_ERANGE;
    t.next = next, t.state = state, t.at = 0, t.end = 8 * n;
    t.tim = out.timer == HAL_TIM1 ? TIM1 : TIM2;
    t.dma = out.timer == HAL_TIM1 ? DMA_CHANNEL(5) : DMA_CHANNEL(2); /* RM table 8-2 */
    if (!is_started(t.tim))
        start_timer(t.tim);
    TIM_CCER(t.tim) |= OUTPUT_ON(out);
    configure(out.pin, PERIPHERAL);
    if (!n)
        return HAL_OK;
    t.due = STK_CNT + HERTZ; /* nobody fetches anything yet, but next() should not take for ever */
    if (!fill(&t, RING / 8))
        return HAL_ELATE;
    uint32_t clocks = RCC_AHBPCENR;
    RCC_AHBPCENR = clocks | DMA1EN;
    DMA_CNTR(t.dma) = RING;
    DMA_PADDR(t.dma) = (uint32_t)&TIM_CHCVR(t.tim, out.channel - 1);
    DMA_MADDR(t.dma) = (uint32_t)t.ring;
    DMA_CFGR(t.dma) = DMA_EN | FROM_MEMORY | CIRC | MINC | BYTES_TO_HALF_WORDS | VERY_HIGH;
    change(t.tim, t.values);
    period_ends(t.tim);
    int e = send(&t);
    DMA_CFGR(t.dma) = 0;
    RCC_AHBPCENR = clocks;
    /* If no output is on nobody needs the old period, and the next call would wait for its end. */
    if (!(t.values[2] | t.values[3] | t.values[4] | t.values[5]))
        t.values[0] = TIM_PSC(t.tim), t.values[1] = TIM_ATRLR(t.tim);
    change(t.tim, t.values);
    period_ends(t.tim);
    return e;
}

static uint8_t next_of(void *data) {
    const uint8_t **at = data;
    return *(*at)++;
}

int hal_pulses(hal_pwm out, const uint8_t *data, size_t n, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    return hal_pulses_from(out, next_of, &data, n, zero_ns, one_ns, period_ns);
}

/* ---------------------------------------------------------------- converter */

#define SUPPLY_CHANNEL 8  /* the internal reference */
#define REFERENCE_MV 1200 /* 1170 to 1230, DS table 3-5 */

__attribute__((interrupt)) void ADC1_IRQHandler(void) {
    ADC_CTLR1 = CALVOL;
}

/* The converter takes 370 uA and its clock some more, so both are on only while it works. It
 * runs at 4 MHz, within the limits for every supply (DS table 3-23), and samples for the
 * longest time, 60 us. */
static uint32_t convert(uint32_t channel) {
    RCC_APB2PCENR |= ADC1EN;
    ADC_CTLR2 = BY_SOFTWARE | ADON;
    hal_delay_us(8); /* DS table 3-23, tSTAB */
    ADC_CTLR2 = BY_SOFTWARE | ADON | RSTCAL;
    turns(&ADC_CTLR2, RSTCAL, 0);
    ADC_CTLR2 = BY_SOFTWARE | ADON | CAL;
    turns(&ADC_CTLR2, CAL, 0);
    ADC_SAMPTR2 = 0x3fffffff;
    ADC_RSQR3 = channel;
    ADC_CTLR1 = CALVOL | EOCIE;
    ADC_CTLR2 = BY_SOFTWARE | ADON | SWSTART;
    for (uint32_t start = hal_millis(); !(ADC_STATR & EOC);)
        if (!patient(start))
            break;
    uint32_t value = ADC_RDATAR;
    ADC_CTLR2 = 0;
    RCC_APB2PCENR &= ~ADC1EN;
    return value;
}

uint16_t hal_adc_read(hal_adc in) {
    configure(in.pin, ANALOG);
    uint32_t value = convert(in.channel);
    return (uint16_t)(value << 6 | value >> 4); /* 1023 becomes 65535 */
}

uint32_t hal_supply_mv(void) {
    uint32_t value = convert(SUPPLY_CHANNEL);
    return value ? (REFERENCE_MV * 1023 + value / 2) / value : 0;
}

/* ----------------------------------------------------------------- watchdog */

void hal_watchdog_start(uint32_t ms) {
    uint32_t cycles = (ms < 6900 ? ms : 6900) * 150; /* of the oscillator at its fastest, DS table 3-12 */
    uint32_t divider = 0;
    while (cycles >> (divider + 2) > 4095)
        divider++;
    IWDG_CTLR = 0xcccc; /* on, and with it the oscillator that the next steps need */
    IWDG_CTLR = 0x5555;
    IWDG_PSCR = divider;
    IWDG_RLDR = cycles >> (divider + 2);
    turns(&IWDG_STATR, 3, 0); /* RM 4.2.1: both have been taken over */
    hal_watchdog_feed();
}

void hal_watchdog_feed(void) {
    IWDG_CTLR = 0xaaaa;
}
