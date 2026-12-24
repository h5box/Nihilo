/* comms.c - who a message belongs to. */

static void comms_heard(nh_part *p, chip *c, int talk, const nh_msg *m) {
    if (talk < TALK_SPI)
        usart_heard(p, c, talk - TALK_USART, m);
    else if (talk >= TALK_CAN && talk < TALK_USB)
        can_heard(p, c, talk - TALK_CAN, m);
    else if (talk == TALK_USB)
        usb_heard(p, c, m);
    else
        spi_heard(p, c, talk - TALK_SPI, m);
}

static void comms_sent(nh_part *p, chip *c, int talk, const nh_msg *m, bool good) {
    if (talk < TALK_SPI)
        usart_sent(p, c, talk - TALK_USART, m);
    else if (talk >= TALK_CAN && talk < TALK_USB)
        can_sent(p, c, talk - TALK_CAN, m, good);
    else if (talk == TALK_USB)
        usb_sent(p, c, m);
}
