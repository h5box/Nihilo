#include "link.h"

/* CRC-8, x^8 + x^2 + x + 1; it starts at 0xff so that a line of zeros is no message. */
uint8_t link_check(const uint8_t *bytes, size_t n) {
    uint8_t crc = 0xff;
    while (n--) {
        crc ^= *bytes++;
        for (int i = 0; i < 8; i++)
            crc = crc & 0x80 ? (uint8_t)(crc << 1 ^ 0x07) : (uint8_t)(crc << 1);
    }
    return crc;
}

bool link_take(link_reader *r, uint8_t byte, uint8_t first, uint8_t length) {
    if (r->have == 0 && byte != first)
        return false;
    r->bytes[r->have++] = byte;
    if (r->have < length)
        return false;
    r->have = 0;
    if (link_check(r->bytes, length - 1u) == r->bytes[length - 1])
        return true;
    /* It began in the middle of a message: go on with the next byte that can be a beginning. */
    for (uint8_t i = 1; i < length; i++) {
        if (r->bytes[i] != first)
            continue;
        for (uint8_t k = i; k < length; k++)
            r->bytes[r->have++] = r->bytes[k];
        break;
    }
    return false;
}

void link_send(hal_uart port, hal_pin talk, uint8_t *bytes, size_t n) {
    bytes[n - 1] = link_check(bytes, n - 1);
    hal_pin_write(talk, true);
    hal_delay_us(20);
    uint32_t began = hal_micros();
    hal_uart_write(port, bytes, n);
    /* The function above does not say whether the last bit is out when it returns. */
    uint32_t takes = (uint32_t)n * 10u * 1000000u / LINK_BAUD + 60u;
    while (hal_micros() - began < takes) {
    }
    hal_pin_write(talk, false);
}
