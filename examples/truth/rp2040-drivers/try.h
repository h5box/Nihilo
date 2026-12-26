/* try.h - what the files of this program share. DS is the datasheet of the RP2040. */
#ifndef TRY_H
#define TRY_H

#include "board.h"
#include "rp2040.h"

#define COUNT(a) (sizeof(a) / sizeof *(a))
#define REG(address) (*(volatile uint32_t *)(address))
#define SET(address) REG((address) + 0x2000)
#define CLEAR(address) REG((address) + 0x3000)

/* main.c: a line of the result, `name value`, the name in one piece or in two */
void say(const char *name, uint32_t value);
void say2(const char *group, const char *name, uint32_t value);

/* sampler.c: the level of the pin of the light, `every` cycles from one sample to the next, by a machine of PIO0 that
 * hal_mcu.h leaves free and a channel of DMA. What a driver does at the pin goes on meanwhile. */
enum { SAMPLES = 65536 };
void sampler_starts(uint32_t every);
/* Waits until all samples are there and says of the whole pulses among them, high and low ones: how many there are, and
 * the shortest and longest in samples. `gap`: a low one that long and longer is counted for itself. */
void sampler_says(const char *name, uint32_t gap);

#endif
