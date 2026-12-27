/* m416.c - AT32M416: soc.c has what it is made of. */
#define SOC at32m416
/* The name itself is a macro in front of this file, but not that of its functions. */
#define SOC_(function) at32m416##function
#define SOC_DECLARE() NH_SOC_DECLARE(at32m416)
#define IS_M416 true

#include "soc.c"
