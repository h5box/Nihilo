/* Repro 08-20: Exact ESP-IDF rtc_clk_cal_internal() (components/esp_hw_support/
 * port/esp32c3/rtc_time.c:68-76) and esp-hal clock::Measurement::start()
 * (esp-hal/src/clock/mod.rs:344-372) reset calibration wait sequence.
 * Exits immediately on Espressif QEMU (CFG2=0x00000081, RTC_CALI_TIMEOUT=1);
 * deadlocks forever on Nihilo Esp32c3Mini1 because TIMG0_RTCCALICFG resets with
 * RTC_CALI_START_CYCLING=1, WAIT_CALIBRATION=NEVER, and RTCCALICFG2 is unmapped. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define TIMG0_RTCCALICFG  (*(volatile uint32_t *)0x6001F068u)
#define TIMG0_RTCCALICFG2 (*(volatile uint32_t *)0x6001F080u)

#define RTC_CALI_START_CYCLING (1u << 12)
#define RTC_CALI_RDY           (1u << 15)
#define RTC_CALI_TIMEOUT       (1u << 0)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    if (TIMG0_RTCCALICFG & RTC_CALI_START_CYCLING) {
        TIMG0_RTCCALICFG2 = (TIMG0_RTCCALICFG2 & ~(0x1FFFFFFu << 7)) | (1u << 7);
        while (!(TIMG0_RTCCALICFG & RTC_CALI_RDY) && !(TIMG0_RTCCALICFG2 & RTC_CALI_TIMEOUT)) {
        }
    }
    TIMG0_RTCCALICFG &= ~RTC_CALI_START_CYCLING;
    hal_uart_puts(BOARD_HOST, "CALI_OK\r\n");

    for (;;)
        hal_idle();
}
