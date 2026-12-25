/* Driver for modules with an SX1278 in LoRa mode between 410 and 525 MHz, after Semtech's datasheet of the
 * SX1276/77/78/79, revision 4, on any six pins. For modules with the antenna at PA_BOOST. How long, how loud and
 * how often one may send is a matter of law and of whoever calls: between 433.05 and 434.79 MHz most of Europe
 * allows 10 dBm for 10 % of the time. */
#ifndef SX1278_DRV_H
#define SX1278_DRV_H

#include "spi_hand.h"

/* 500 kHz is left out: Semtech's errata have more to do for it. */
typedef enum { SX1278_62K5 = 6, SX1278_125K = 7, SX1278_250K = 8 } sx1278_bandwidth;

typedef struct sx1278_settings {
    uint32_t hertz;    /* 410 to 525 MHz */
    uint8_t spreading; /* 7 to 12: each one more reaches further and takes about twice the time */
    uint8_t bandwidth; /* sx1278_bandwidth */
    uint8_t coding;    /* 1 to 4 for 4/5 to 4/8 */
    int8_t dbm;        /* 2 to 17 */
    bool public;       /* the sync word of LoRaWAN, else that of everybody else */
} sx1278_settings;

typedef struct sx1278 {
    spi_hand wires;
    hal_pin reset, dio0;
    sx1278_settings set;
    int16_t rssi; /* dBm, of what was received last */
    int8_t snr;   /* dB */
} sx1278;

/* Fill in `wires`, the pins and `set` first. Call it 10 ms after power has come or later. HAL_ENACK: there is no
 * such chip; HAL_ERANGE: it cannot do these settings; and so all of them. Afterwards it is in standby. */
int sx1278_init(sx1278 *s);
/* How long a frame of `size` bytes is on the air, us. */
uint32_t sx1278_airtime_us(const sx1278 *s, uint8_t size);
/* Waits until it is out. HAL_ERANGE for a frame of 0 bytes. */
int sx1278_send(sx1278 *s, const void *data, uint8_t size);
/* From now on it listens, until something else is asked of it. */
int sx1278_listen(sx1278 *s);
/* The bytes of a frame that has come since; 0 for none; HAL_EDATA for a damaged one or one without a checksum,
 * which is thrown away. No more than `room` are written, however many it says. Goes on listening. */
int sx1278_received(sx1278 *s, void *data, uint8_t room);
/* Remembers its settings but nothing that it has received. sx1278_send() and sx1278_listen() wake it up. */
int sx1278_sleep(sx1278 *s);

#endif
