/* Display module HS91L02W2C01: 128 x 32 white pixels and an SSD1306, whose model is that of display/oled-096. After the
 * datasheet of the module, version 1.1. */
#define GLASS_ROWS 32
/* 23 mA typically with all pixels lit, at the contrast 0x8f of its initialization, page 13; its example in C sends
 * 0xff. */
#define WHITE_AMPS 23e-3
#define WHITE_CONTRAST 143
/* The module has 3.3 V as its supply, page 6, and 3 V as the lowest, page 9. That its charge pump wants 3.5 V, page 10,
 * contradicts both. */
#define PUMP_LEAST_1306 3.0
#include "display/oled-096/ssd1306.c"
