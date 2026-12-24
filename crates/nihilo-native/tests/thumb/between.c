/* between.c - interrupts that come between the instructions of an IT block, to a
 * handler that has such blocks, too. What the program calculates must not notice. */
#include "cortex.h"

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}

static volatile uint32_t hits, between;
__attribute__((used)) static void look(const uint32_t *frame) {
    /* The state of the block: bits 26, 25 and 15 to 10 */
    between += (frame[7] & 0x0600fc00) != 0;
    hits++;
    uint32_t next = 37 + hits * 7 % 61;
    __asm__ volatile("cmp %0, #60\n ittee hi\n addhi %0, #3\n subhi %0, #1\n addls %0, #9\n subls %0, #2"
                     : "+r"(next)
                     :
                     : "cc");
    CORTEX_SYST_RVR = next;
}
__attribute__((naked)) void SysTick_Handler(void) {
    __asm__ volatile("mrs r0, msp\n b look");
}

int main(void) {
    uint32_t a = 1, b = 2, sum = 0;
    CORTEX_SYST_RVR = 50;
    CORTEX_SYST_CVR = 0;
    CORTEX_SYST_CSR = 7;
    for (uint32_t i = 0; i < 20000; i++) {
        a = a * 1664525 + 1013904223;
        b ^= a >> 7;
        uint32_t got = i;
        __asm__ volatile("cmp %0, %1\n"
                         " itete hi\n"
                         " ldrhi %3, [%5]\n"
                         " eorls %2, %2, %0\n"
                         " subhi %2, %2, %1\n"
                         " ldrls %3, [%5]\n"
                         " tst %0, #4\n"
                         " ittt eq\n"
                         " rorseq %2, %2, %4\n"
                         " ldreq %3, [%5]\n"
                         " eoreq %2, %2, %1\n"
                         " it mi\n"
                         " mvnmi %2, %2\n"
                         " add %2, %3\n"
                         : "+r"(a), "+r"(b), "+r"(sum), "+r"(got)
                         : "r"(i & 31), "r"(&CORTEX_CPACR)
                         : "cc", "memory");
    }
    CORTEX_SYST_CSR = 0;
    char text[] = "00000000 0\n";
    for (int i = 0; i < 8; i++)
        text[i] = "0123456789abcdef"[sum >> (28 - 4 * i) & 15];
    text[9] = between > 100 ? '1' : '0';
    uint32_t file = debugger(1, (const uint32_t[]){(uint32_t)(uintptr_t) ":tt", 4, 3});
    debugger(5, (const uint32_t[]){file, (uint32_t)(uintptr_t)text, 11});
    debugger(0x18, (const void *)0x20026);
    return 0;
}
