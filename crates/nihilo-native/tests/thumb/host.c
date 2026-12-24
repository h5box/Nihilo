#include <stdio.h>

#include "numbers.h"

void put(const char *text) {
    fputs(text, stdout);
}
int main(void) {
    all_numbers();
    return 0;
}
