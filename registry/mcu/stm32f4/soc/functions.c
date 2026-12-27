/* functions.c - which signals the pads of the STM32F405 can bring out, for pins.c. */

static const function functions[] = {
#include "pads_f405.h"
};
enum { FUNCTIONS = sizeof functions / sizeof *functions };
