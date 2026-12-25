/* usb_wire.h - the computer at the wires of OTG_FS */
#ifndef USB_WIRE_H
#define USB_WIRE_H

#include "rig.h"

enum { USB_PORT = NH_CHIP_PORT + 11, USB_DP = PIN_PA12, USB_DM = PIN_PA11 };
#include "../bench/usb_wire.h"

#endif
