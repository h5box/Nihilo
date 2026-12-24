/* stdlib.h - what a model may need of C11 7.22.
 *
 * The files in this directory take the place of the C library's headers where the runtime and the models are
 * compiled for Windows. The library itself, ucrtbase.dll, is part of the system; its headers are not, and would have
 * to be installed with some gigabytes of Visual Studio. */
#ifndef NH_WINDOWS_STDLIB_H
#define NH_WINDOWS_STDLIB_H

#include <stddef.h>

#define EXIT_SUCCESS 0
#define EXIT_FAILURE 1
#define RAND_MAX 32767

/* From base.c under other names, because the library has no aligned_alloc() whose memory free() takes. */
void *malloc(size_t size) __asm__("nh_malloc");
void *calloc(size_t count, size_t size) __asm__("nh_calloc");
void *realloc(void *at, size_t size) __asm__("nh_realloc");
void *aligned_alloc(size_t alignment, size_t size) __asm__("nh_aligned_alloc");
void free(void *at) __asm__("nh_free");

_Noreturn void abort(void);
_Noreturn void exit(int code);
int abs(int x);
long labs(long x);
long long llabs(long long x);
int atoi(const char *text);
long atol(const char *text);
double atof(const char *text);
long strtol(const char *restrict text, char **restrict end, int base);
unsigned long strtoul(const char *restrict text, char **restrict end, int base);
long long strtoll(const char *restrict text, char **restrict end, int base);
unsigned long long strtoull(const char *restrict text, char **restrict end, int base);
double strtod(const char *restrict text, char **restrict end);
void qsort(void *at, size_t count, size_t size, int (*order)(const void *, const void *));
void *bsearch(const void *key, const void *at, size_t count, size_t size, int (*order)(const void *, const void *));

#endif
