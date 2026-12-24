/* Trinamic TMC2208, datasheet revision 1.02. */
#include "nh_model.h"
#define RON 0.285
#define PULLED_DOWN PIN_MS1, PIN_MS2, PIN_DIR
#define VERSION 0x20u
#define MICROSTEPS                                                                                                     \
    { 8, 2, 4, 16 }
#define ADDRESS(p) 0
#define SPREADS(p) 0
#define ASLEEP(p) false
#define STALLS false
#define LOAD(p) 0
#include "tmc220x.c"
