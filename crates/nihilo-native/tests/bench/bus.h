/* bus.h - an I2C bus around the chip: wires that take their time to rise, a target, and an
 * instrument that decodes and measures. Written from the I2C specification (NXP UM10204),
 * without a look at the model. rig.h is that of the chip under test. */
#ifndef BUS_H
#define BUS_H

#include "rig.h"

/* Connects two pins to a bus on which nobody else is yet. A line is high `rise` after everybody
 * has let it go. */
void bus_connect(int scl, int sda, nh_time rise);
/* Gives one of the lines another time to rise. */
void bus_rises(int line, nh_time rise);

/* One of the devices outside, 0 to 7, pulls a line low or lets it go. The target is number 7. */
enum { BUS_SCL, BUS_SDA };
void bus_pull(int device, int line, bool low);
bool bus_level(int line);

/* The target. Bytes it gets go to `taken`, those it gives come from `gives`; both start at
 * the first byte after each START. */
typedef struct bus_target {
    uint8_t address; /* 7 bits */
    bool gone;       /* it does not react any more, and holds nothing */
    int accepts;     /* data bytes it acknowledges; negative for all */
    nh_time delay;   /* from the fall of SCL until it moves SDA */
    nh_time stretch; /* so long it holds SCL low after each byte */
    uint8_t taken[256], gives[256];
    int count; /* data bytes since the last START */
} bus_target;
extern bus_target target;
/* A target that acknowledges everything at `address`. */
void bus_target_at(uint8_t address);

/* What has been on the bus since `from`, like "S 88+ 2c+ 06- P". */
const char *bus_text(nh_time from);
/* Ends the test if it was something else. */
void bus_saw(nh_time from, const char *want);

/* The shortest times since `from`, in nanoseconds; 1e9 for one that did not occur. */
typedef struct bus_times {
    double low, high, period;             /* of SCL */
    double start_hold, start_setup, stop; /* after a START; before a repeated one; before a STOP */
    double gap;                           /* between a STOP and the next START */
    double setup, hold;                   /* of SDA about the pulse of SCL */
} bus_times;
bus_times bus_measure(nh_time from);
/* Ends the test if anything is shorter than the specification allows at 100 or 400 kHz. The
 * hold time is not checked. */
void bus_check(nh_time from, int khz);

#endif
