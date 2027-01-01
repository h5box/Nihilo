/* hal_uart.c - hal_uart_*() of hal.h for the RP2350 (DS 12.1) and the RP2040. Received bytes wait in a ring in memory.
 */
#include <rp2.h>

#define DR(u) ((u) + 0x00)
#define FR(u) UART_FR(u)
#define IBRD(u) ((u) + 0x24)
#define FBRD(u) ((u) + 0x28)
#define LCR_H(u) ((u) + 0x2c)
#define CR(u) ((u) + 0x30)
#define IFLS(u) ((u) + 0x34)
#define IMSC(u) ((u) + 0x38)
#define ICR(u) ((u) + 0x44)
/* LCR_H */
#define PEN BIT(1)
#define EPS BIT(2) /* even */
#define STP2 BIT(3)
#define FIFOS BIT(4)
#define EIGHT_BITS (3u << 5)
/* CR */
#define UARTEN BIT(0)
#define TXE BIT(8)
#define RXE BIT(9)
/* FR */
#define RXFE BIT(4)
#define TXFF BIT(5)
/* Errors in a word that was received: frame, parity, break; an overrun says nothing about it. */
#define WORD_BAD (7u << 8)
/* Interrupts */
#define INT_RX BIT(4)
#define INT_TX BIT(5)
#define INT_RT BIT(6)

static const uint32_t bases[HAL_SERIAL_PORTS] = {UART0, UART1};

typedef struct {
    uint8_t bytes[HAL_UART_BUFFER];
    volatile uint32_t head; /* bytes that have come in; only the interrupt writes it */
    volatile uint32_t tail; /* bytes that have been fetched */
    volatile uint32_t damaged;
} serial;
static serial ports[HAL_SERIAL_PORTS];

static void interrupt(int unit) {
    uint32_t u = bases[unit];
    serial *s = &ports[unit];
    while (!(io_get(FR(u)) & RXFE)) {
        uint32_t word = io_get(DR(u));
        if (word & WORD_BAD) {
            s->damaged++;
        } else if (s->head - s->tail < HAL_UART_BUFFER) {
            s->bytes[s->head % HAL_UART_BUFFER] = (uint8_t)word;
            s->head++;
        }
    }
    io_clear(IMSC(u), INT_TX); /* it has woken who waits for room */
    io_barrier();
}
void UART0_IRQ_IRQHandler(void);
void UART0_IRQ_IRQHandler(void) {
    interrupt(HAL_UART0);
}
void UART1_IRQ_IRQHandler(void);
void UART1_IRQ_IRQHandler(void) {
    interrupt(HAL_UART1);
}

/* DS 9.4: the first two pins of four have TX and RX as function 2, the others as function 11. An RP2040 has only the
 * first. */
static uint32_t function_of(hal_pin pin) {
    return pin % 4 < 2 ? 2 : 11;
}

uint32_t uart_divider(uint32_t baud) {
    uint64_t divider = baud ? (4ull * HERTZ + baud / 2) / baud : 0;
    return divider < 64 || divider >= 65535 * 64 ? 0 : (uint32_t)divider;
}

void hal_uart_init(hal_uart port, uint32_t baud) {
    uint32_t u = bases[port.unit], divider = uart_divider(baud);
    serial *s = &ports[port.unit];
    if (!divider)
        return;
    if (!(io_get(RESETS_RESET) & BIT(RESET_UART0 + port.unit)))
        while (io_get(FR(u)) & UART_BUSY) { /* what has been written goes out at the old rate */
        }
    io_set(RESETS_RESET, BIT(RESET_UART0 + port.unit));
    block_on(RESET_UART0 + port.unit);
    s->head = s->tail = s->damaged = 0;
    io_put(IBRD(u), divider / 64);
    io_put(FBRD(u), divider % 64);
    io_put(LCR_H(u), EIGHT_BITS | FIFOS);
    io_put(IFLS(u), 0); /* receiving from 4 bytes on, sending again when 4 are left */
    io_put(IMSC(u), INT_RX | INT_RT);
    io_put(CR(u), RXE | TXE | UARTEN);
    irq_enable(IRQ_UART0 + port.unit, FIRST_BUSES);
    pin_function(port.tx, function_of(port.tx), PULL_UP);
    pin_function(port.rx, function_of(port.rx), PULL_UP);
}

/* The core sleeps while the FIFO is full. In the RAM for hal_half_write(). */
HAL_IN_RAM void hal_uart_write(hal_uart port, const void *data, size_t n) {
    uint32_t u = bases[port.unit];
    if (io_get(RESETS_RESET) & BIT(RESET_UART0 + port.unit)) /* it has been stopped */
        return;
    for (const uint8_t *from = data; n;) {
        if (!(io_get(FR(u)) & TXFF)) {
            io_put(DR(u), *from++);
            n--;
            continue;
        }
        uint32_t old = io_irq_off();
        io_set(IMSC(u), INT_TX);
        if (io_get(FR(u)) & TXFF)
            io_sleep();
        io_irq_restore(old);
    }
}

void hal_uart_puts(hal_uart port, const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    hal_uart_write(port, text, n);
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
    uint32_t u = bases[port.unit];
    if ((parity != 'N' && parity != 'E' && parity != 'O') || stop_bits < 1 || stop_bits > 2 ||
        (io_get(RESETS_RESET) & BIT(RESET_UART0 + port.unit)))
        return HAL_ERANGE;
    while (io_get(FR(u)) & UART_BUSY) {
    }
    /* DS 12.1.8, UARTLCR_H: it must not change while the unit is at work. The FIFOs keep what they have. */
    uint32_t old = io_irq_off();
    io_put(CR(u), 0);
    io_put(LCR_H(u),
           EIGHT_BITS | FIFOS | (parity == 'N' ? 0 : PEN) | (parity == 'E' ? EPS : 0) | (stop_bits == 2 ? STP2 : 0));
    io_put(CR(u), RXE | TXE | UARTEN);
    io_irq_restore(old);
    return HAL_OK;
}

void hal_uart_stop(hal_uart port) {
    uint32_t u = bases[port.unit], reset = BIT(RESET_UART0 + port.unit);
    bool was_on = !(io_get(RESETS_RESET) & reset);
    while (was_on && (io_get(FR(u)) & UART_BUSY)) {
    }
    hal_pin_mode(port.tx, HAL_IN_PULLDOWN);
    hal_pin_mode(port.rx, HAL_IN_PULLDOWN);
    if (!was_on)
        return;
    uint32_t old = io_irq_off();
    interrupt(port.unit); /* what has come in is lost when the unit goes off */
    io_set(RESETS_RESET, reset);
    io_put(NVIC_ICPR(IRQ_UART0 + port.unit), BIT((IRQ_UART0 + port.unit) % 32)); /* nobody may read it now */
    io_irq_restore(old);
}
