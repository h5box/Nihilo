/* comms.c - who a message belongs to. */

static void comms_heard(nh_part *p, chip *c, int talk, const nh_msg *m) {
    if (talk < TALK_SPI)
        usart_heard(p, c, talk - TALK_USART, m);
    else
        spi_heard(p, c, talk - TALK_SPI, m);
}

static void comms_sent(nh_part *p, chip *c, int talk, const nh_msg *m, bool good) {
    (void)good;
    if (talk < TALK_SPI)
        usart_sent(p, c, talk - TALK_USART, m);
}
