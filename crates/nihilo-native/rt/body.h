/* body.h - what src/body.rs writes about the bodies of a machine. */
#ifndef NH_BODY_H
#define NH_BODY_H

#include "nh_bodies.h"

/* The shaft of a motor: a net on which parts turn, and the link whose joint it moves. */
typedef struct nh_drive_info {
    int link, net;
} nh_drive_info;

/* A shaft that a joint takes along, such as that of a sensor behind the gear. */
typedef struct nh_turned_info {
    int link, net;
    double ratio, zero; /* rad for one rad or m of the joint; rad, when that is at 0 */
} nh_turned_info;

extern const nh_machine nh_moving;
extern const int nh_drive_count;
extern const nh_drive_info nh_drives[]; /* with an entry behind them that is not counted */
extern const int nh_turned_count;
extern const nh_turned_info nh_turned[]; /* likewise */

#endif
