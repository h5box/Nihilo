/* Trinamic TMC2226-SA (HTSSOP-28), datasheet revision 1.02 (14 May 2019).
 * Electrically identical silicon to TMC2209 in an HTSSOP-28-EP package. */
#include "nh_model.h"
#define PULLED_DOWN PIN_MS1, PIN_MS2, PIN_DIR, PIN_SPREAD, PIN_STDBY
#define VERSION 0x21u
#define PIN_MS1 PIN_MS1_AD0
#define PIN_MS2 PIN_MS2_AD1
#define MICROSTEPS                                                                                                     \
    { 8, 32, 64, 16 }
#define ADDRESS(p) (nh_level(p, PIN_MS2) << 1 | nh_level(p, PIN_MS1))
#define SPREADS(p) nh_level(p, PIN_SPREAD)
#define ASLEEP(p) nh_level(p, PIN_STDBY)
#define STALLS true
/* StallGuard's number falls with the load, as in figure 11.1: 400 without and 100 at the stall. */
#define LOAD(p) ((uint32_t)(400 - 300 * nh_stimulus(p, STIM_LOAD)) & ~1u)
#include "motor-driver/trinamic/tmc220x.c"
