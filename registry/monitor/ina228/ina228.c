/* TI INA228, after the datasheet SLYS021A. */
#define FINE_BITS 4
#define HAS_SUMS 1
#define POWER_SHIFT 14
#define TEMP_BITS 16
#define SHUNT_OFFSET 1e-6
#define BUS_OFFSET 2.5e-3
#define GAIN_ERROR 0.5e-3

#include "monitor/ina228/monitor.h"

MONITOR(ina228);
