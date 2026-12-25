/* Repro 08-11: reading mandatory RISC-V M-mode CSR 0xF14 (mhartid), executed
 * on boot by Zephyr arch/riscv/core/reset.S (__initialize), WCH EVT
 * __get_MHARTID() (core_riscv.c:259), and ch32fun (ch32fun.h:824).
 * RISC-V Privileged Spec v1.12 Section 3.1.5: mhartid reads as 0 on hart 0. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);
    uint32_t hart = 1u;
    __asm__ volatile("csrr %0, 0xf14" : "=r"(hart));
    if (hart == 0u)
        hal_uart_puts(BOARD_HOST, "ok\r\n");
    for (;;)
        hal_idle();
}
