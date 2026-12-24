#include "numbers.h"
#include "pico/stdlib.h"

#include <stdio.h>

int main(void) {
    stdio_init_all();
    printf("numbers %016llx\n", (unsigned long long)numbers(NUMBERS));
    for (;;)
        sleep_ms(1000);
}
