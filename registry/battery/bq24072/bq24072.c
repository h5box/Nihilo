/* TI BQ24072, SLUS810N, page 12: OUT is held at 0.225 V above the cell. */
#define MODEL bq24072
#define OUT_VOLTS(bat) ((bat) < 3.2 ? 3.4 : (bat) + 0.225)
#define OUT_SHARED(bat) (OUT_VOLTS(bat) - 0.1)
#define TOO_MANY_VOLTS 6.6
#define FEW_ENOUGH_VOLTS 6.49
#include "battery/bq24074/bq24074.c"
