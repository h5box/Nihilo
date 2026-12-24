/* Driver for the MCP2515 on any hal.h. It moves the wires itself, so any pins will do. */
#ifndef MCP2515_DRV_H
#define MCP2515_DRV_H

#include "hal.h"

typedef struct {
    hal_pin cs, sck, si, so;
    uint8_t next; /* for the driver: the buffer that is read first when both are full */
} mcp2515;

/* EXTENDED: an identifier of 29 bits instead of 11. REMOTE: asks for `length` bytes and brings none. */
enum { MCP2515_EXTENDED = 1, MCP2515_REMOTE = 2 };

typedef struct {
    uint32_t id;
    uint8_t flags;
    uint8_t length; /* 0 to 8 */
    uint8_t data[8];
} mcp2515_frame;

/* What mcp2515_state() tells. */
enum { MCP2515_WARNING = 1, MCP2515_PASSIVE = 2, MCP2515_OFF = 4, MCP2515_LOST = 8 };

/* Resets the chip and joins the bus; the pin RESET has to be high. `clock` is the crystal or the clock at OSC1
 * in hertz, `rate` the bits per second. All frames that others send are kept, two at most. HAL_ERANGE if the
 * rate does not divide the clock into 8 to 20 parts, HAL_EDATA if nothing answers. */
int mcp2515_start(mcp2515 *d, uint32_t clock, uint32_t rate);
/* Hands over a frame, which is repeated until somebody acknowledges it. Frames leave in the order in which they
 * were handed over, so between one and three of them can wait. HAL_ELATE if there is no room. */
int mcp2515_send(const mcp2515 *d, const mcp2515_frame *f);
/* Takes the oldest frame that has come. HAL_ELATE if there is none. */
int mcp2515_receive(mcp2515 *d, mcp2515_frame *f);
/* Whether a frame still waits to be sent or acknowledged. */
bool mcp2515_busy(const mcp2515 *d);
/* The state of the bus as this chip sees it; LOST: frames have come while two were waiting. */
int mcp2515_state(const mcp2515 *d);

#endif
