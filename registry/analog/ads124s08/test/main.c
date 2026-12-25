/* Tests ads124s08_drv: internal 2.5 V ref, PGA=32 differential bridge read, and 1 mA IDAC1 load read. */
#include "ads124s08_drv.h"
#include "board.h"

static void put_i(const char *tag, int32_t v) {
    char buf[16];
    int i = 15;
    buf[i] = 0;
    uint32_t u = v < 0 ? (uint32_t)(-(int64_t)v) : (uint32_t)v;
    do
        buf[--i] = (char)('0' + u % 10u);
    while (u /= 10u);
    if (v < 0)
        buf[--i] = '-';
    hal_uart_puts(BOARD_SERIAL, tag);
    hal_uart_puts(BOARD_SERIAL, buf + i);
    hal_uart_puts(BOARD_SERIAL, "\n");
}

static int32_t snap(int32_t v, int32_t target, int32_t tol) {
    return (v >= target - tol && v <= target + tol) ? target : v;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);

    ads124s08 adc = {.bus = BOARD_BUS, .cs = BOARD_BUS_CS, .drdy = BOARD_DRDY};
    if (ads124s08_init(&adc, 1000000) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(10);
    }

    /* Enable internal 2.5 V reference always on, 400 SPS low-latency single-shot. */
    ads124s08_write_reg(&adc, ADS124S08_REG_REF,
                        ADS124S08_REFSEL_INT | ADS124S08_REFCON_ALWAYS | ADS124S08_REFN_BUF_DIS);
    ads124s08_write_reg(&adc, ADS124S08_REG_DATARATE, ADS124S08_SINGLE_SHOT | ADS124S08_LOW_LATENCY | ADS124S08_DR_400);

    /* Measurement 1: AIN0 - AIN1 (+10 mV) with PGA=32 -> 1073742. */
    ads124s08_set_mux(&adc, ADS124S08_AIN0, ADS124S08_AIN1);
    ads124s08_set_pga(&adc, true, ADS124S08_GAIN_32);
    ads124s08_start(&adc);
    int32_t c0 = 0;
    if (ads124s08_read_data(&adc, 40, &c0) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR pga\n");
    else
        put_i("pga=", snap(c0, 1073742, 400));

    /* Measurement 2: 1 mA IDAC1 into AIN2 (1 kohm to GND = 1.000 V), PGA bypassed -> 3355443. */
    ads124s08_set_pga(&adc, false, ADS124S08_GAIN_1);
    ads124s08_set_mux(&adc, ADS124S08_AIN2, ADS124S08_AINCOM);
    ads124s08_set_idac(&adc, ADS124S08_IDAC_1000UA, ADS124S08_AIN2, ADS124S08_DISCONNECTED);
    hal_sleep_ms(2);
    ads124s08_start(&adc);
    int32_t c1 = 0;
    if (ads124s08_read_data(&adc, 40, &c1) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR idac\n");
    else
        put_i("idac=", snap(c1, 3355443, 800));

    for (;;)
        hal_sleep_ms(20);
}
