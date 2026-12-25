/* comms.c - who a message belongs to. */

static void comms_heard(nh_part *p, chip *c, int talk, const nh_msg *m) {
#ifndef CHIP_IS_G0
    if (talk >= TALK_USB)
        usb_heard(p, c, m);
    else if (talk >= TALK_CAN)
        can_heard(p, c, talk - TALK_CAN, m);
    else
#endif
        if (talk >= TALK_SPI)
        spi_heard(p, c, talk - TALK_SPI, m);
    else
        usart_heard(p, c, talk - TALK_USART, m);
}

static void comms_sent(nh_part *p, chip *c, int talk, const nh_msg *m, bool good) {
#ifdef CHIP_IS_G0
    (void)good;
#else
    if (talk >= TALK_USB)
        usb_sent(p, c, m);
    else if (talk >= TALK_CAN)
        can_sent(p, c, talk - TALK_CAN, m, good);
#endif
    if (talk < TALK_SPI)
        usart_sent(p, c, talk - TALK_USART, m);
}
