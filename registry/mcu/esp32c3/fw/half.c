/* half.c - serial ports on which one talks at a time (TRM chapter 26). */
#include "hal.h"
#include "hal_half.h"
#include "irq.h"
#include "uart.h"

enum { UNITS = 2, FIFO = 128 };

/* Of the pin that a transceiver wants to see high while this chip sends */
static hal_pin directions[UNITS] = {HAL_NO_PIN, HAL_NO_PIN};

int hal_half_init(hal_half port, uint32_t baud, hal_pin direction) {
    if (port.unit >= UNITS)
        return HAL_ERANGE;
    if (direction != HAL_NO_PIN) {
        hal_pin_write(direction, false);
        hal_pin_mode(direction, HAL_OUT);
    }
    directions[port.unit] = direction;
    int result = uart_open(port.unit, baud);
    if (result)
        return result;
    /* The pull-up helps where the resistor on the board has been forgotten, but not at speed. */
    hal_pin_mode(port.rx, HAL_IN_PULLUP);
    if (port.tx != port.rx)
        hal_pin_output(port.tx, uart_signal(port.unit));
    else
        GPIO_FUNC_OUT_SEL(port.tx) = (uint32_t)uart_signal(port.unit) | OEN_SEL;
    hal_pin_input(port.rx, uart_signal(port.unit));
    return 0;
}

/* While it sends, the receiver hears a line at rest instead of itself. */
void hal_half_write(hal_half port, const void *data, size_t n) {
    const uint8_t *bytes = data;
    int unit = port.unit;
    if (!n || unit >= UNITS)
        return;
    GPIO_FUNC_IN_SEL(uart_signal(unit)) = IN_SEL_HIGH | SIG_IN_SEL;
    if (directions[unit] != HAL_NO_PIN)
        GPIO_OUT_W1TS = BIT(directions[unit]);
    if (port.tx == port.rx)
        GPIO_ENABLE_W1TS = BIT(port.tx);
    UART_INT_CLR(unit) = TX_DONE;
    for (size_t i = 0; i < n; i++) {
        while ((UART_STATUS(unit) >> 16 & 0x3ff) >= FIFO) {
        }
        /* If an interrupt has kept the core away until the FIFO was empty, there was a TX_DONE. */
        UART_INT_CLR(unit) = TX_DONE;
        UART_FIFO(unit) = bytes[i];
    }
    while (!(UART_INT_RAW(unit) & TX_DONE)) {
    }
    if (port.tx == port.rx)
        GPIO_ENABLE_W1TC = BIT(port.tx);
    if (directions[unit] != HAL_NO_PIN)
        GPIO_OUT_W1TC = BIT(directions[unit]);
    GPIO_FUNC_IN_SEL(uart_signal(unit)) = (uint32_t)port.rx | SIG_IN_SEL;
}

int hal_half_get(hal_half port) {
    return port.unit < UNITS ? hal_uart_get((hal_uart){port.tx, port.rx, port.unit}) : -1;
}

int hal_half_format(hal_half port, char parity, int stop_bits) {
    return port.unit < UNITS ? uart_format(port.unit, parity, stop_bits) : HAL_ERANGE;
}

uint32_t hal_half_damaged(hal_half port) {
    return port.unit < UNITS ? hal_uart_damaged((hal_uart){port.tx, port.rx, port.unit}) : 0;
}
