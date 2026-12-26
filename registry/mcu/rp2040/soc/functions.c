/* functions.c - which signal a function brings to a pad (DS 2.19.2), and which function a pad does not have. */

enum { F_SPI = 1, F_UART = 2, F_I2C = 3, F_PWM = 4, F_SIO = 5 };

/* DS table 280 as a rule */
static int function_signal(int pad, uint32_t function) {
    switch (function) {
    case F_SPI:
        return SIG_SPI0_RX + pad / 8 % 2 * 4 + pad % 4;
    case F_UART:
        return SIG_UART0_TX + (pad + 4) / 8 % 2 * 4 + pad % 4;
    case F_I2C:
        return SIG_I2C0_SDA + pad % 4;
    case F_PWM:
        return SIG_PWM + pad % 16;
    case F_SIO:
        return SIG_SIO;
    case 6:
    case 7:
        return SIG_PIO0 + (int)function - 6;
    case 8: /* CLOCK GPIN and GPOUT */
        return pad >= 20 && pad <= 25 ? SIG_OTHER : SIG_NONE;
    case 9: /* whether USB has too much current, whether it has VBUS, and what switches VBUS on for a device */
        return pad % 3 == 1 ? SIG_USB_VBUS : SIG_OTHER;
    }
    return SIG_NONE;
}
