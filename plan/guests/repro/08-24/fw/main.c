/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-24: Exact ESP-IDF rtc_init.c & Rust esp-hal rtc_cntl/rtc/esp32c3.rs
 * boot writes clearing sleep-domain FORCE_PU and FORCE_NOISO power-on defaults
 * while awake (TRM v1.4 9.6). Reset values (0x00555010 and 0xaa805080) match
 * plan/records/handover-after-port-reset.txt; clearing these sleep-force bits
 * has no effect in Active mode. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RTC_CNTL_DIG_PWC_REG (*(volatile uint32_t *)0x60008088u)
#define RTC_CNTL_DIG_ISO_REG (*(volatile uint32_t *)0x6000808Cu)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    /* Clear sleep-domain *_FORCE_PU defaults while awake:
     * LSLP_MEM_FORCE_PU (4), DG_PERI_FORCE_PU (14), FASTMEM_FORCE_LPU (16),
     * DG_WRAP_FORCE_PU (20), CPU_TOP_FORCE_PU (22). */
    RTC_CNTL_DIG_PWC_REG &= ~((1u << 4) | (1u << 14) | (1u << 16) | (1u << 20) | (1u << 22));

    /* Clear sleep-domain *_FORCE_NOISO / *_FORCE_UNHOLD defaults while awake:
     * DG_PAD_FORCE_NOISO (12), DG_PAD_FORCE_UNHOLD (14), DG_PERI_FORCE_NOISO (25),
     * CPU_TOP_FORCE_NOISO (27), DG_WRAP_FORCE_NOISO (31). */
    RTC_CNTL_DIG_ISO_REG &= ~((1u << 12) | (1u << 14) | (1u << 25) | (1u << 27) | (1u << 31));

    hal_uart_puts(BOARD_HOST, "RTC_PWC_OK\r\n");
    for (;;)
        hal_idle();
}
