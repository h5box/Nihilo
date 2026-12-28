/* functions.c - which signals the pads of the STM32F103 can bring out, and with which AFIO_MAPR, for pins.c. */

/* The fields of AFIO_MAPR (RM 8.4.2) that move the signals of a block: where they stand and how wide they are. The
 * number of a function is that of its field times four, and the value that brings it to the pad. */
enum {
    MAP_ALWAYS,
    MAP_SPI1,
    MAP_I2C1,
    MAP_USART1,
    MAP_USART2,
    MAP_USART3,
    MAP_TIM1,
    MAP_TIM2,
    MAP_TIM3,
    MAP_TIM4,
    MAP_CAN,
    MAPS
};
static const struct {
    uint8_t at, bits;
} maps[MAPS] = {
    [MAP_SPI1] = {0, 1},   [MAP_I2C1] = {1, 1}, [MAP_USART1] = {2, 1}, [MAP_USART2] = {3, 1},
    [MAP_USART3] = {4, 2}, [MAP_TIM1] = {6, 2}, [MAP_TIM2] = {8, 2},   [MAP_TIM3] = {10, 2},
    [MAP_TIM4] = {12, 1},  [MAP_CAN] = {13, 2},
};

static bool function_mapped(const chip *c, uint32_t number) {
    uint32_t field = number >> 2;
    return field == MAP_ALWAYS || (c->mapr >> maps[field].at & (BIT(maps[field].bits) - 1)) == (number & 3);
}

#define PAD_MAP(pad, field, value, block, signal)                                                                      \
    {pad, MAP_##field << 2 | value, B_##block, SIG_##signal, #block "_" #signal},
#define PAD_MAP_OTHER(pad, field, value, signal) {pad, MAP_##field << 2 | value, B_SYS, SIG_OTHER, #signal},

static const function functions[] = {
#include "pads_f103.h"
};
enum { FUNCTIONS = sizeof functions / sizeof *functions };
