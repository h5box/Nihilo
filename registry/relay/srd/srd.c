/* Songle SRD-05VDC-SL-C, after the sheet of the SRD series, at 20 C. The sheet rates the
 * contact for alternating current only, up to 10 A at 250 V. The limits for direct current
 * are an estimate: those of the HF2150, a larger relay, at half its current. */
#include "nh_model.h"

#define RELAY_PICK_UP 3.75
#define RELAY_DROP_OUT 0.5
#define RELAY_MOST 6.5
#define RELAY_OPERATE (10 * NH_MS)
#define RELAY_RELEASE (10 * NH_MS)
#define RELAY_OHMS 0.1
#define RELAY_METAL_OHMS 0.005
#define RELAY_AMPS 10
#define RELAY_DC_VOLTS 30
#include "model/relay/relay.h"

const nh_model srd = RELAY_MODEL("srd");
