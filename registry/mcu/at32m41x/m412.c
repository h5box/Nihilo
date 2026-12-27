/* m412.c - AT32M412: soc.c has what it is made of. */
#define SOC at32m412
/* The name itself is a macro in front of this file, but not that of its functions. */
#define SOC_(function) at32m412##function
#define SOC_DECLARE() NH_SOC_DECLARE(at32m412)
#define IS_M416 false

#include "soc.c"
