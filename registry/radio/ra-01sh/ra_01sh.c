/* The SX1262 on Ai-Thinker's Ra-01SH. Its schematic: DIO2 and TXEN are one line, and high it leads the antenna
 * to the amplifier, low to the receiver. */
#define SPI_CS PIN_NSS
#define SX_NRESET PIN_RESET
#define SX_SUPPLY PIN_3V3
/* Of the whole module, page 5; that of the chip is 0.6 mA. */
#define SX_STANDBY_AMPS 1.6e-3
#include "model/sx126x/sx126x.h"

/* What gets through a switch that stands the wrong way. Its type is not named; an estimate. */
#define WRONG_WAY 25

static double sx_antenna(nh_part *p, bool sends) {
    bool to_sender = nh_volts(p, PIN_TXEN) > nh_volts(p, PIN_3V3) / 2;
    if (sends && !to_sender)
        nh_fault(p, "sends while TXEN is low: the antenna is at the receiver; SetDIO2AsRfSwitchCtrl is missing");
    return sends == to_sender ? 0 : WRONG_WAY;
}

SX126X_MODEL(ra_01sh);
