/* chip.h - for control.c: what the chip does with the setup of fw/main.c. */
#pragma once

/* s from the middle of the pulses until each current of the setup has been seen */
void chip_sees(double until[3]);
