#include "gp2y0a21_drv.h"

/* Figure 3 of the datasheet is nearly straight over the inverse of the distance: millivolts, and 1/m in hundredths. */
static const uint16_t CURVE[][2] = {{400, 125},  {590, 200},  {730, 250},  {910, 333},
                                    {1070, 400}, {1310, 500}, {1640, 667}, {2320, 1000}};
enum { COUNT = sizeof CURVE / sizeof CURVE[0] };

uint16_t gp2y0a21_mm(uint32_t millivolts) {
    if (millivolts < CURVE[0][0])
        return 0;
    if (millivolts >= CURVE[COUNT - 1][0])
        return 100;
    int i = 1;
    while (millivolts >= CURVE[i][0])
        i++;
    uint32_t low = CURVE[i - 1][0], step = CURVE[i][0] - low;
    uint32_t inverse = CURVE[i - 1][1] + ((millivolts - low) * (CURVE[i][1] - CURVE[i - 1][1]) + step / 2) / step;
    return (uint16_t)((100000 + inverse / 2) / inverse);
}
