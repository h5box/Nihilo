/* What a divider from VREG5 to MODE and ground chooses: the share of VREG5 at MODE, hertz, and the amperes of the lower
 * switch above which no new pulse begins. Written by tools/parts from page 17 of the datasheet. */
#define STEP_DOWN_SUPPLY PIN_VREG5
#define STEP_DOWN_READY 4.25   /* volts there */
#define STEP_DOWN_WAITS 0.0002 /* seconds until it has read them */
// clang-format off
#define STEP_DOWN_MODES { \
    {0.01672, 400000, 11.5}, \
    {0.04762, 400000, 13.8}, \
    {0.1111, 800000, 11.5},  \
    {0.1429, 800000, 13.8},  \
    {0.2032, 1200000, 11.5}, \
    {0.2208, 1200000, 13.8}, \
    {0.2537, 400000, 11.5},  \
    {0.2982, 400000, 13.8},  \
    {0.3592, 800000, 11.5},  \
    {0.3835, 800000, 13.8},  \
    {0.4513, 1200000, 11.5}, \
    {0.5, 1200000, 13.8},    \
}
// clang-format on
#include "model/step-down/buck.c"
