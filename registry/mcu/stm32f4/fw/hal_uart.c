/* hal_uart.c - hal_uart_*() of hal.h: USART1 to 3, UART4, UART5 and USART6 (RM chapter 30). Received
 * bytes wait in a ring in memory. */
#include "stm32.h"

#define SR(port) ((port) + 0x00)
#define DR(port) ((port) + 0x04)
#define BRR(port) ((port) + 0x08)
#define CR1(port) ((port) + 0x0c)
#define CR2(port) ((port) + 0x10)
#define CR3(port) ((port) + 0x14)
/* sr */
#define FE BIT(1)
#define NF BIT(2)
#define ORE BIT(3)
#define RXNE BIT(5)
#define TC BIT(6)
#define TXE BIT(7)
/* cr1 */
#define RE BIT(2)
#define TE BIT(3)
#define RXNEIE BIT(5)
#define TXEIE BIT(7)
#define UE BIT(13)

/* Where a unit is, its clock and that clock's enable, and its interrupt */
static const struct {
    uint32_t base, hertz, enable;
    uint8_t bit, irq;
} units[HAL_SERIAL_PORTS] = {
    [HAL_USART1] = {0x40011000, APB2_HERTZ, RCC_APB2ENR, 4, 37},
    [HAL_USART2] = {0x40004400, APB1_HERTZ, RCC_APB1ENR, 17, 38},
    [HAL_USART3] = {0x40004800, APB1_HERTZ, RCC_APB1ENR, 18, 39},
    [HAL_UART4] = {0x40004c00, APB1_HERTZ, RCC_APB1ENR, 19, 52},
    [HAL_UART5] = {0x40005000, APB1_HERTZ, RCC_APB1ENR, 20, 53},
    [HAL_USART6] = {0x40011400, APB2_HERTZ, RCC_APB2ENR, 5, 71},
};

typedef struct {
    uint8_t bytes[HAL_UART_BUFFER];
    volatile uint32_t head; /* bytes that have come in; only the interrupt writes it */
    volatile uint32_t tail; /* bytes that have been fetched */
    volatile bool room;     /* the register for sending is empty */
} serial;
static serial ports[HAL_SERIAL_PORTS];

static void interrupt(int unit) {
    uint32_t u = units[unit].base;
    serial *s = &ports[unit];
    uint32_t sr = io_get(SR(u));
    if (sr & (RXNE | ORE)) { /* reading both registers clears the errors as well */
        uint8_t byte = (uint8_t)io_get(DR(u));
        if ((sr & RXNE) && !(sr & (FE | NF)) && s->head - s->tail < HAL_UART_BUFFER - 1) {
            s->bytes[s->head % HAL_UART_BUFFER] = byte;
            s->head++;
        }
    }
    if ((sr & TXE) && (io_get(CR1(u)) & TXEIE)) {
        io_clear(CR1(u), TXEIE);
        s->room = true;
    }
}
#define HANDLER(name)                                                                                                  \
    void name##_IRQHandler(void);                                                                                      \
    void name##_IRQHandler(void) {                                                                                     \
        interrupt(HAL_##name);                                                                                         \
    }
HANDLER(USART1)
HANDLER(USART2)
HANDLER(USART3)
HANDLER(UART4)
HANDLER(UART5)
HANDLER(USART6)

void hal_uart_init(hal_uart port, uint32_t baud) {
    uint32_t u = units[port.unit].base, hertz = units[port.unit].hertz;
    serial *s = &ports[port.unit];
    /* RM 30.3.4: BRR counts cycles in a bit, sixteen at least. */
    uint32_t brr = baud ? (uint32_t)(((uint64_t)hertz + baud / 2) / baud) : 0;
    if (brr < 16 || brr > 0xffff)
        return;
    io_set(units[port.unit].enable, BIT(units[port.unit].bit));
    io_get(units[port.unit].enable);
    if (io_get(CR1(u)) & TE) /* what has been written goes out at the old rate */
        while (!(io_get(SR(u)) & TC)) {
        }
    io_put(CR1(u), 0);
    s->head = s->tail = 0;
    io_put(CR2(u), 0);
    io_put(CR3(u), 0);
    io_put(BRR(u), brr);
    io_put(CR1(u), UE | TE | RE | RXNEIE);
    irq_enable(units[port.unit].irq, FIRST_BUSES);
    /* Last: until the transmitter is on the line would be low. */
    pin_signal(port.tx, PUSH_PULL, PULL_UP);
    pin_signal(port.rx, PUSH_PULL, PULL_UP);
}

/* The core sleeps while the byte before waits for its turn. */
static void write(int unit, const uint8_t *from, size_t n) {
    uint32_t u = units[unit].base;
    serial *s = &ports[unit];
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
