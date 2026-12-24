#include <stdint.h>

int main(void);
extern uint32_t _estack[];

__attribute__((noreturn)) void Reset_Handler(void) {
    main();
    for (;;) {
    }
}
__attribute__((section(".vectors"), used)) static const void *const vectors[16] = {_estack, (void *)Reset_Handler};
