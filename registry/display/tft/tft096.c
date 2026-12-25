/* Wisevision N096-1608TBBIG11-H13. Its sheet does not say where the glass lies in the memory, nor in which order
 * its filters stand, nor whether it wants INVON. The place is the middle, and all of it an estimate. */
#define TFT tft096
#define COLUMNS 80
#define ROWS 160
#define RAM_COLUMNS 132
#define RAM_ROWS 162
#define LEFT 26
#define TOP 1
#define BLUE_FIRST 1
#define NEGATIVE 1
#define WAKES (120 * NH_MS)
#define AWAKE_AMPS 2e-3
#include "st77xx.h"
