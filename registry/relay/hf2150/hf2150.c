/* Hongfa HF2150-1A-24DE, after the sheet HF2150/HF2151, 2020, revision 1.00, at 23 C. */
#include "nh_model.h"

#define RELAY_PICK_UP 18.0
#define RELAY_DROP_OUT 2.4
#define RELAY_MOST 31.2
#define RELAY_OPERATE (15 * NH_MS)
#define RELAY_RELEASE (10 * NH_MS)
/* Not the 50 mohm of the sheet at 1 A: its curves of the temperature say what heats, in the package. */
#define RELAY_OHMS 0.001
#define RELAY_METAL_OHMS 0.001
#define RELAY_AMPS 20
#define RELAY_DC_VOLTS 30
#include "model/relay/relay.h"

const nh_model hf2150 = RELAY_MODEL("hf2150");
