/* uart.h - what uart.c has for half.c. */
#ifndef UART_H
#define UART_H

#include "esp32c3.h"

/* Gives a unit its speed and starts it, with no pin yet. 0, or HAL_ERANGE. */
int uart_open(int n, uint32_t baud);

/* The number of the outgoing and of the incoming signal of a unit in the GPIO matrix */
static inline int uart_signal(int n) {
    return n ? SIGNAL_U1TXD : SIGNAL_U0TXD;
}

#endif
