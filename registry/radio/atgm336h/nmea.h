/* Reads what satellite receivers say in NMEA 0183: position, time, speed. Takes the bytes of
 * a serial port one by one and knows no hardware. */
#ifndef NMEA_H
#define NMEA_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    int32_t latitude_e7, longitude_e7; /* degrees, 1e-7; north and east are positive */
    int32_t altitude_cm;               /* above the sea */
    uint32_t speed_mm_s;
    uint16_t course_centideg; /* from north, clockwise */
    uint8_t satellites;
    bool fix; /* what stands above is of now, or of the last fix */
    uint16_t year;
    uint8_t month, day, hour, minute, second; /* UTC; year 0: not known yet */
} nmea_place;

typedef struct {
    nmea_place place;
    uint32_t good, bad; /* sentences with a right and with a wrong checksum */
    char text[84];      /* a sentence has 82 characters at most */
    uint8_t length;     /* 0: waits for the next one */
} nmea;

/* Zero an `nmea` before the first byte. True if this byte ended an RMC or GGA sentence that
 * was right: then `place` is new. */
bool nmea_take(nmea *n, char byte);

#endif
