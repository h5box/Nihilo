/* hal_uart.c - hal_uart_*() of hal.h and hal_half.h: USART1 to 3, UART4, UART5 and LPUART1.
 *
 * Bytes wait in the FIFOs of the hardware (RM 40.5.4) and, received ones, in a ring in memory. USART2 of
 * the STM32G031 has no FIFOs and no prescaler (RM0444 table 184): it interrupts for each byte. */
#include "hal_half.h"
#include "stm32.h"

#define CR1(port) ((port) + 0x00)
#define CR2(port) ((port) + 0x04)
#define CR3(port) ((port) + 0x08)
#define BRR(port) ((port) + 0x0c)
#define ISR(port) ((port) + 0x1c)
#define ICR(port) ((port) + 0x20)
#define RDR(port) ((port) + 0x24)
#define TDR(port) ((port) + 0x28)
#define PRESC(port) ((port) + 0x2c)
/* cr1 */
#define UE BIT(0)
#define RE BIT(2)
#define TE BIT(3)
#define RXFNEIE BIT(5)
#define TXEIE BIT(7)
#define PS BIT(9)
#define PCE BIT(10)
#define NINE BIT(12) /* bits, that of the parity among them */
#define DEAT_LSB 21
#define FIFOEN BIT(29)
/* cr3 */
#define EIE BIT(0)
#define HDSEL BIT(3)
#define TXFTIE BIT(23)
#define TXFTCFG_EMPTY (5u << 29)
/* isr */
#define PE BIT(0)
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
#ifdef STM32G031
    [HAL_USART1] = {0x40013800, RCC_APB2ENR, 14, 27},
    [HAL_USART2] = {0x40004400, RCC_APB1ENR1, 17, 28},
    [HAL_LPUART1] = {0x40008000, RCC_APB1ENR1, 20, 29},
#else
    [HAL_USART1] = {0x40013800, RCC_APB2ENR, 14, 37},  [HAL_USART2] = {0x40004400, RCC_APB1ENR1, 17, 38},
    [HAL_USART3] = {0x40004800, RCC_APB1ENR1, 18, 39}, [HAL_UART4] = {0x40004c00, RCC_APB1ENR1, 19, 52},
#ifdef STM32G474
    [HAL_UART5] = {0x40005000, RCC_APB1ENR1, 20, 53},
#endif
    [HAL_LPUART1] = {0x40008000, RCC_APB1ENR2, 0, 91},
#endif
};

static bool is_basic(int unit) {
#ifdef STM32G031
    return unit == HAL_USART2;
#else
    (void)unit;
    return false;
#endif
}

typedef struct {
    uint8_t bytes[HAL_UART_BUFFER];
    volatile uint32_t head; /* bytes that have come in; only the interrupt writes it */
    volatile uint32_t tail; /* bytes that have been fetched */
    volatile uint32_t damaged;
    volatile bool drained; /* the transmit FIFO has run empty */
    bool deaf;             /* what is sent on one wire comes back, and is dropped */
    hal_pin direction;
} serial;
static serial ports[HAL_SERIAL_PORTS];

static void interrupt(int unit) {
    uint32_t u = units[unit].base;
    serial *s = &ports[unit];
    uint32_t isr;
    while ((isr = io_get(ISR(u))) & RXFNE) {
        uint8_t byte = (uint8_t)io_get(RDR(u));
        bool damaged = isr & (PE | FE | NE);
        if (damaged && !s->deaf)
            s->damaged++;
        if (!damaged && !s->deaf && s->head - s->tail < HAL_UART_BUFFER - 1) {
            s->bytes[s->head % HAL_UART_BUFFER] = byte;
            s->head++;
        }
        io_put(ICR(u), isr & (PE | FE | NE));
    }
    io_put(ICR(u), ORE); /* the byte that found no room is gone, those before it have been read */
    if (is_basic(unit)) {
        if ((io_get(CR1(u)) & TXEIE) && (io_get(ISR(u)) & TXFNF)) {
            io_clear(CR1(u), TXEIE);
            s->drained = true;
        }
        return;
    }
    /* Once only: the FIFO stays empty until somebody writes again. */
    if ((io_get(CR3(u)) & TXFTIE) && (io_get(ISR(u)) & BIT(27))) {
        io_clear(CR3(u), TXFTIE);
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
#ifndef STM32G031
void USART3_IRQHandler(void);
void USART3_IRQHandler(void) {
    interrupt(HAL_USART3);
}
void UART4_IRQHandler(void);
void UART4_IRQHandler(void) {
    interrupt(HAL_UART4);
}
#endif
#ifdef STM32G474
void UART5_IRQHandler(void);
void UART5_IRQHandler(void) {
    interrupt(HAL_UART5);
}
#endif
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
    for (uint32_t i = 0; i < (is_basic(unit) ? 1 : COUNT(dividers)); i++) {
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
    uint32_t u = units[port.unit].base;
    serial *s = &ports[port.unit];
    clocks_on(units[port.unit].enable, BIT(units[port.unit].bit));
    if (io_get(CR1(u)) & TE) /* what has been written goes out at the old rate */
        while (!(io_get(ISR(u)) & TC)) {
        }
    io_clear(CR1(u), UE); /* first and alone: FIFOEN cannot change with it */
    io_put(CR1(u), 0);
    s->head = s->tail = s->damaged = 0;
    s->deaf = false;
    io_put(CR2(u), 0);
    uint32_t fifo = is_basic(port.unit) ? 0 : FIFOEN;
    io_put(CR3(u), cr3 | (fifo ? TXFTCFG_EMPTY : 0) | EIE);
    if (fifo)
        io_put(PRESC(u), presc);
    io_put(BRR(u), brr);
    io_put(CR1(u), fifo | UE);
    io_put(CR1(u), fifo | RXFNEIE | TE | RE | UE);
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

static bool sends(int unit) {
    uint32_t u = units[unit].base;
    return u && (io_get(units[unit].enable) & BIT(units[unit].bit)) && (io_get(CR1(u)) & TE);
}

/* The core sleeps while more is waiting than the FIFO takes. */
static void write(int unit, const uint8_t *from, size_t n) {
    uint32_t u = units[unit].base;
    serial *s = &ports[unit];
    if (!sends(unit)) /* it has been stopped */
        return;
    while (n) {
        if (io_get(ISR(u)) & TXFNF) {
            io_put(TDR(u), *from++);
            n--;
            continue;
        }
        s->drained = false;
        uint32_t mask = irqs_off();
        if (is_basic(unit))
            io_set(CR1(u), TXEIE);
        else
            io_set(CR3(u), TXFTIE);
        irqs_back(mask);
        sleep_until(&s->drained);
    }
}

void hal_uart_write(hal_uart port, const void *data, size_t n) {
    write(port.unit, data, n);
}

void uart_flush(void) {
    for (int i = 0; i < HAL_SERIAL_PORTS; i++)
        if (sends(i))
            while (!(io_get(ISR(units[i].base)) & TC)) {
            }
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

uint32_t hal_uart_damaged(hal_uart port) {
    return ports[port.unit].damaged;
}

int hal_uart_format(hal_uart port, char parity, int stop_bits) {
    uint32_t u = units[port.unit].base;
    if ((parity != 'N' && parity != 'E' && parity != 'O') || stop_bits < 1 || stop_bits > 2 || !sends(port.unit))
        return HAL_ERANGE;
    while (!(io_get(ISR(u)) & TC)) {
    }
    uint32_t mask = irqs_off();
    interrupt(port.unit); /* what has come in is lost when the unit goes off */
    /* RM 40.8.1: these bits change only while it is off. The line would be low then, so the pin lets go of it. */
    hal_pin_mode(port.tx.pin, HAL_IN_PULLUP);
    io_clear(CR1(u), UE);
    io_put(CR2(u), (uint32_t)(stop_bits - 1) << 13);
    io_change(CR1(u), NINE | PCE | PS, (parity == 'N' ? 0 : NINE | PCE) | (parity == 'O' ? PS : 0));
    io_set(CR1(u), UE);
    pin_signal(port.tx, io_get(CR3(u)) & HDSEL ? OPEN_DRAIN : PUSH_PULL, PULL_UP);
    irqs_back(mask);
    return HAL_OK;
}

void hal_uart_stop(hal_uart port) {
    uint32_t u = units[port.unit].base;
    int irq = units[port.unit].irq;
    bool was_on = sends(port.unit);
    while (was_on && !(io_get(ISR(u)) & TC)) {
    }
    hal_pin_mode(port.tx.pin, HAL_IN_PULLDOWN);
    hal_pin_mode(port.rx.pin, HAL_IN_PULLDOWN);
    if (!was_on)
        return;
    uint32_t mask = irqs_off();
    interrupt(port.unit); /* what has come in is lost when the unit goes off */
    io_clear(CR1(u), UE);
    io_put(CR1(u), 0);
    io_put(NVIC_ICPR(irq), BIT(irq & 31));
    io_clear(units[port.unit].enable, BIT(units[port.unit].bit));
    irqs_back(mask);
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
    uint32_t u = units[unit].base;
    serial *s = &ports[unit];
    if (!n)
        return;
    s->deaf = true;
    uint32_t mask = irqs_off();
    io_clear(CR1(u), RE);
    irqs_back(mask);
    if (s->direction != HAL_NO_PIN)
        hal_pin_write(s->direction, true);
    write(unit, data, n);
    while (!(io_get(ISR(u)) & TC)) {
    }
    if (s->direction != HAL_NO_PIN)
        hal_pin_write(s->direction, false);
    mask = irqs_off();
    io_set(CR1(u), RE);
    irqs_back(mask);
    s->deaf = false;
}

int hal_half_get(hal_half half) {
    return hal_uart_get(half.port);
}

int hal_half_format(hal_half half, char parity, int stop_bits) {
    return hal_uart_format(half.port, parity, stop_bits);
}

uint32_t hal_half_damaged(hal_half half) {
    return hal_uart_damaged(half.port);
}
