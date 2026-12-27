/* functions.c - which signals the pads of the AT32M412 and M416 can bring out, for pins.c. */

static const function functions[] = {
#include "pads_at32.h"
};
enum { FUNCTIONS = sizeof functions / sizeof *functions };
