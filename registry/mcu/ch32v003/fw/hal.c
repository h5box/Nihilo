/* hal.c - hal.h for the CH32V003.
 *
 * A wait longer than the core takes to wake up is slept through, and every wait has a limit.
 * RM is the reference manual V1.9, QK the QingKe V2 manual V1.3, DS the datasheet V1.7. */
#include "hal.h"
#include "board.h"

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
#define ADCPRE_12 (5u << 13) /* 101 in bits 13 to 11 */
#define RCC_APB2PCENR REG(0x40021018)
#define PORTS (1u << 0 | 1u << 2 | 1u << 4 | 1u << 5) /* AFIO, GPIOA, GPIOC, GPIOD */
#define ADC1EN (1u << 9)
#define TIM1EN (1u << 11)
#define USART1EN (1u << 14)
#define RCC_APB1PCENR REG(0x4002101c)
#define TIM2EN (1u << 0)
#define RCC_RSTSCKR REG(0x40021024)
#define RMVF (1u << 24)
#define PORRSTF (1u << 27)
#define SFTRSTF (1u << 28)
#define WATCHDOGS (3u << 29)
#define FLASH_ACTLR REG(0x40022000)
#define AFIO_PCFR1 REG(0x40010004)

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
#define IRQ_ADC (1u << 29)
#define IRQ_USART1 (1u << (32 - 32))
#define PFIC_SCTLR REG(0xe000ed10)
#define WFITOWFE (1u << 3)
#define SEVONPEND (1u << 4)

typedef struct {
    volatile uint32_t cfglr, reserved, indr, outdr, bshr, bcr;
} gpio;
#define PORT(pin) ((gpio *)(0x40010800 + ((pin) >> 4 << 10)))

#define USART_STATR REG16(0x40013800)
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
#define UE (1u << 13)

#define TIM1 0x40012c00
#define TIM2 0x40000000
#define TIM_CTLR1(tim) REG16((tim) + 0x00)
#define CEN (1u << 0)
#define UDIS (1u << 1)
#define ARPE (1u << 7)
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

#define ADC_STATR REG(0x40012400)
#define EOC (1u << 1)
#define ADC_CTLR1 REG(0x40012404)
#define EOCIE (1u << 5)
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

static uint32_t milliseconds;

static uint32_t irq_off(void) {
    uint32_t old;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(old) : : "memory");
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
    return flags & SFTRSTF ? HAL_RESET_SOFTWARE : HAL_RESET_PIN;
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

/* ------------------------------------------------------------- serial port */

static volatile struct {
    uint8_t head, tail; /* where the next byte comes in, and where it leaves */
    uint8_t bytes[HAL_UART_BUFFER];
} received;
_Static_assert(HAL_UART_BUFFER <= 256 && !(HAL_UART_BUFFER & (HAL_UART_BUFFER - 1)), "a power of two");

__attribute__((interrupt)) void USART1_IRQHandler(void) {
    uint32_t status = USART_STATR;
    if (status & (RXNE | ORE)) {
        uint8_t byte = (uint8_t)USART_DATAR; /* which also clears the flags of errors */
        uint8_t next = (received.head + 1) % HAL_UART_BUFFER;
        if ((status & (RXNE | FE)) == RXNE && next != received.tail) {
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

void hal_uart_init(hal_uart port, uint32_t baud) {
    uint32_t divider = (HERTZ + baud / 2) / baud;
    RCC_APB2PCENR |= USART1EN;
    for (uint32_t start = hal_millis(); !(USART_STATR & TC);) /* the end of what an earlier rate sent */
        if (!patient(start))
            break;
    USART_CTLR1 = 0;
    USART_BRR = divider > 0xffff ? 0xffff : divider < 16 ? 16 : divider;
    USART_CTLR1 = UE | TE | RE | RXNEIE;
    stays_awake = baud > 115200;
    /* The transmitter is on before the pin follows it, so the line does not go low. */
    configure(port.tx, PERIPHERAL);
    hal_pin_mode(port.rx, HAL_IN_PULLUP);
}

void hal_uart_write(hal_uart port, const void *data, size_t n) {
    (void)port;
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
    /* CCxE or CCxNE. A complementary output alone is not inverted, RM figure 10-3. */
    TIM_CCER(tim) |= 1u << (4 * out.channel - (out.complementary ? 2 : 4));
    configure(out.pin, PERIPHERAL);
    if (starts)
        TIM_SWEVGR(tim) = UG; /* there is no running period to wait for */
}

/* ---------------------------------------------------------------- converter */

#define SUPPLY_CHANNEL 8  /* the internal reference */
#define REFERENCE_MV 1200 /* 1170 to 1230, DS table 3-5 */

__attribute__((interrupt)) void ADC1_IRQHandler(void) {
    ADC_CTLR1 = 0;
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
    ADC_CTLR1 = EOCIE;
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
