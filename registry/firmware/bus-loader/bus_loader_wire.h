/* bus_loader_wire.h - what bus_loader.h and bus_update.h say to each other on the bus.
 *
 * Extended identifiers, frames of CAN FD, numbers with their lowest byte first. The hub asks, a node
 * answers; a node never speaks by itself. The identifiers are high, so anything else on the bus goes first
 * whose identifier is lower.
 *
 *     hub to node   0x1c000000 | serial    serial 0 is for all of them
 *     node to hub   0x1d000000 | serial
 *
 * The first byte says what a frame is. The second of a request is LOADER_PROTOCOL as the hub knows it, the fourth of
 * STATUS as whoever answers knows it. A loader is never written again, so boards with an old one stay for ever: what
 * every later protocol keeps are the identifiers, HELLO, ENTER and all of STATUS, to which something can be added from
 * byte 56 on. By these a hub finds out how the loader wants to be spoken to, once it has answered with LOADER_RUNS: a
 * program may have been built with a later protocol than the loader that starts it. A loader does nothing that it is
 * asked in another protocol than its own, and says LOADER_OTHER_PROTOCOL; to DATA it says nothing then.
 *
 * Behind that, from byte 4 on:
 *
 *     HELLO     nothing. The answer is STATUS.
 *     ENTER     nothing. A program gives way to the loader, which answers with STATUS.
 *     BEGIN     length, checksum, version, names: the first bytes of the image that is to come. The answer
 *               says at which byte it is to begin: not at 0 if a part of this very image is there.
 *     DATA      offset, 56 bytes; at the end of the image fewer count. STATUS follows on every eighth
 *               frame, on the last, and on one that does not follow the one before.
 *     INSTALL   nothing. The image is checked and takes the place of the program: up to 3 seconds.
 *     START     nothing. The program starts.
 *     STATUS    loader_status
 */
#ifndef BUS_LOADER_WIRE_H
#define BUS_LOADER_WIRE_H

#include "hal_can.h"

#define LOADER_TO_NODE 0x1c000000u
#define LOADER_FROM_NODE 0x1d000000u
#define LOADER_SERIAL 0x00ffffffu

enum { LOADER_HELLO = 1, LOADER_ENTER, LOADER_BEGIN, LOADER_DATA, LOADER_INSTALL, LOADER_START, LOADER_STATUS = 0x81 };
/* Rises when BEGIN, DATA, INSTALL or START become something else. */
enum { LOADER_PROTOCOL = 1 };
enum { LOADER_CHUNK = 56, LOADER_WINDOW = 8 };

/* What an image begins with. The checksum, CRC-32 of IEEE 802.3, is over everything behind it; it and the
 * length are put in when the program is built. */
#define LOADER_MAGIC 0x4c53484eu /* NHSL */
/* Whom a program is for, with zeros behind both. */
typedef struct loader_names {
    char board[24], chip[16];
} loader_names;
enum { LOADER_NAMES = sizeof(loader_names) };
typedef struct loader_head {
    uint32_t magic, crc, bytes, version;
    loader_names is_for;
} loader_head;

typedef enum {
    LOADER_FINE,
    LOADER_WRONG_BOARD, /* the image is for another device or chip */
    LOADER_TOO_LARGE,
    LOADER_DAMAGED,    /* the image does not have the checksum that it says */
    LOADER_INCOMPLETE, /* INSTALL came before the end */
    LOADER_FLASH_BAD,  /* the flash does not hold what was written */
    LOADER_OTHER_PROTOCOL,
} loader_error;

enum {
    LOADER_RUNS = 1,  /* the loader answers, not the program */
    LOADER_SOUND = 2, /* there is a whole program; version and crc are its own */
    LOADER_HUNG = 4,  /* the last program has failed before it said that it is well */
};
typedef struct loader_status {
    uint8_t flags, error; /* what the last request came to */
    uint8_t protocol;     /* of the one that answers */
    uint32_t next;        /* bytes of the new image that are there */
    uint32_t version, crc;
    loader_names is_for;
} loader_status;

#endif
