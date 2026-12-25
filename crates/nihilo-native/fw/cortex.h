/* cortex.h - the core of a microcontroller with a Cortex-M0+ or M4: for its start-up code, for its
 * drivers, and for firmware that brings a kernel.
 *
 * The package of a chip gives a linker script that names its memories and includes cortex.ld, and a
 * file with its vectors:
 *
 *     CORTEX_HANDLERS
 *     CORTEX_HANDLER(WWDG_IRQHandler);
 *     ...
 *     __attribute__((section(".vectors"), used)) static const cortex_vector vectors[16 + 102] = {
 *         CORTEX_VECTORS,
 *         [16 + 0] = WWDG_IRQHandler,
 *         ...
 *     };
 *
 * cortex.c does the rest: Reset_Handler() fills the RAM, switches floating point on, calls
 * cortex_begin() of the chip, then main(), and cortex_idle() for ever.
 */
#ifndef CORTEX_H
#define CORTEX_H

#include <stdint.h>

#if !defined __ARM_ARCH_6M__ && !defined __ARM_ARCH_7M__ && !defined __ARM_ARCH_7EM__ && !defined __ARM_ARCH_8M_MAIN__
#error "this chip has no Cortex-M core"
#endif

#define CORTEX_REG(address) (*(volatile uint32_t *)(address))
#define CORTEX_SYST_CSR CORTEX_REG(0xe000e010)
#define CORTEX_SYST_RVR CORTEX_REG(0xe000e014)
#define CORTEX_SYST_CVR CORTEX_REG(0xe000e018)
#define CORTEX_ICSR CORTEX_REG(0xe000ed04)
#define CORTEX_VTOR CORTEX_REG(0xe000ed08)
#define CORTEX_AIRCR CORTEX_REG(0xe000ed0c)
#define CORTEX_SCR CORTEX_REG(0xe000ed10)
#define CORTEX_CPACR CORTEX_REG(0xe000ed88)

/* Runs from RAM: for loops that must not wait for the flash. The second one takes the fast memory
 * beside the core, if the chip has one, which its linker script calls FAST. */
#define CORTEX_IN_RAM __attribute__((section(".ramcode"), noinline))
#define CORTEX_FAST_CODE __attribute__((section(".fastcode"), noinline))
/* For variables with a start value, and with 0 */
#define CORTEX_FAST_DATA __attribute__((section(".fastdata")))

typedef void (*cortex_vector)(void);
extern uint32_t _estack[];
void Reset_Handler(void);

/* A program that needs one of these defines a function of that name. Without one, the exception
 * starts the device anew. */
void NMI_Handler(void);
void HardFault_Handler(void);
void MemManage_Handler(void);
void BusFault_Handler(void);
void UsageFault_Handler(void);
void SVC_Handler(void);
void DebugMon_Handler(void);
void PendSV_Handler(void);
void SysTick_Handler(void);
/* The same for the interrupts of a chip: once CORTEX_HANDLERS in the file with the vectors, then
 * CORTEX_HANDLER(TIM2_IRQHandler); and so on. */
_Noreturn void cortex_reset(void);
#define CORTEX_HANDLERS                                                                                                \
    __attribute__((used)) static void cortex_handler(void) {                                                           \
        cortex_reset();                                                                                                \
    }
#define CORTEX_HANDLER(name) __attribute__((weak, alias("cortex_handler"))) void name(void)

#if __ARM_ARCH == 6
#define CORTEX_VECTORS                                                                                                 \
    [0] = (cortex_vector)(uintptr_t)_estack, [1] = Reset_Handler, [2] = NMI_Handler, [3] = HardFault_Handler,          \
    [11] = SVC_Handler, [14] = PendSV_Handler, [15] = SysTick_Handler
#else
#define CORTEX_VECTORS                                                                                                 \
    [0] = (cortex_vector)(uintptr_t)_estack, [1] = Reset_Handler, [2] = NMI_Handler, [3] = HardFault_Handler,          \
    [4] = MemManage_Handler, [5] = BusFault_Handler, [6] = UsageFault_Handler, [11] = SVC_Handler,                     \
    [12] = DebugMon_Handler, [14] = PendSV_Handler, [15] = SysTick_Handler
#endif

/* Of the package of the chip; without them nothing happens before main(), and the core sleeps
 * after it. */
void cortex_begin(void);
void cortex_idle(void);

/* Interrupts wait from here on; the result says how to undo that:
 *     uint32_t was = cortex_lock(); ...; cortex_unlock(was); */
static inline uint32_t cortex_lock(void) {
    uint32_t was;
    __asm__ volatile("mrs %0, primask\n cpsid i" : "=r"(was) : : "memory");
    return was;
}
static inline void cortex_unlock(uint32_t was) {
    __asm__ volatile("msr primask, %0" : : "r"(was) : "memory");
}

/* All that was written has arrived; what follows is fetched after that. */
static inline void cortex_sync(void) {
    __asm__ volatile("dsb\n isb" : : : "memory");
}
/* Until an interrupt waits, also while cortex_lock() keeps it out. */
static inline void cortex_sleep(void) {
    __asm__ volatile("dsb\n wfi" : : : "memory");
}

static inline void cortex_irq_enable(int irq) {
    CORTEX_REG(0xe000e100 + 4 * (irq / 32)) = 1u << irq % 32;
}
/* It does not come any more once this returns. */
static inline void cortex_irq_disable(int irq) {
    CORTEX_REG(0xe000e180 + 4 * (irq / 32)) = 1u << irq % 32;
    cortex_sync();
}
static inline void cortex_irq_pend(int irq) {
    CORTEX_REG(0xe000e200 + 4 * (irq / 32)) = 1u << irq % 32;
}
static inline void cortex_irq_clear(int irq) {
    CORTEX_REG(0xe000e280 + 4 * (irq / 32)) = 1u << irq % 32;
}
/* 0 comes first, 255 last; a chip looks at the upper bits only: two on an M0+, four on an STM32G4. */
static inline void cortex_irq_priority(int irq, uint32_t priority) {
    volatile uint32_t *word = &CORTEX_REG(0xe000e400 + 4 * (irq / 4));
    uint32_t at = 8 * (irq % 4u);
    *word = (*word & ~(0xffu << at)) | (priority & 0xff) << at;
}

#if __ARM_ARCH >= 7
#define CORTEX_HAS_CYCLES 1
/* A counter of cycles, once cortex_cycles_start() was called. */
static inline void cortex_cycles_start(void) {
    CORTEX_REG(0xe000edfc) |= 1u << 24;
    CORTEX_REG(0xe0001004) = 0;
    CORTEX_REG(0xe0001000) |= 1;
}
static inline uint32_t cortex_cycles(void) {
    return CORTEX_REG(0xe0001004);
}
#endif

#endif
