/* TI BQ24073, SLUS810N, page 12: OUT is held at 4.4 V. */
#define MODEL bq24073
#define OUT_VOLTS(bat) 4.4
#define OUT_SHARED(bat) 4.3
#define TOO_MANY_VOLTS 6.6
#define FEW_ENOUGH_VOLTS 6.49
#include "battery/bq24074/bq24074.c"
