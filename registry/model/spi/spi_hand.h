/* SPI with any four pins, moved one by one: for chips without a controller, and for parts that
 * are asked rarely. A bit takes 2 us and what the processor needs for it. */
#ifndef SPI_HAND_H
#define SPI_HAND_H

#include "hal.h"

typedef struct spi_hand {
    hal_pin cs, sck, mosi, miso;
    bool no_mosi;    /* the part only sends, and there is no such pin */
    bool rests_high; /* modes 2 and 3 */
    bool second;     /* bits are taken at the second edge of the clock: modes 1 and 3 */
} spi_hand;

/* CS is high before anything else happens. */
void spi_hand_init(const spi_hand *s);
/* As hal_spi_exchange(): without `out` it sends zeros, without `in` it drops what comes. */
void spi_hand_exchange(const spi_hand *s, const uint8_t *out, uint8_t *in, size_t n);
/* The same behind a head whose answer nobody needs, all while CS is low. */
void spi_hand_exchange_two(const spi_hand *s, const uint8_t *head, size_t n, const uint8_t *out, uint8_t *in, size_t m);

#endif
