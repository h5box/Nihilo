/* TI INA237, after the datasheet SBOSA20A. */
#define FINE_BITS 0
#define HAS_SUMS 0
#define POWER_SHIFT 6
#define TEMP_BITS 12
#define SHUNT_OFFSET 50e-6
#define BUS_OFFSET 5e-3
#define GAIN_ERROR 3e-3

#include "monitor/ina228/monitor.h"

MONITOR(ina237);
