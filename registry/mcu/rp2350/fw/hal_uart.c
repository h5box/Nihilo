/* hal_uart.c - hal_uart_*() of hal.h for the RP2350 (DS 12.1). Received bytes wait in a ring in memory. */
#include "rp2350.h"

#define DR(u) ((u) + 0x00)
#define FR(u) UART_FR(u)
#define IBRD(u) ((u) + 0x24)
#define FBRD(u) ((u) + 0x28)
#define LCR_H(u) ((u) + 0x2c)
#define CR(u) ((u) + 0x30)
#define IFLS(u) ((u) + 0x34)
#define IMSC(u) ((u) + 0x38)
#define ICR(u) ((u) + 0x44)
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
#define IRQ_UART0 33

typedef struct {
    uint8_t bytes[HAL_UART_BUFFER];
    volatile uint32_t head; /* bytes that have come in; only the interrupt writes it */
    volatile uint32_t tail; /* bytes that have been fetched */
} serial;
static serial ports[HAL_SERIAL_PORTS];

static void interrupt(int unit) {
    uint32_t u = bases[unit];
    serial *s = &ports[unit];
    while (!(io_get(FR(u)) & RXFE)) {
        uint32_t word = io_get(DR(u));
        if (!(word & WORD_BAD) && s->head - s->tail < HAL_UART_BUFFER) {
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

/* DS 9.4: the first two pins of four have TX and RX as function 2, the others as function 11. */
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
    s->head = s->tail = 0;
    io_put(IBRD(u), divider / 64);
    io_put(FBRD(u), divider % 64);
    io_put(LCR_H(u), 3u << 5 | BIT(4)); /* eight bits, with the FIFOs */
    io_put(IFLS(u), 0);                 /* receiving from 4 bytes on, sending again when 4 are left */
    io_put(IMSC(u), INT_RX | INT_RT);
    io_put(CR(u), BIT(9) | BIT(8) | BIT(0));
    irq_enable(IRQ_UART0 + port.unit, FIRST_BUSES);
    pin_function(port.tx, function_of(port.tx), PULL_UP);
    pin_function(port.rx, function_of(port.rx), PULL_UP);
}

/* The core sleeps while the FIFO is full. In the RAM for hal_half_write(). */
HAL_IN_RAM void hal_uart_write(hal_uart port, const void *data, size_t n) {
    uint32_t u = bases[port.unit];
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
