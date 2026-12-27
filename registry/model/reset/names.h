/* The names that makers give to the output and to the input for a button. */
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
