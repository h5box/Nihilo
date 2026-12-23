/* What test firmware has: two system calls and the registers of the made-up
 * chip in chip.c. */
#ifndef FIRMWARE_H
#define FIRMWARE_H
#include <stddef.h>
#include <stdint.h>

int main(void);
void put(const void *data, uint32_t size);
__attribute__((noreturn)) void leave(uint32_t code);

void *memcpy(void *restrict to, const void *restrict from, size_t n);
void *memset(void *to, int value, size_t n);
#endif
