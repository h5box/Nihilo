/* Driver for modules with an SX1261 or SX1262 in LoRa mode, after DS.SX1261-2.W.APP, revision 1.1, on any
 * six pins. The module switches its antenna with DIO2 and has a crystal. How long and how often one may send
 * is a matter of law and of whoever calls: in the band at 868 MHz mostly 1 % of the time. */
#ifndef SX126X_DRV_H
#define SX126X_DRV_H

#include "spi_hand.h"

typedef enum { SX126X_62K5 = 3, SX126X_125K = 4, SX126X_250K = 5, SX126X_500K = 6 } sx126x_bandwidth;

typedef struct sx126x_settings {
    uint32_t hertz;    /* 863 to 928 MHz */
    uint8_t spreading; /* 7 to 12: each one more reaches further and takes about twice the time */
    uint8_t bandwidth; /* sx126x_bandwidth */
    uint8_t coding;    /* 1 to 4 for 4/5 to 4/8 */
    int8_t dbm;        /* -9 to 22, of an SX1262 */
    bool public;       /* the sync word of LoRaWAN, else that of everybody else */
} sx126x_settings;

typedef struct sx126x {
    spi_hand wires;
    hal_pin reset, busy, dio1;
    sx126x_settings set;
    int16_t rssi; /* dBm, of what was received last */
    int8_t snr;   /* dB */
} sx126x;

/* Fill in `wires`, the pins and `set` first. HAL_ENACK: there is no such chip; HAL_ETIMEOUT: BUSY stays high;
 * HAL_ERANGE: it cannot do these settings; and so all of them. Afterwards it is in standby. */
int sx126x_init(sx126x *s);
/* How long a frame of `size` bytes is on the air, us. */
uint32_t sx126x_airtime_us(const sx126x *s, uint8_t size);
/* Waits until it is out. */
int sx126x_send(sx126x *s, const void *data, uint8_t size);
/* From now on it listens, until something else is asked of it. */
int sx126x_listen(sx126x *s);
/* The bytes of a frame that has come since; 0 for none; HAL_EDATA for a damaged one, which is thrown away. No
 * more than `room` are written, however many it says. Goes on listening. */
int sx126x_received(sx126x *s, void *data, uint8_t room);
/* Remembers everything but what it has received. The next of these functions wakes it up. */
int sx126x_sleep(sx126x *s);

#endif
