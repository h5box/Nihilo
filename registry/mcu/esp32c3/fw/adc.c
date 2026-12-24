/* adc.c - analog inputs, single conversions of SAR ADC1 with 12 dB of attenuation (TRM chapter 34).
 *
 * The factory has measured every chip and burnt two numbers into its eFuses: the code with which the
 * converter has to start, and what it gives at 1370 mV. Where they are, the register for the first
 * and the curve that is taken off afterwards are not in the manual; they are those of ESP-IDF
 * (Espressif, Apache-2.0: esp_efuse_table.csv, regi2c_saradc.h, curve_fitting_coefficients.c). */
#include "hal.h"
#include "irq.h"

enum { ANA_SAR = 0x69, CODE_LOW = 0, CODE_HIGH, DREF };

/* What the program in the ROM does to change bits of an analog register. */
static void analog_set(uint32_t which, uint32_t mask, uint32_t value) {
    ANA_CONFIG2 &= ~ANA_CONFIG2_HOST;
    ANA_CONFIG = ~ANA_SAR_FORCE_PD;
    ANA_BUS = ANA_GO | which << 8 | ANA_SAR;
    while (ANA_BUS & ANA_BUSY) {
    }
    value |= (ANA_BUS >> 16 & 0xff) & ~mask;
    ANA_BUS = ANA_GO | ANA_WRITE | value << 16 | which << 8 | ANA_SAR;
    while (ANA_BUS & ANA_BUSY) {
    }
}

static uint32_t efuse_field(int first) {
    int word = first / 32, bit = first % 32;
    uint64_t both = EFUSE_SYS_PART1(word) | (word < 7 ? (uint64_t)EFUSE_SYS_PART1(word + 1) << 32 : 0);
    return (uint32_t)(both >> bit) & 0x3ff;
}

/* What the converter gives at 1370 mV; 0: not looked at yet, or never measured by the factory */
static uint16_t code_at_1370;

static bool calibrate(void) {
    if (code_at_1370)
        return true;
    if ((efuse_field(128) & 3) != 1)
        return false;
    uint32_t start = 1000 + efuse_field(178), step = efuse_field(218);
    hal_unit_on(PERIP_ADC);
    RTC_ANA_CONF |= SAR_I2C_PU;
    ANA_CONFIG2 = (ANA_CONFIG2 | ANA_SAR_FORCE_PU) & ~ANA_SAR_FORCE_PD;
    /* 80 MHz / 16 / 2: the slower, the better */
    SARADC_CLKM_CONF = SARADC_CLK_SEL_APB | SARADC_CLK_EN | 15;
    SARADC_CTRL = (SARADC_CTRL & ~SARADC_DIV_MASK) | SARADC_CLK_GATED | 2u << 7;
    analog_set(DREF, 7u << 4, 1u << 4);
    analog_set(CODE_HIGH, 15, start >> 8);
    analog_set(CODE_LOW, 0xff, start & 0xff);
    code_at_1370 = (uint16_t)(step & 0x200 ? 2000 - (step & 0x1ff) : 2000 + step);
    return true;
}

int hal_adc_mv(hal_adc in) {
    if (in.channel > 4 || !calibrate())
        return HAL_ERANGE;
    /* While a pin is set to be analog already, nothing changes; an interrupt has its own channel. */
    hal_pin_mode(in.pin, HAL_ANALOG);
    uint32_t before = hal_irq_off();
    uint32_t sample = SARADC1_ONETIME | (uint32_t)in.channel << 25 | SARADC_ATTEN_12DB;
    SARADC_ONETIME = sample;
    SARADC_INT_CLR = SARADC1_DONE;
    /* The controller runs at 5 MHz and has to see the start rise: three of its clocks in ESP-IDF */
    uint32_t since = hal_cycles();
    while (hal_cycles() - since < 48) {
    }
    SARADC_ONETIME = sample | SARADC_ONETIME_START;
    while (!(SARADC_INT_RAW & SARADC1_DONE)) {
    }
    uint32_t code = SARADC1_DATA & 0xfff;
    SARADC_ONETIME = 0;
    hal_irq_on(before);

    /* In 1/16 mV; then the curve, -1.491 - 0.022855 v + 3.56392e-5 v^2 - 1.79965e-8 v^3 +
     * 4.2046e-12 v^4 in mV, as a table with straight lines in between. It is off by 0.4 mV at most. */
    static const int16_t error[] = {-24, -62, -85, -95, -96, -89, -75, -57, -36, -10,  19,   52,
                                    91,  136, 189, 252, 329, 422, 535, 671, 836, 1033, 1269, 1548};
    uint32_t v = code * 1370 * 16 / code_at_1370;
    uint32_t at = v >> 11, part = v & 0x7ff;
    if (at >= sizeof error / sizeof error[0] - 1)
        at = sizeof error / sizeof error[0] - 2, part = 0x800;
    int32_t mv = (int32_t)v - error[at] - (error[at + 1] - error[at]) * (int32_t)part / 2048;
    return mv < 0 ? 0 : (int)(mv + 8) / 16;
}

uint16_t hal_adc_read(hal_adc in) {
    int mv = hal_adc_mv(in);
    return mv < 0 ? 0 : mv >= 3300 ? 65535 : (uint16_t)((uint32_t)mv * 65535 / 3300);
}
