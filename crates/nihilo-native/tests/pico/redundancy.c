/* redundancy.c - everything that the SDK has for the coprocessor for redundancy: first what is true, then what is not.
 * The NMI has to come then, the next such instruction has to stop the core, and the watchdog has to bring it back. */
#include <stdio.h>

#include "hardware/exception.h"
#include "hardware/rcp.h"
#include "hardware/structs/m33.h"
#include "hardware/watchdog.h"
#include "pico/stdlib.h"

#define FOR_BOTH(f, ...)                                                                                               \
    f(__VA_ARGS__);                                                                                                    \
    f##_nodelay(__VA_ARGS__)

/* The compiler shall not know them. */
static volatile uint32_t yes = RCP_MASK_TRUE, no = RCP_MASK_FALSE, number = 12345678;

static void true_ones(void) {
    uint32_t first = rcp_canary_get(0x01), second = rcp_canary_get_nodelay(0xfe);
    FOR_BOTH(rcp_canary_check, 0x01, first);
    FOR_BOTH(rcp_canary_check, 0xfe, second);
    FOR_BOTH(rcp_bvalid, yes);
    FOR_BOTH(rcp_bvalid, no);
    FOR_BOTH(rcp_btrue, yes);
    FOR_BOTH(rcp_bfalse, no);
    FOR_BOTH(rcp_b2valid, no, yes);
    FOR_BOTH(rcp_b2and, yes, yes);
    FOR_BOTH(rcp_b2or, no, yes);
    FOR_BOTH(rcp_bxorvalid, yes ^ number, number);
    FOR_BOTH(rcp_bxortrue, yes ^ number, number);
    FOR_BOTH(rcp_bxorfalse, no ^ number, number);
    FOR_BOTH(rcp_ivalid, number, number ^ RCP_MASK_INTXOR);
    FOR_BOTH(rcp_iequal, number, number);
    rcp_count_set(0xfe);
    rcp_count_check(0xfe);
    rcp_count_check_nodelay(0xff);
    rcp_count_check(0x00);
    printf("status %lx, canaries %d%d\n", rcp_canary_status(), first != second, !(first & 0xff));
}

/* 1000 delays of 0 to 127 cycles */
static void delays(void) {
    uint32_t start = m33_hw->dwt_cyccnt;
    for (int i = 0; i < 1000; i++)
        rcp_iequal(number, number);
    uint32_t slow = m33_hw->dwt_cyccnt;
    for (int i = 0; i < 1000; i++)
        rcp_iequal_nodelay(number, number);
    uint32_t quick = m33_hw->dwt_cyccnt - slow;
    slow -= start + quick;
    printf("delays %s\n", slow > 58000 && slow < 69000 ? "right" : "wrong");
}

static void nmi(void) {
    watchdog_hw->scratch[0]++;
    rcp_iequal(number, number);
    watchdog_hw->scratch[1]++;
    for (;;)
        tight_loop_contents();
}

int main(void) {
    stdio_init_all();
    if (watchdog_caused_reboot()) {
        printf("NMIs %lu, went on %lu\n", watchdog_hw->scratch[0], watchdog_hw->scratch[1]);
        true_ones();
        for (;;)
            tight_loop_contents();
    }
    m33_hw->demcr |= M33_DEMCR_TRCENA_BITS;
    m33_hw->dwt_ctrl |= M33_DWT_CTRL_CYCCNTENA_BITS;
    true_ones();
    delays();
    stdio_flush();
    sleep_ms(1);
    watchdog_hw->scratch[0] = watchdog_hw->scratch[1] = 0;
    exception_set_exclusive_handler(NMI_EXCEPTION, nmi);
    watchdog_enable(5, false);
    rcp_iequal(number, number + 1);
    for (;;)
        tight_loop_contents();
}
