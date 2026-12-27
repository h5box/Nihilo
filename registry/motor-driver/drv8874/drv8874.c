/* TI DRV8874: the DRV8876 with larger transistors. Pages 5 and 6 of its document. */
#define MIRROR 450e-6
#define TRIP_AMPS 10.0
#define DELAY (400 * NH_NS)
#define DEAD (100 * NH_NS)
#define BLANK (1700 * NH_NS) /* 1.1 us, and 0.6 us of the deglitch time */
#define MODEL drv8874_model
#include "motor-driver/h-bridge/drv8876.c"
