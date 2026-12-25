/* Songle SRD-05VDC-SL-C, after the sheet of the SRD series, at 20 C. The sheet rates the
 * contact for alternating current only, up to 10 A at 250 V, and gives no separate rating for
 * the normally-closed contact. The limits for direct current (same for NO and NC) are an
 * estimate: those of the HF2150, a larger relay, at half its current. */
#include "nh_model.h"

#define RELAY_PICK_UP 3.75
#define RELAY_DROP_OUT 0.5
#define RELAY_MOST 6.5
#define RELAY_OPERATE (10 * NH_MS)
#define RELAY_RELEASE (10 * NH_MS)
#define RELAY_OHMS 0.1
#define RELAY_AMPS 10
#define RELAY_DC_VOLTS 30
#define RELAY_NC_AMPS RELAY_AMPS /* estimate: sheet names no separate NC rating */
#define RELAY_NC_DC_VOLTS RELAY_DC_VOLTS
#include "model/relay/relay.h"

const nh_model srd = RELAY_MODEL("srd");
