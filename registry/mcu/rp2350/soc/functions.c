/* functions.c - which signal a function brings to a pad (DS 9.4), and which function a pad does not have. */

enum { F_SPI = 1, F_UART = 2, F_I2C = 3, F_PWM = 4, F_SIO = 5, F_UART_DATA = 11 };

/* DS table 678 as a rule; a test compares it with the lists of the SDK. */
static int function_signal(int pad, uint32_t function) {
    int uart = (pad + 4) / 8 % 2 * 4;
    switch (function) {
    case F_SPI:
        return SIG_SPI0_RX + pad / 8 % 2 * 4 + pad % 4;
    case F_UART:
        return SIG_UART0_TX + uart + pad % 4;
    case F_I2C:
        return SIG_I2C0_SDA + pad % 4;
    case F_UART_DATA:
        return pad % 4 < 2 ? SIG_NONE : SIG_UART0_TX + uart + pad % 4 - 2;
    case F_PWM:
        return SIG_PWM + pad % 16;
    case F_SIO:
        return SIG_SIO;
    case 6:
    case 7:
    case 8:
        return SIG_PIO0 + (int)function - 6;
    case 0: /* HSTX */
        return pad >= 12 && pad <= 19 ? SIG_OTHER : SIG_NONE;
    case 10: /* whether USB has too much current, whether it has VBUS, and what switches VBUS on for a device */
        return pad % 3 == 1 ? SIG_USB_VBUS : SIG_OTHER;
    case 9: /* CLOCK GPIN and GPOUT, the second chip select of the flash, trace */
        return SIG_OTHER;
    }
    return SIG_NONE;
}
