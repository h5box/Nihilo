/* hal_uart.c - hal_uart_*() of hal.h and hal_half.h: USART1 to 3, UART4, UART5 and USART6 (RM chapter 30). Received
 * bytes wait in a ring in memory. */
#include "hal_half.h"
#include <stm32.h>

#define SR(port) ((port) + 0x00)
#define DR(port) ((port) + 0x04)
#define BRR(port) ((port) + 0x08)
#define CR1(port) ((port) + 0x0c)
#define CR2(port) ((port) + 0x10)
#define CR3(port) ((port) + 0x14)
/* sr */
#define PE BIT(0)
#define FE BIT(1)
#define NF BIT(2)
#define ORE BIT(3)
#define RXNE BIT(5)
#define TC BIT(6)
#define TXE BIT(7)
/* cr3 */
#define HDSEL BIT(3)
/* cr1 */
#define RE BIT(2)
#define TE BIT(3)
#define RXNEIE BIT(5)
#define TXEIE BIT(7)
#define PS BIT(9)
#define PCE BIT(10)
#define NINE BIT(12) /* bits, that of the parity among them */
#define UE BIT(13)

/* Where a unit is, its clock and that clock's enable, and its interrupt */
static const struct {
    uint32_t base, hertz, enable;
    uint8_t bit, irq;
} units[HAL_SERIAL_PORTS] = {
#define UNIT(name, base, hertz, enable, bit, irq) [HAL_##name] = {base, hertz, enable, bit, irq},
    SERIAL_PORTS(UNIT)};

typedef struct {
    uint8_t bytes[HAL_UART_BUFFER];
    volatile uint32_t head; /* bytes that have come in; only the interrupt writes it */
    volatile uint32_t tail; /* bytes that have been fetched */
    volatile uint32_t damaged;
    volatile bool room; /* the register for sending is empty */
    hal_pin direction;  /* high while hal_half_write() sends */
} serial;
static serial ports[HAL_SERIAL_PORTS];

static void interrupt(int unit) {
    uint32_t u = units[unit].base;
    serial *s = &ports[unit];
    uint32_t sr = io_get(SR(u));
    if (sr & (RXNE | ORE)) { /* reading both registers clears the errors as well */
        uint8_t byte = (uint8_t)io_get(DR(u));
        if ((sr & RXNE) && (sr & (PE | FE | NF))) {
            s->damaged++;
        } else if ((sr & RXNE) && s->head - s->tail < HAL_UART_BUFFER - 1) {
            s->bytes[s->head % HAL_UART_BUFFER] = byte;
            s->head++;
        }
    }
    if ((sr & TXE) && (io_get(CR1(u)) & TXEIE)) {
        io_clear(CR1(u), TXEIE);
        s->room = true;
    }
}
#define HANDLER(name, ...)                                                                                             \
    void name##_IRQHandler(void);                                                                                      \
    void name##_IRQHandler(void) {                                                                                     \
        interrupt(HAL_##name);                                                                                         \
    }
SERIAL_PORTS(HANDLER)

/* RM 30.3.4: BRR counts cycles in a bit, sixteen at least. 0 if the rate is out of reach. */
static uint32_t divider(int unit, uint32_t baud) {
    uint32_t brr = baud ? (uint32_t)(((uint64_t)units[unit].hertz + baud / 2) / baud) : 0;
    return brr < 16 || brr > 0xffff ? 0 : brr;
}

static void start(hal_uart port, uint32_t brr, uint32_t cr3) {
    uint32_t u = units[port.unit].base;
    serial *s = &ports[port.unit];
    clocks_on(units[port.unit].enable, BIT(units[port.unit].bit));
    if (io_get(CR1(u)) & TE) /* what has been written goes out at the old rate */
        while (!(io_get(SR(u)) & TC)) {
        }
    io_put(CR1(u), 0);
    s->head = s->tail = s->damaged = 0;
    io_put(CR2(u), 0);
    io_put(CR3(u), cr3);
    io_put(BRR(u), brr);
    io_put(CR1(u), UE | TE | RE | RXNEIE);
    irq_enable(units[port.unit].irq, FIRST_BUSES);
}

void hal_uart_init(hal_uart port, uint32_t baud) {
    uint32_t brr = divider(port.unit, baud);
    if (!brr)
        return;
    start(port, brr, 0);
    /* Last: until the transmitter is on the line would be low. */
    pin_signal(port.tx, PUSH_PULL, PULL_UP);
    pin_signal(port.rx, LISTENS, PULL_UP);
}

static bool sends(int unit) {
    uint32_t u = units[unit].base;
    return u && (io_get(units[unit].enable) & BIT(units[unit].bit)) && (io_get(CR1(u)) & TE);
}

/* The core sleeps while the byte before waits for its turn. */
static void write(int unit, const uint8_t *from, size_t n) {
    uint32_t u = units[unit].base;
    serial *s = &ports[unit];
    if (!sends(unit)) /* it has been stopped */
        return;
    while (n) {
        /* Only SR read and then DR written clear TC (RM 30.6.1), so nobody may read DR in between. */
        uint32_t mask = irqs_off();
        bool room = io_get(SR(u)) & TXE;
        if (room) {
            io_put(DR(u), *from++);
            n--;
        } else {
            s->room = false;
            io_set(CR1(u), TXEIE);
        }
        irqs_back(mask);
        if (!room)
            sleep_until(&s->room);
    }
}

void hal_uart_write(hal_uart port, const void *data, size_t n) {
    write(port.unit, data, n);
}

void uart_flush(void) {
    for (int i = 0; i < HAL_SERIAL_PORTS; i++)
        if (sends(i))
            while (!(io_get(SR(units[i].base)) & TC)) {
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
    while (!(io_get(SR(u)) & TC)) {
    }
    uint32_t mask = irqs_off();
    interrupt(port.unit); /* what has come in is lost when the unit goes off */
    /* RM 30.6.4: M must not change while a byte comes in, so the unit goes off. The line would be low then,
     * so the pin lets go of it. */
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
    while (was_on && !(io_get(SR(u)) & TC)) {
    }
    hal_pin_mode(port.tx.pin, HAL_IN_PULLDOWN);
    hal_pin_mode(port.rx.pin, HAL_IN_PULLDOWN);
    if (!was_on)
        return;
    uint32_t mask = irqs_off();
    interrupt(port.unit); /* what has come in is lost when the unit goes off */
    io_put(CR1(u), 0);
    io_put(NVIC_ICPR(irq), BIT(irq & 31));
    io_clear(units[port.unit].enable, BIT(units[port.unit].bit));
    irqs_back(mask);
}

/* -------------------------------------------------------------- hal_half.h */

int hal_half_init(hal_half half, uint32_t baud, hal_pin direction) {
    hal_uart port = half.port;
    bool one_wire = port.rx.pin == HAL_NO_PIN;
    uint32_t brr = divider(port.unit, baud);
    if (!brr)
        return HAL_ERANGE;
    uint32_t made = units[port.unit].hertz / brr, off = made > baud ? made - baud : baud - made;
    if ((uint64_t)off * 100 > baud)
        return HAL_ERANGE;
    if (direction != HAL_NO_PIN) {
        hal_pin_write(direction, false);
        hal_pin_mode(direction, HAL_OUT);
    }
    start(port, brr, one_wire ? HDSEL : 0);
    ports[port.unit].direction = direction;
    /* On one wire the port itself lets go of the line when it is quiet (RM 30.3.10); it is an open drain, so that
     * two that talk at once do no harm. */
    pin_signal(port.tx, one_wire ? OPEN_DRAIN : PUSH_PULL, PULL_UP);
    pin_signal(port.rx, LISTENS, PULL_UP);
    return HAL_OK;
}

void hal_half_write(hal_half half, const void *data, size_t n) {
    int unit = half.port.unit;
    uint32_t u = units[unit].base;
    hal_pin direction = ports[unit].direction;
    if (!n)
        return;
    uint32_t mask = irqs_off();
    io_clear(CR1(u), RE); /* or it hears itself */
    irqs_back(mask);
    if (direction != HAL_NO_PIN)
        hal_pin_write(direction, true);
    write(unit, data, n);
    while (!(io_get(SR(u)) & TC)) {
    }
    if (direction != HAL_NO_PIN)
        hal_pin_write(direction, false);
    mask = irqs_off();
    io_set(CR1(u), RE);
    irqs_back(mask);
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
