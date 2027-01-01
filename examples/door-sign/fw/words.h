/* The little that the sign does with text, for there is no C library here. */
#ifndef WORDS_H
#define WORDS_H

#include <stdbool.h>
#include <stddef.h>

void *memcpy(void *to, const void *from, size_t n);
void *memset(void *to, int value, size_t n);
int memcmp(const void *a, const void *b, size_t n);

size_t words_length(const char *text);
bool words_same(const char *a, const char *b);
/* The first `sought` in it, or NULL. */
char *words_find(char *text, char sought);
/* Fills all of `to`, with zeros behind the text. What has no room is left off, never half a letter of UTF-8. */
void words_copy(char *to, size_t room, const char *from);
/* Both write behind `to`, with a 0, and return where that is. */
char *words_add(char *to, const char *text);
char *words_add_number(char *to, unsigned long n);

#endif
