/* Panasonic ACJ1212, after the sheet ASCTB221E of the CJ relays, December 2021, at 20 C. At 85 C it takes 9 V to pull in.
 * What the contact that opens (NC) switches is meant here for both: 10 A into a resistor at 14 V, where NO has 20 A. */
#include "nh_model.h"

#define RELAY_PICK_UP 7.2
#define RELAY_DROP_OUT 1.0
#define RELAY_MOST 16.0
#define RELAY_OPERATE (10 * NH_MS)
#define RELAY_RELEASE (10 * NH_MS)
#define RELAY_OHMS 0.05
#define RELAY_AMPS 10
#define RELAY_DC_VOLTS 14
#include "model/relay/relay.h"

const nh_model acj1212 = RELAY_MODEL("acj1212");
