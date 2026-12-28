/* startup.c - from reset to main().
 *
 * Every vector has the name that ST's own start-up code gives it. A program that needs one defines a
 * function of that name and enables the interrupt in the NVIC. */
#include <stm32.h>
#include <stm32_vectors.h>

int main(void);

/* Exceptions, and interrupts nobody has a handler for. The device starts anew instead of hanging
 * until somebody pulls the plug; hal_reset_reason() is HAL_RESET_SOFTWARE then. */
__attribute__((used)) static void unexpected(void) {
    io_barrier();
    io_put(SCB_AIRCR, SYSRESETREQ);
    for (;;) {
    }
}

/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define EXCEPTIONS(V) \
    V(2, NMI_Handler) V(3, HardFault_Handler) V(4, MemManage_Handler) V(5, BusFault_Handler) \
    V(6, UsageFault_Handler) V(11, SVC_Handler) V(12, DebugMon_Handler) V(14, PendSV_Handler) \
    V(15, SysTick_Handler)
/* clang-format on */

#define WEAK(n, name) void name(void) __attribute__((weak, alias("unexpected")));
EXCEPTIONS(WEAK)
INTERRUPTS(WEAK)

/* From link.ld */
extern uint32_t _sidata[], _sdata[], _edata[], _sbss[], _ebss[], _estack[];

__attribute__((noreturn)) void Reset_Handler(void);

typedef union {
    void (*code)(void);
    void *stack;
} vector;
#define EXCEPTION(n, name) [n] = {.code = name},
#define INTERRUPT(n, name) [16 + (n)] = {.code = name},
__attribute__((section(".vectors"), used)) static const vector vectors[16 + INTERRUPT_COUNT] = {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Winitializer-overrides" /* the first line is for the gaps */
    [2 ... 16 + INTERRUPT_COUNT - 1] = {.code = unexpected},
    [0] = {.stack = _estack},
    [1] = {.code = Reset_Handler},
    EXCEPTIONS(EXCEPTION) INTERRUPTS(INTERRUPT)
#pragma clang diagnostic pop
};

void Reset_Handler(void) {
#ifdef __ARM_ARCH_7M__
    /* The boot loader of the maker, which can start a program in the RAM, has its own vectors and may have masked the
     * interrupts. And a Cortex-M3 before r2p0 begins with STKALIGN clear: a handler written in C may have a stack then
     * that is no multiple of 8. */
    io_put(SCB_VTOR, (uint32_t)(uintptr_t)vectors);
    io_set(SCB_CCR, BIT(9));
    __asm__ volatile("dsb\n isb\n cpsie i");
#endif
#ifdef __ARM_FP
    /* The floating-point unit, before any code that might use it */
    io_set(SCB_CPACR, 0xfu << 20);
    __asm__ volatile("dsb\n isb");
#endif
    const uint32_t *from = _sidata;
    for (uint32_t *to = _sdata; to < _edata;)
        *to++ = *from++;
    for (uint32_t *to = _sbss; to < _ebss;)
        *to++ = 0;
    hal_init();
    main();
    for (;;)
        hal_idle();
}
