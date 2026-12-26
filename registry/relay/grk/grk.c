/* QLRELAY GRK-S-112D, after the sheet of the GRK series, no date printed, at 23 C. At 85 C it takes 9 V to pull in,
 * and 10.6 V when it is warm from 12 V. The table names 30 V as the most that a contact switches, the curve ends at 16
 * V: that counts. Which contact the 25 A are meant for is not said. */
#include "nh_model.h"

#define RELAY_PICK_UP 7.2
#define RELAY_DROP_OUT 1.2
#define RELAY_MOST 15.6
#define RELAY_OPERATE (10 * NH_MS)
#define RELAY_RELEASE (10 * NH_MS)
#define RELAY_OHMS 0.1
#define RELAY_METAL_OHMS 0.003
#define RELAY_AMPS 25
#define RELAY_DC_VOLTS 16
#include "model/relay/relay.h"

const nh_model grk = RELAY_MODEL("grk");
