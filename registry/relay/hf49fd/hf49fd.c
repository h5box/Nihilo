/* Hongfa HF49FD/005-1H11, after the sheet of the HF49FD, 2024, revision 1.00, at 23 C. That
 * the coil bears 6.0 V only for a short time is taken as its limit. */
#include "nh_model.h"

#define RELAY_PICK_UP 3.5
#define RELAY_DROP_OUT 0.25
#define RELAY_MOST 6.0
#define RELAY_OPERATE (10 * NH_MS)
#define RELAY_RELEASE (5 * NH_MS)
#define RELAY_OHMS 0.1
#define RELAY_METAL_OHMS 0.005
#define RELAY_AMPS 5
#define RELAY_DC_VOLTS 30
#include "model/relay/relay.h"

const nh_model hf49fd = RELAY_MODEL("hf49fd");
