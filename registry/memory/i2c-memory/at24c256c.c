/* AT24C256C, 8568E. It acknowledges what it does not write; the document does not say so: an
 * assumption after the relatives of this chip. */
#define BYTES 32768
#define PAGE 64
#define POINTER 2
#define DIALECT MUTE
#define PROTECT PIN_WP
#define A0 PIN_A0
#define A1 PIN_A1
#define A2 PIN_A2
#define POWER PIN_VCC
#define MODEL at24c256c
#include "i2c_memory.h"
