/* Wisevision N114-2413THBIG01-H13. Its sheet does not say where the glass lies in the memory, nor in which order
 * its filters stand, nor whether it wants INVON. The place is the middle, and all of it an estimate. */
#define TFT tft114
#define COLUMNS 135
#define ROWS 240
#define RAM_COLUMNS 240
#define RAM_ROWS 320
#define LEFT 52
#define TOP 40
#define BLUE_FIRST 0
#define NEGATIVE 1
#define WAKES (5 * NH_MS)
#define AWAKE_AMPS 8e-3
#include "st77xx.h"
