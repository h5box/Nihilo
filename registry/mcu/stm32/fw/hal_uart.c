/* hal_uart.c - hal_uart_*() of hal.h and hal_half.h: USART1 to 3, UART4 and LPUART1.
 *
 * Bytes wait in the FIFOs of the hardware (RM 40.5.4) and, received ones, in a ring in memory. */
#include "hal_half.h"
#include "stm32.h"

typedef struct {
    volatile uint32_t cr1, cr2, cr3, brr, gtpr, rtor, rqr, isr, icr, rdr, tdr, presc;
} usart;
/* cr1 */
#define UE BIT(0)
#define RE BIT(2)
#define TE BIT(3)
#define RXFNEIE BIT(5)
#define DEAT_LSB 21
#define FIFOEN BIT(29)
/* cr3 */
#define EIE BIT(0)
#define HDSEL BIT(3)
#define TXFTIE BIT(23)
#define TXFTCFG_EMPTY (5u << 29)
/* isr */
#define FE BIT(1)
#define NE BIT(2)
#define ORE BIT(3)
#define RXFNE BIT(5)
#define TC BIT(6)
#define TXFNF BIT(7)

/* Where a unit is, its clock enable and its interrupt */
static const struct {
    uint32_t base, enable;
    uint8_t bit, irq;
} units[HAL_SERIAL_PORTS] = {
    [HAL_USART1] = {0x40013800, 0x40021060, 14, 37}, [HAL_USART2] = {0x40004400, 0x40021058, 17, 38},
    [HAL_USART3] = {0x40004800, 0x40021058, 18, 39}, [HAL_UART4] = {0x40004c00, 0x40021058, 19, 52},
    [HAL_LPUART1] = {0x40008000, 0x4002105c, 0, 91},
};
#define UNIT(unit) ((usart *)units[unit].base)

typedef struct {
    uint8_t bytes[HAL_UART_BUFFER];
    volatile uint32_t head; /* bytes that have come in; only the interrupt writes it */
    volatile uint32_t tail; /* bytes that have been fetched */
    volatile bool drained;  /* the transmit FIFO has run empty */
    bool deaf;              /* what is sent on one wire comes back, and is dropped */
    hal_pin direction;
} serial;
static serial ports[HAL_SERIAL_PORTS];

static void interrupt(int unit) {
    usart *u = UNIT(unit);
    serial *s = &ports[unit];
    uint32_t isr;
    while ((isr = u->isr) & RXFNE) {
        uint8_t byte = (uint8_t)u->rdr;
        if (!(isr & (FE | NE)) && !s->deaf && s->head - s->tail < HAL_UART_BUFFER - 1) {
            s->bytes[s->head % HAL_UART_BUFFER] = byte;
            s->head++;
        }
        u->icr = isr & (FE | NE);
    }
    u->icr = ORE; /* the byte that found no room is gone, those before it have been read */
    /* Once only: the FIFO stays empty until somebody writes again. */
    if ((u->cr3 & TXFTIE) && (u->isr & BIT(27))) {
        u->cr3 &= ~TXFTIE;
        s->drained = true;
    }
}
void USART1_IRQHandler(void);
void USART1_IRQHandler(void) {
    interrupt(HAL_USART1);
}
void USART2_IRQHandler(void);
void USART2_IRQHandler(void) {
    interrupt(HAL_USART2);
}
void USART3_IRQHandler(void);
void USART3_IRQHandler(void) {
    interrupt(HAL_USART3);
}
void UART4_IRQHandler(void);
void UART4_IRQHandler(void) {
    interrupt(HAL_UART4);
}
void LPUART1_IRQHandler(void);
void LPUART1_IRQHandler(void) {
    interrupt(HAL_LPUART1);
}

/* RM 40.5.8 and 41.4.7: BRR counts cycles behind a prescaler in a bit, those of LPUART1 in 256ths.
 * Finds the smallest prescaler, that is the finest steps; false if the rate is out of reach. */
static bool divide(int unit, uint32_t baud, uint32_t *presc, uint32_t *brr) {
    static const uint16_t dividers[] = {1, 2, 4, 6, 8, 10, 12, 16, 32, 64, 128, 256};
    bool low_power = unit == HAL_LPUART1;
    uint32_t least = low_power ? 0x300 : 16, most = low_power ? 0xfffff : 0xffff;
    if (!baud)
        return false;
    for (uint32_t i = 0; i < COUNT(dividers); i++) {
        uint64_t cycles = (uint64_t)(low_power ? 256 : 1) * HERTZ / dividers[i];
        uint64_t n = (cycles + baud / 2) / baud;
        if (n < least)
            return false;
        if (n <= most) {
            *presc = i;
            *brr = (uint32_t)n;
            return true;
        }
    }
    return false;
}

static void start(hal_uart port, uint32_t presc, uint32_t brr, uint32_t cr3) {
    usart *u = UNIT(port.unit);
    serial *s = &ports[port.unit];
    REG(units[port.unit].enable) |= BIT(units[port.unit].bit);
    (void)REG(units[port.unit].enable);
    if (u->cr1 & TE) /* what has been written goes out at the old rate */
        while (!(u->isr & TC)) {
        }
    u->cr1 = 0;
    s->head = s->tail = 0;
    s->deaf = false;
    u->cr2 = 0;
    u->cr3 = cr3 | TXFTCFG_EMPTY | EIE;
    u->presc = presc;
    u->brr = brr;
    u->cr1 = FIFOEN | UE;
    u->cr1 = FIFOEN | RXFNEIE | TE | RE | UE;
    irq_enable(units[port.unit].irq, FIRST_BUSES);
}

void hal_uart_init(hal_uart port, uint32_t baud) {
    uint32_t presc, brr;
    if (!divide(port.unit, baud, &presc, &brr))
        return;
    start(port, presc, brr, 0);
    /* Last: until the transmitter is on the line would be low. */
    pin_signal(port.tx, PUSH_PULL, PULL_UP);
    pin_signal(port.rx, PUSH_PULL, PULL_UP);
}

/* The core sleeps while more is waiting than the FIFO takes. */
static void write(int unit, const uint8_t *from, size_t n) {
    usart *u = UNIT(unit);
    serial *s = &ports[unit];
    while (n) {
        if (u->isr & TXFNF) {
            u->tdr = *from++;
            n--;
            continue;
        }
        s->drained = false;
        uint32_t mask = irqs_off();
        u->cr3 |= TXFTIE;
        irqs_back(mask);
        sleep_until(&s->drained);
    }
}

void hal_uart_write(hal_uart port, const void *data, size_t n) {
    write(port.unit, data, n);
}

void hal_uart_puts(hal_uart port, const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    write(port.unit, (const uint8_t *)text, n);
}

int hal_uart_get(hal_uart port) {
    serial *s = &ports[port.unit];
    if (s->tail == s->head)
        return -1;
    uint8_t byte = s->bytes[s->tail % HAL_UART_BUFFER];
    s->tail++;
    return byte;
}

/* -------------------------------------------------------------- hal_half.h */

int hal_half_init(hal_half half, uint32_t baud, hal_pin direction) {
    hal_uart port = half.port;
    bool one_wire = port.rx.pin == HAL_NO_PIN;
    uint32_t presc, brr;
    if (!divide(port.unit, baud, &presc, &brr))
        return HAL_ERANGE;
    /* A bit of the main ports is 16 cycles or more, rounded by half a one at most: 3 % at the end. */
    if (port.unit != HAL_LPUART1 && brr < 50) {
        uint64_t made = HERTZ / brr, off = made > baud ? made - baud : baud - made;
        if (off * 100 > baud)
            return HAL_ERANGE;
    }
    if (direction != HAL_NO_PIN) {
        hal_pin_write(direction, false);
        hal_pin_mode(direction, HAL_OUT);
    }
    start(port, presc, brr, one_wire ? HDSEL : 0);
    ports[port.unit].direction = direction;
    /* On one wire the port itself lets go of the line when it is quiet (RM 40.5.16); it is an open
     * drain, so that two that talk at once do no harm. */
    pin_signal(port.tx, one_wire ? OPEN_DRAIN : PUSH_PULL, PULL_UP);
    pin_signal(port.rx, PUSH_PULL, PULL_UP);
    return HAL_OK;
}

void hal_half_write(hal_half half, const void *data, size_t n) {
    int unit = half.port.unit;
    usart *u = UNIT(unit);
    serial *s = &ports[unit];
    if (!n)
        return;
    s->deaf = true;
    uint32_t mask = irqs_off();
    u->cr1 &= ~RE;
    irqs_back(mask);
    if (s->direction != HAL_NO_PIN)
        hal_pin_write(s->direction, true);
    write(unit, data, n);
    while (!(u->isr & TC)) {
    }
    if (s->direction != HAL_NO_PIN)
        hal_pin_write(s->direction, false);
    mask = irqs_off();
    u->cr1 |= RE;
    irqs_back(mask);
    s->deaf = false;
}

int hal_half_get(hal_half half) {
    return hal_uart_get(half.port);
}
