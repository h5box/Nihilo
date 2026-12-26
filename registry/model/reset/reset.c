/* The model of monitor/tps3823 for a part that calls its output or its input for a button by another name. */
#include "nh_model.h"

#if !defined PIN_RESET
#if defined PIN_NRESET
#define PIN_RESET PIN_NRESET
#elif defined PIN_RST
#define PIN_RESET PIN_RST
#elif defined PIN_NRST
#define PIN_RESET PIN_NRST
#elif defined PIN_RESETB
#define PIN_RESET PIN_RESETB
#elif defined PIN_OUT
#define PIN_RESET PIN_OUT
#endif
#endif

#if !defined PIN_MR && defined PIN_NMR
#define PIN_MR PIN_NMR
#endif

#include "monitor/tps3823/supervisor.c"
