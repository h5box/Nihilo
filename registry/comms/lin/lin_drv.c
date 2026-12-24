#include "lin_drv.h"

static uint8_t checksum(const lin_bus *b, uint8_t id, const uint8_t *data, size_t n) {
    /* Diagnostic frames have the old one always. */
    uint32_t sum = b->classic || id >= 60 ? 0 : lin_protected(id);
    while (n--)
        sum += *data++;
    /* A carry is added again. */
    while (sum > 0xff)
        sum = (sum & 0xff) + (sum >> 8);
    return (uint8_t)~sum;
}

static int hear(const lin_bus *b, uint32_t patience_ms) {
    uint32_t start = hal_millis();
    int c;
    while ((c = hal_uart_get(b->port)) < 0) {
        if (hal_millis() - start > patience_ms)
            return HAL_ETIMEOUT;
        hal_idle();
    }
    return c;
}

/* Sends and compares what comes back. */
static int say(const lin_bus *b, uint8_t byte) {
    hal_uart_write(b->port, &byte, 1);
    /* Two characters, and the millisecond that has begun. */
    int c = hear(b, 2 + 20000 / b->baud);
    return c == byte ? 0 : HAL_EBUS;
}

static int header(const lin_bus *b, uint8_t id) {
    /* A zero at two thirds of the rate is low for 13.5 bits and high for 1.5: 13 and 1 are asked for. */
    static const uint8_t zero = 0;
    hal_uart_init(b->port, b->baud * 2 / 3);
    hal_uart_write(b->port, &zero, 1);
    hal_uart_init(b->port, b->baud);
    while (hal_uart_get(b->port) >= 0)
        ;
    int e = say(b, 0x55);
    return e ? e : say(b, lin_protected(id));
}

void lin_start(const lin_bus *b) {
    hal_uart_init(b->port, b->baud);
}

uint8_t lin_protected(uint8_t id) {
    uint32_t p0 = id ^ id >> 1 ^ id >> 2 ^ id >> 4, p1 = ~(id >> 1 ^ id >> 3 ^ id >> 4 ^ id >> 5);
    return (uint8_t)((id & 0x3f) | (p0 & 1) << 6 | (p1 & 1) << 7);
}

int lin_send(const lin_bus *b, uint8_t id, const uint8_t *data, size_t n) {
    if (id > 63 || !n || n > 8)
        return HAL_ERANGE;
    int e = header(b, id);
    for (size_t i = 0; !e && i < n; i++)
        e = say(b, data[i]);
    return e ? e : say(b, checksum(b, id, data, n));
}

int lin_ask(const lin_bus *b, uint8_t id, uint8_t *data, size_t n, uint32_t patience_ms) {
    if (id > 63 || !n || n > 8)
        return HAL_ERANGE;
    int e = header(b, id), c = 0;
    if (e)
        return e;
    for (size_t i = 0; i <= n; i++) {
        c = hear(b, patience_ms);
        if (c < 0)
            return c;
        if (i < n)
            data[i] = (uint8_t)c;
    }
    return c == checksum(b, id, data, n) ? 0 : HAL_EDATA;
}
