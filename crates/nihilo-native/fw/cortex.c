/* cortex.c - from reset to main() on a Cortex-M; see cortex.h. The names that begin with _ are from
 * cortex.ld. */
#include "cortex.h"

int main(void);

/* What is to be copied from flash before main() runs, and what is to be 0 */
extern const uint32_t _sidata[], _sifast[];
extern uint32_t _sdata[], _edata[], _sfast[], _efast[], _sbss[], _ebss[];
extern const cortex_vector _vectors[];

static void copy(const uint32_t *from, uint32_t *to, const uint32_t *end) {
    while (to < end)
        *to++ = *from++;
}

__attribute__((noreturn)) void Reset_Handler(void) {
#if __ARM_ARCH >= 7
    /* A program that starts another one leaves its vectors behind. */
    CORTEX_VTOR = (uint32_t)(uintptr_t)_vectors;
#endif
#ifdef __ARM_ARCH_7M__
    /* A Cortex-M3 before r2p0 begins with this bit clear, and a handler written in C may have a stack that is no
     * multiple of 8 then. */
    CORTEX_REG(0xe000ed14) |= 1u << 9;
#endif
#ifdef __ARM_FP
    CORTEX_CPACR |= 0xfu << 20;
    cortex_sync();
#endif
    copy(_sidata, _sdata, _edata);
    copy(_sifast, _sfast, _efast);
    for (uint32_t *to = _sbss; to < _ebss;)
        *to++ = 0;
    cortex_begin();
    main();
    for (;;)
        cortex_idle();
}

__attribute__((weak)) void cortex_begin(void) {}
__attribute__((weak)) void cortex_idle(void) {
    cortex_sleep();
}

_Noreturn void cortex_reset(void) {
    __asm__ volatile("dsb" : : : "memory");
    CORTEX_AIRCR = 0x05fa0004;
    for (;;) {
    }
}

/* The device starts anew instead of hanging until somebody pulls the plug. */
CORTEX_HANDLERS
CORTEX_HANDLER(NMI_Handler);
CORTEX_HANDLER(HardFault_Handler);
CORTEX_HANDLER(MemManage_Handler);
CORTEX_HANDLER(BusFault_Handler);
CORTEX_HANDLER(UsageFault_Handler);
CORTEX_HANDLER(SVC_Handler);
CORTEX_HANDLER(DebugMon_Handler);
CORTEX_HANDLER(PendSV_Handler);
CORTEX_HANDLER(SysTick_Handler);
