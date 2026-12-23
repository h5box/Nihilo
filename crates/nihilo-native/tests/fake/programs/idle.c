/* idle.c - sleeps for good. */
#include "program.h"

static const instruction code[] = {WFI, J(0)};

PROGRAM
