/* hal_half.c - hal_half.h for the RP2350 and the RP2040. One wire is done by two state machines of PIO1 (DS 11), of
 * which one sends and the other receives; the serial ports of the chip do it with a transceiver. */
#include "hal_half.h"
#include <rp2.h>

#define PIO1 0x50300000u
#define PIO_CTRL (PIO1 + 0x00)
#define PIO_FSTAT (PIO1 + 0x04)
#define PIO_FDEBUG (PIO1 + 0x08)
#define PIO_TXF(m) (PIO1 + 0x10 + 4 * (m))
#define PIO_RXF(m) (PIO1 + 0x20 + 4 * (m))
#define PIO_CODE(n) (PIO1 + 0x48 + 4 * (n))
#define PIO_CLKDIV(m) (PIO1 + 0xc8 + 0x18 * (m))
#define PIO_EXECCTRL(m) (PIO1 + 0xcc + 0x18 * (m))
#define PIO_SHIFTCTRL(m) (PIO1 + 0xd0 + 0x18 * (m))
#define PIO_INSTR(m) (PIO1 + 0xd8 + 0x18 * (m))
#define PIO_PINCTRL(m) (PIO1 + 0xdc + 0x18 * (m))
#define PIO_INTE (PIO1 + PIO_IRQ0_INTE)
#define ENABLED(m) BIT(m) /* in CTRL */
#define RESTARTS(m) BIT(4 + (m))
#define DIVIDER_RESTARTS(m) BIT(8 + (m))
#define RX_EMPTY(m) BIT(8 + (m)) /* in FSTAT */
#define TX_FULL(m) BIT(16 + (m))
#define TX_EMPTY(m) BIT(24 + (m))
#define TX_STALLED(m) BIT(24 + (m)) /* in FDEBUG */
enum { FUNCTION_PIO1 = 7 };
/* INOVER of IO_CTRL: a serial port hears a line at rest, whatever the pin does. */
#define DEAF (3u << 16)

/* DS 11.4. A bit lasts eight ticks. The receiver looks 11, 19, .. ticks after it has seen the line fall, up to the stop
 * bit after 75, so that the other one's clock may be 4 % off to either side. Each port has a program of its own, for
 * the frame is part of it. */
#define LASTING(ticks) (((ticks) - 1) << 8) /* 1 to 16 with SIDE, or else 1 to 32 */
#define DRIVEN BIT(12)                      /* the side-set is the direction of the pin */
enum { RECEIVES = 6, LAST = 12, EACH = 16 };

static void write_program(uint32_t m, bool parity, uint32_t stop_bits) {
    uint32_t start = m / 2 * EACH, more = parity;
    const uint32_t program[] = {
        0x80a0,                                   /* pull: the line is free until there is a byte */
        0xe000 | DRIVEN | LASTING(7),             /* set pins, 0 */
        0xe027 | DRIVEN,                          /* set x, 7: nine bits with a parity */
        0x6001 | DRIVEN,                          /* 3: out pins, 1 */
        0x0040 | 3 | DRIVEN | LASTING(7),         /* jmp x--, 3 */
        0xe001 | DRIVEN | LASTING(8 * stop_bits), /* set pins, 1 */
        0x2020 | LASTING(3),                      /* wait 0 pin, 0: up to a tick late */
        0x00c0 | RECEIVES,                        /* jmp pin, 6: that was a spike */
        0xe027 | LASTING(7),                      /* set x, 7: nine bits with a parity */
        0x4001,                                   /* 9: in pins, 1 */
        0x0040 | 9 | LASTING(7),                  /* jmp x--, 9 */
        0x4001,                                   /* in pins, 1: the stop bit, and all is pushed */
        0x20a0,                                   /* wait 1 pin, 0 */
    };
    for (uint32_t n = 0; n <= LAST; n++)
        io_put(PIO_CODE(start + n), program[n] + (n == 2 || n == 8 ? more : n == 4 || n == 7 || n == 10 ? start : 0));
    io_put(PIO_SHIFTCTRL(m + 1), BIT(31) | (9 + more) << 20 | BIT(18) | BIT(16)); /* the lowest bit first */
}

typedef struct {
    uint8_t bytes[HAL_UART_BUFFER];
    volatile uint32_t head; /* bytes that have come in; only the interrupt writes it */
    volatile uint32_t tail; /* bytes that have been fetched */
    volatile uint32_t damaged;
    char parity; /* as in hal_half_format() */
} wire;
static wire wires[2];

/* Of the pins that want to be high while this chip sends */
static hal_pin directions[HAL_SERIAL_PORTS + 2] = {HAL_NO_PIN, HAL_NO_PIN, HAL_NO_PIN, HAL_NO_PIN};

/* The machine that sends; the next one receives. */
static uint32_t sender(hal_half port) {
    return 2 * (port.unit - HAL_SERIAL_PORTS);
}

/* What makes the ones an even number, or an odd one */
static inline uint32_t parity_of(uint32_t byte, char parity) {
    byte ^= byte >> 4;
    return (0x6996u >> (byte & 15) & 1) ^ (parity == 'O');
}

static void fetch(uint32_t i) {
    wire *w = &wires[i];
    while (!(io_get(PIO_FSTAT) & RX_EMPTY(2 * i + 1))) {
        uint32_t word = io_get(PIO_RXF(2 * i + 1)), byte = word >> (w->parity == 'N' ? 23 : 22) & 0xff;
        bool whole = word >> 31 && (w->parity == 'N' || (word >> 30 & 1) == parity_of(byte, w->parity));
        if (!whole) {
            w->damaged++;
        } else if (w->head - w->tail < HAL_UART_BUFFER) {
            w->bytes[w->head % HAL_UART_BUFFER] = (uint8_t)byte;
            w->head++;
        }
    }
}
void PIO1_IRQ_0_IRQHandler(void);
void PIO1_IRQ_0_IRQHandler(void) {
    fetch(0);
    fetch(1);
    io_barrier();
}

/* From the beginning of a byte on */
HAL_IN_RAM static void listen(uint32_t m) {
    io_put(PIO_INSTR(m), m / 2 * EACH + RECEIVES);
    io_set(PIO_CTRL, ENABLED(m) | RESTARTS(m) | DIVIDER_RESTARTS(m));
}

static int wire_init(hal_half port, uint32_t baud) {
    /* 8 bits behind the point; at 1 and more a bit is right to 0.4 %. */
    uint64_t divider = baud ? (32ull * HERTZ + baud / 2) / baud : 0;
    if (divider < 256 || divider >= 65536 * 256)
        return HAL_ERANGE;
    uint32_t tx = sender(port), rx = tx + 1, pin = port.tx;
    uint32_t start = tx / 2 * EACH;
    if (io_get(RESETS_RESET) & BIT(RESET_PIO1))
        block_on(RESET_PIO1);
    uint32_t old = io_irq_off();
    io_clear(PIO_INTE, BIT(rx));
    io_irq_restore(old);
    io_clear(PIO_CTRL, ENABLED(tx) | ENABLED(rx));
    for (uint32_t m = tx; m <= rx; m++) {
        io_put(PIO_CLKDIV(m), (uint32_t)divider << 8);
        io_put(PIO_SHIFTCTRL(m), 0); /* a change of who has the FIFOs empties them */
    }
    write_program(tx, false, 1);
    io_put(PIO_SHIFTCTRL(tx), BIT(30) | BIT(19)); /* all eight words for sending; the lowest bit first */
    io_put(PIO_EXECCTRL(tx), BIT(29) | (start + RECEIVES - 1) << 12 | start << 7);
    io_put(PIO_EXECCTRL(rx), pin << 24 | (start + LAST) << 12 | (start + RECEIVES) << 7);
    io_put(PIO_PINCTRL(tx), 1u << 29 | 1u << 26 | 1u << 20 | pin << 10 | pin << 5 | pin);
    io_put(PIO_PINCTRL(rx), pin << 15);
    io_put(PIO_INSTR(tx), 0xe001); /* set pins, 1, and the side-set frees it */
    io_put(PIO_INSTR(tx), start);
    pin_function(port.tx, FUNCTION_PIO1, PULL_UP);
    wire *w = &wires[port.unit - HAL_SERIAL_PORTS];
    w->head = w->tail = w->damaged = 0;
    w->parity = 'N';
    io_set(PIO_CTRL, ENABLED(tx) | RESTARTS(tx) | DIVIDER_RESTARTS(tx));
    listen(rx);
    irq_enable(IRQ_PIO1_0, FIRST_BUSES);
    old = io_irq_off();
    io_set(PIO_INTE, BIT(rx));
    io_irq_restore(old);
    return HAL_OK;
}

HAL_IN_RAM static void wire_write(uint32_t m, const uint8_t *from, size_t n) {
    char parity = wires[m / 2].parity;
    io_clear(PIO_CTRL, ENABLED(m + 1));
    while (n) {
        if (io_get(PIO_FSTAT) & TX_FULL(m))
            continue;
        uint32_t byte = *from++;
        io_put(PIO_TXF(m), parity == 'N' ? byte : byte | parity_of(byte, parity) << 8);
        n--;
    }
    while (!(io_get(PIO_FSTAT) & TX_EMPTY(m))) {
    }
    /* It has the last byte. The bit comes again as long as the machine waits, which Raspberry Pi's driver of the
     * CYW43 relies on too. */
    io_put(PIO_FDEBUG, TX_STALLED(m));
    while (!(io_get(PIO_FDEBUG) & TX_STALLED(m))) {
    }
    listen(m + 1);
}

int hal_half_init(hal_half port, uint32_t baud, hal_pin direction) {
    if (port.unit >= HAL_SERIAL_PORTS) {
        int result = wire_init(port, baud);
        if (result)
            return result;
    } else if (!uart_divider(baud)) {
        return HAL_ERANGE;
    } else {
        hal_uart_init(port, baud);
    }
    directions[port.unit] = direction;
    if (direction != HAL_NO_PIN) {
        hal_pin_write(direction, false);
        hal_pin_mode(direction, HAL_OUT);
    }
    return HAL_OK;
}

/* hal_pin_write(), which is in the flash */
static inline void turn(hal_pin pin, bool high) {
    if (pin != HAL_NO_PIN)
        io_put(high ? SIO_GPIO_OUT_SET : SIO_GPIO_OUT_CLR, BIT(pin));
}

/* In the RAM: out of the flash it takes 20 us longer the first time, and the answer may follow at once. */
HAL_IN_RAM void hal_half_write(hal_half port, const void *data, size_t n) {
    hal_pin direction = directions[port.unit];
    bool one_wire = port.unit >= HAL_SERIAL_PORTS;
    if (!n)
        return;
    if (!one_wire)
        io_set(IO_CTRL(port.rx), DEAF);
    turn(direction, true);
    if (one_wire) {
        wire_write(sender(port), data, n);
    } else {
        hal_uart_write(port, data, n);
        while (io_get(UART_FR(port.unit == HAL_UART0 ? UART0 : UART1)) & UART_BUSY) {
        }
    }
    turn(direction, false);
    if (!one_wire)
        io_clear(IO_CTRL(port.rx), DEAF);
}

int hal_half_get(hal_half port) {
    if (port.unit < HAL_SERIAL_PORTS)
        return hal_uart_get(port);
    wire *w = &wires[port.unit - HAL_SERIAL_PORTS];
    if (w->tail == w->head)
        return -1;
    uint8_t byte = w->bytes[w->tail % HAL_UART_BUFFER];
    w->tail++;
    return byte;
}

/* Nothing is on its way: hal_half_write() returns when all is out. */
int hal_half_format(hal_half port, char parity, int stop_bits) {
    if (port.unit < HAL_SERIAL_PORTS)
        return hal_uart_format(port, parity, stop_bits);
    uint32_t m = sender(port);
    wire *w = &wires[m / 2];
    bool works = !(io_get(RESETS_RESET) & BIT(RESET_PIO1)) && io_get(PIO_CTRL) & ENABLED(m);
    if ((parity != 'N' && parity != 'E' && parity != 'O') || stop_bits < 1 || stop_bits > 2 || !works)
        return HAL_ERANGE;
    uint32_t old = io_irq_off();
    io_clear(PIO_CTRL, ENABLED(m) | ENABLED(m + 1));
    fetch(m / 2); /* what came in the old frame */
    write_program(m, parity != 'N', (uint32_t)stop_bits);
    w->parity = parity;
    io_set(PIO_CTRL, ENABLED(m));
    listen(m + 1);
    io_irq_restore(old);
    return HAL_OK;
}

uint32_t hal_half_damaged(hal_half port) {
    return port.unit < HAL_SERIAL_PORTS ? hal_uart_damaged(port) : wires[port.unit - HAL_SERIAL_PORTS].damaged;
}
