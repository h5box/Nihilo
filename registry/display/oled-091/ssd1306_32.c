/* Display module HS91L02W2C01: 128 x 32 white pixels and an SSD1306 (its datasheet of 10 April 2025, version 1.1,
 * drawing of 2020). The glass hangs at COM0 to COM31, one half of the COM pins, as the 0xda of its maker's example
 * says. */
#define GLASS_ROWS 32
/* Page 10: 23 mA with all pixels lit, at the contrast of page 13. */
#define WHITE_AMPS 23e-3
#define WHITE_CONTRAST 0x8f
#include "display/oled-096/ssd1306.c"
