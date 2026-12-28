/* Made by tools/glyphs.py */
#ifndef GLYPHS_H
#define GLYPHS_H
#include <stdint.h>
#define NUM_COLUMNS 21
enum { NUM_DOT = 10, NUM_MINUS, NUM_C, NUM_PERCENT, NUM_DEGREE };
#define ASCII12_CHARS "CO2pm013456789!:"
/* Characters of the words in screen.c, by their place in the tables. */
enum han12 {
    S_4E0D,
    S_4E2D,
    S_4E86,
    S_4F20,
    S_51C6,
    S_5206,
    S_5668,
    S_574F,
    S_5907,
    S_597D,
    S_5EA6,
    S_5F00,
    S_5FEB,
    S_611F,
    S_662F,
    S_6C14,
    S_6E29,
    S_6E7F,
    S_706D,
    S_706F,
    S_7A7A,
    S_7A97,
    S_8BE5
};
enum han24 { L_4E2D, L_4E86, L_4F20, L_51C6, L_5668, L_574F, L_5907, L_611F };
extern const uint8_t NUM_WIDTH[], NUM[][NUM_COLUMNS * 3], ASCII12[][12], HAN12[][24], HAN24[][72];
#endif
