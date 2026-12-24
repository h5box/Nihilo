/* The master of a LIN bus on any hal.h whose UART hears what it sends, as it does behind a transceiver.
 * All return 0 or a negative HAL_E* code. */
#ifndef LIN_DRV_H
#define LIN_DRV_H

#include "hal.h"

typedef struct lin_bus {
    hal_uart port;
    uint32_t baud; /* up to 20000 */
    bool classic;  /* the checksum of LIN 1.x, which leaves out the identifier */
} lin_bus;

/* Sets the rate; the transceiver has to be awake and may need a moment for it. */
void lin_start(const lin_bus *b);
/* The identifier, 0 to 63, with its two parity bits. */
uint8_t lin_protected(uint8_t id);
/* Sends a frame of 1 to 8 bytes. HAL_EBUS: the wire did not say what was sent, so that somebody else talks,
 * the wire is short or the transceiver sleeps. */
int lin_send(const lin_bus *b, uint8_t id, const uint8_t *data, size_t n);
/* Asks for the frame with this identifier. HAL_ETIMEOUT: nobody has answered within `patience_ms`;
 * HAL_EDATA: the checksum is wrong, and `data` holds what came. */
int lin_ask(const lin_bus *b, uint8_t id, uint8_t *data, size_t n, uint32_t patience_ms);

#endif
