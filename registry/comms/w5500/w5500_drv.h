/* TCP over a W5500, WIZnet's datasheet 1.1.0. Nothing here waits for the other side of the cable: each call does
 * what is possible now and says what came of it. */
#ifndef W5500_DRV_H
#define W5500_DRV_H

#include "spi_hand.h"

typedef struct w5500_chip {
    spi_hand wires; /* mode 0 */
    hal_pin reset;
    uint8_t mac[6]; /* its own, nobody else in the network has the same */
    uint8_t ip[4], mask[4], gateway[4];
} w5500_chip;

typedef enum {
    W5500_CLOSED,  /* also after the other side has refused, or has not answered */
    W5500_WAITING, /* for a caller, an answer, or the end */
    W5500_OPEN,
    W5500_ENDED, /* the other side has: what has come can still be read, then w5500_close() */
} w5500_at;

/* Resets it and says who it is; 2 ms. HAL_ENACK: that is no W5500. All connections are gone afterwards. */
int w5500_start(w5500_chip *d);
/* Whether the cable leads to something that is on. Some seconds pass after both. */
bool w5500_link(w5500_chip *d);

/* Sockets are 0 to 7. Each has 2 KiB for what goes out and 2 KiB for what comes in. */
/* Both ways of opening one start the chip again first if it has forgotten its addresses, which a dip of its supply
 * does: 3 ms, and what other sockets had is gone in it anyway. */
/* Waits for one caller at `port`; for the next one, after the end, it takes this again. */
int w5500_listen(w5500_chip *d, int socket, uint16_t port);
/* Calls. w5500_state() tells how it went; if nobody has the address, 1.8 s later. */
int w5500_connect(w5500_chip *d, int socket, const uint8_t ip[4], uint16_t port);
w5500_at w5500_state(w5500_chip *d, int socket);
/* How many of the n bytes it has taken; 0 while the last ones are still under way. HAL_ENACK: not open. */
int w5500_send(w5500_chip *d, int socket, const void *bytes, size_t n);
/* How many bytes have come, no more than n; 0 for none. */
int w5500_receive(w5500_chip *d, int socket, void *bytes, size_t n);
/* Ends the connection properly: the other side gets what is under way. */
void w5500_close(w5500_chip *d, int socket);

#endif
