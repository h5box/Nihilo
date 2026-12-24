/* Driver for the MCP2518FD on any hal.h. It moves the wires itself, so any pins will do. */
#ifndef MCP2518FD_DRV_H
#define MCP2518FD_DRV_H

#include "hal.h"

typedef struct {
    hal_pin cs, sck, sdi, sdo;
} mcp2518fd;

/* EXTENDED: an identifier of 29 bits instead of 11. REMOTE: asks for `length` bytes and brings none.
 * FD: up to 64 bytes. FAST: those of FD at the second rate. */
enum { MCP2518FD_EXTENDED = 1, MCP2518FD_REMOTE = 2, MCP2518FD_FD = 4, MCP2518FD_FAST = 8 };

typedef struct {
    uint32_t id;
    uint8_t flags;
    uint8_t length; /* 0 to 8; with FD also 12, 16, 20, 24, 32, 48 and 64 */
    uint8_t data[64];
} mcp2518fd_frame;

/* What mcp2518fd_state() tells. */
enum { MCP2518FD_WARNING = 1, MCP2518FD_PASSIVE = 2, MCP2518FD_OFF = 4, MCP2518FD_LOST = 8 };

/* Resets the chip and joins the bus. `clock` is the crystal or the clock at OSC1 in hertz; one of 4 MHz is
 * multiplied by ten. `rate` and `fast` are the bits per second of a frame and of the data of FAST ones. All frames
 * that others send are kept, 16 at most. HAL_ERANGE if a rate does not divide the clock, HAL_EDATA if
 * nothing answers, HAL_ETIMEOUT if there is no clock. */
int mcp2518fd_start(const mcp2518fd *d, uint32_t clock, uint32_t rate, uint32_t fast);
/* Puts a frame into the queue of 8, from which the lowest identifier goes first; it is repeated until
 * somebody acknowledges it. HAL_ELATE if the queue is full. */
int mcp2518fd_send(const mcp2518fd *d, const mcp2518fd_frame *f);
/* Takes the oldest frame that has come. HAL_ELATE if there is none. */
int mcp2518fd_receive(const mcp2518fd *d, mcp2518fd_frame *f);
/* Whether a frame still waits to be sent or acknowledged. */
bool mcp2518fd_busy(const mcp2518fd *d);
/* The state of the bus as this chip sees it; LOST: frames have come while 16 were waiting. */
int mcp2518fd_state(const mcp2518fd *d);

#endif
