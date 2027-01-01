/* uart.c - both serial ports (TRM chapter 26). */
#include "uart.h"

#include "hal.h"
#include "irq.h"

enum { UNITS = 2, FIFO = 128 };

/* One byte of the buffer stays free, so that full and empty differ. */
static struct {
    volatile uint16_t head, tail;
    volatile uint32_t damaged;
    uint8_t bytes[HAL_UART_BUFFER];
    bool stopped; /* by hal_uart_stop() */
} received[UNITS];

static void receive(int n) {
    /* A damaged byte does not get into the FIFO (ERR_WR_MASK), it only leaves a flag. */
    uint32_t damaged = UART_INT_RAW(n) & (PARITY_ERR | FRM_ERR);
    UART_INT_CLR(n) = RXFIFO_FULL | RXFIFO_TOUT | damaged;
    if (damaged)
        received[n].damaged++;
    while (UART_STATUS(n) & 0x3ff) {
        uint8_t byte = (uint8_t)UART_FIFO(n);
        uint16_t next = (uint16_t)((received[n].head + 1) % HAL_UART_BUFFER);
        if (next == received[n].tail)
            continue;
        received[n].bytes[received[n].head] = byte;
        received[n].head = next;
    }
}

static void on_uart0(void) {
    receive(0);
}
static void on_uart1(void) {
    receive(1);
}

/* Makes the settings known to the half of the unit that has a clock of its own, TRM 26.5.1.1. */
static void update(int n) {
    UART_ID(n) &= ~UPDATE_CTRL;
    UART_ID(n) |= REG_UPDATE;
    while (UART_ID(n) & REG_UPDATE) {
    }
}

/* What is on its way goes out first. That may be the last of the greeting of the ROM, which does not wait for it. */
static void flush(int n) {
    uint32_t bits = n ? PERIP_UART1 : PERIP_UART0;
    if ((SYSTEM_PERIP_CLK_EN0 & bits) && !(SYSTEM_PERIP_RST_EN0 & bits))
        while ((UART_STATUS(n) >> 16 & 0x3ff) || (UART_FSM_STATUS(n) & ST_UTX_OUT)) {
        }
}

int uart_open(int n, uint32_t baud) {
    /* From the crystal, 40 MHz. The divider of the bits has 12 bits before the point, so slow
     * lines need another one in front of it. */
    if (baud < 40 || baud > 5000000)
        return HAL_ERANGE;
    uint32_t before = 40000000 / baud / 4096 + 1;
    uint32_t sixteenths = (uint32_t)((16ull * 40000000 / before + baud / 2) / baud);

    flush(n);
    uint32_t bits = n ? PERIP_UART1 : PERIP_UART0;
    CPU_INT_ENABLE &= ~BIT(IRQ_UART0 + n);
    received[n].head = received[n].tail = 0;
    received[n].damaged = 0;
    received[n].stopped = false;

    /* TRM 26.4.1: the core of the unit has to be in reset as well. */
    SYSTEM_PERIP_CLK_EN0 |= PERIP_UART_MEM | bits;
    SYSTEM_PERIP_RST_EN0 &= ~(PERIP_UART_MEM | bits);
    UART_CLK_CONF(n) |= RST_CORE;
    hal_unit_on(bits);
    UART_CLK_CONF(n) &= ~RST_CORE;
    update(n);

    UART_CLK_CONF(n) = (before - 1) << 12 | SCLK_SEL_XTAL | SCLK_EN | TX_SCLK_EN | RX_SCLK_EN;
    UART_CLKDIV(n) = sixteenths / 16 | sixteenths % 16 << 20;
    /* A frame may follow the one before at once. Bytes with a broken frame do not count. */
    UART_IDLE_CONF(n) = 0x100;
    UART_CONF0(n) = BIT_NUM_8 | STOP_BIT_NUM_1 | ERR_WR_MASK | MEM_CLK_EN | RXFIFO_RST | TXFIFO_RST;
    UART_CONF0(n) = BIT_NUM_8 | STOP_BIT_NUM_1 | ERR_WR_MASK | MEM_CLK_EN;
    /* An interrupt when 64 bytes have come, or when nothing has for the time of two. */
    UART_CONF1(n) = 63 | RX_TOUT_EN;
    UART_MEM_CONF(n) = 1u << 1 | 1u << 4 | 20u << 16;
    update(n);

    UART_INT_CLR(n) = ~0u;
    UART_INT_ENA(n) = RXFIFO_FULL | RXFIFO_TOUT | PARITY_ERR | FRM_ERR;
    hal_irq(IRQ_UART0 + n, n ? SOURCE_UART1 : SOURCE_UART0, n ? on_uart1 : on_uart0);
    return 0;
}

void hal_uart_init(hal_uart port, uint32_t baud) {
    if (port.unit >= UNITS || uart_open(port.unit, baud))
        return;
    hal_pin_output(port.tx, uart_signal(port.unit));
    IO_MUX_GPIO(port.tx) &= ~FUN_WPD; /* hal_uart_stop() has left it there */
    IO_MUX_GPIO(port.rx) = (IO_MUX_GPIO(port.rx) & ~FUN_WPD) | FUN_WPU;
    hal_pin_input(port.rx, uart_signal(port.unit));
}

static bool is_open(int n) {
    return UART_INT_ENA(n) & RXFIFO_FULL;
}

void hal_uart_write(hal_uart port, const void *data, size_t n) {
    const uint8_t *bytes = data;
    /* One that nobody has opened yet is as the ROM has left it: port 0 sends, 115200 baud, with its usual pin. */
    if (port.unit >= UNITS || received[port.unit].stopped)
        return;
    for (size_t i = 0; i < n; i++) {
        while ((UART_STATUS(port.unit) >> 16 & 0x3ff) >= FIFO) {
        }
        UART_FIFO(port.unit) = bytes[i];
    }
}

void hal_uart_puts(hal_uart port, const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    hal_uart_write(port, text, n);
}

int hal_uart_get(hal_uart port) {
    int n = port.unit;
    uint16_t tail = received[n].tail;
    if (tail == received[n].head)
        return -1;
    uint8_t byte = received[n].bytes[tail];
    received[n].tail = (uint16_t)((tail + 1) % HAL_UART_BUFFER);
    return byte;
}

uint32_t hal_uart_damaged(hal_uart port) {
    return received[port.unit].damaged;
}

int uart_format(int n, char parity, int stop_bits) {
    if ((parity != 'N' && parity != 'E' && parity != 'O') || stop_bits < 1 || stop_bits > 2 || !is_open(n))
        return HAL_ERANGE;
    while ((UART_STATUS(n) >> 16 & 0x3ff) || (UART_FSM_STATUS(n) & ST_UTX_OUT)) {
    }
    UART_CONF0(n) = BIT_NUM_8 | (stop_bits == 2 ? STOP_BIT_NUM_2 : STOP_BIT_NUM_1) | ERR_WR_MASK | MEM_CLK_EN |
                    (parity == 'N' ? 0 : PARITY_EN) | (parity == 'O' ? PARITY_ODD : 0);
    update(n);
    return 0;
}

int hal_uart_format(hal_uart port, char parity, int stop_bits) {
    return port.unit < UNITS ? uart_format(port.unit, parity, stop_bits) : HAL_ERANGE;
}

void hal_uart_stop(hal_uart port) {
    int n = port.unit;
    if (n >= UNITS)
        return;
    flush(n);
    hal_pin_mode(port.tx, HAL_IN_PULLDOWN);
    hal_pin_mode(port.rx, HAL_IN_PULLDOWN);
    uint32_t before = hal_irq_off();
    if (is_open(n))
        receive(n); /* what has come in */
    received[n].stopped = true;
    UART_INT_ENA(n) = 0;
    hal_irq_on(before);
}
