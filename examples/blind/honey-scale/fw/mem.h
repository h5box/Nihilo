/* There is no C library on the chip; these the compiler brings along. */
#ifndef MEM_H
#define MEM_H

#include <stddef.h>

void *memset(void *to, int byte, size_t n);
int memcmp(const void *a, const void *b, size_t n);

#endif
