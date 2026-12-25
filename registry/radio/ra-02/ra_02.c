/* The SX1278 on Ai-Thinker's Ra-02. Its schematic: the antenna is at PA_BOOST and at the receiver of the lower
 * bands, behind a switch that the chip turns around by itself, with a line of its own that is on no pad. */
#define SPI_CS PIN_NSS
#define SI_NRESET PIN_RESET
#define SI_SUPPLY PIN_3V3
#define SI_PA_HP 1
#include "model/sx1278/sx1278.h"

SX1278_MODEL(ra_02);
