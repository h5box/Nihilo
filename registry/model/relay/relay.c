/* A relay whose numbers are params of its part: `pull-in`, `drop-out` and `coil-most` in volts, `operate` and `release`
 * in seconds, `closed-ohms` and `metal-ohms`, `breaks` in amperes and `breaks-volts`. relay.h says what they mean. With
 * two poles the pins of the first are COM1, NO1 and NC1. */
#define RELAY_PICK_UP nh_param(p, PARAM_PULL_IN)
#define RELAY_DROP_OUT nh_param(p, PARAM_DROP_OUT)
#define RELAY_MOST nh_param(p, PARAM_COIL_MOST)
#define RELAY_OPERATE ((nh_time)(nh_param(p, PARAM_OPERATE) * 1e3 * NH_MS))
#define RELAY_RELEASE ((nh_time)(nh_param(p, PARAM_RELEASE) * 1e3 * NH_MS))
#define RELAY_OHMS nh_param(p, PARAM_CLOSED_OHMS)
#define RELAY_METAL_OHMS nh_param(p, PARAM_METAL_OHMS)
#define RELAY_AMPS nh_param(p, PARAM_BREAKS)
#define RELAY_DC_VOLTS nh_param(p, PARAM_BREAKS_VOLTS)
#ifdef PIN_COM1
#define PIN_COM PIN_COM1
#define PIN_NO PIN_NO1
#ifdef PIN_NC1
#define PIN_NC PIN_NC1
#endif
#endif
#include "relay.h"

const nh_model relay_model = RELAY_MODEL("relay");
