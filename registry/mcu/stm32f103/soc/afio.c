/* afio.c - what brings the blocks of the STM32F103 to its pads (AFIO, RM 8.4), and who gets the interrupts of EXTI. */

enum { AFIO_EVCR = 0x00, AFIO_MAPR = 0x04, AFIO_EXTICR1 = 0x08, AFIO_EXTICR4 = 0x14 };
#define MAPR_BITS 0x0000ffffu /* the fields without those that only larger chips have */

/* Other pins for some blocks. Each pad is cut from what it had and connected anew. */
static void afio_map(nh_part *p, chip *c, uint32_t value) {
    if (value == c->mapr)
        return;
    uint32_t pads[PORTS];
    for (int n = 0; n < PORTS; n++) {
        pads[n] = port_bonded(c, n);
        pads_leave(p, c, n, pads[n]);
    }
    c->mapr = value;
    for (int n = 0; n < PORTS; n++)
        port_shape(p, c, n, pads[n]);
}

/* RM 8.4.2: these values "have no effect" or are not in the tables of 8.3 */
static uint32_t mapr_allowed(nh_part *p, const chip *c, uint32_t value) {
    static const struct {
        uint8_t at, value;
        const char *name;
    } none[] = {{4, 2, "USART3_REMAP"}, {6, 2, "TIM1_REMAP"}, {10, 1, "TIM3_REMAP"}, {13, 1, "CAN_REMAP"}};
    for (size_t i = 0; i < sizeof none / sizeof *none; i++)
        if ((value >> none[i].at & 3) == none[i].value)
            nh_fault(p, "%s in AFIO_MAPR is set to %u, which is not used (RM 8.4.2)", none[i].name, none[i].value);
    uint32_t swj = (value & SWJ_CFG) >> 24;
    if (swj == SWJ_ALL || swj == SWJ_NO_JTRST || swj == SWJ_NO_JTAG || swj == SWJ_OFF)
        return value & (MAPR_BITS | SWJ_CFG);
    nh_fault(p, "SWJ_CFG in AFIO_MAPR is set to %u, which has no effect (RM 8.4.2)", (unsigned)swj);
    return (value & MAPR_BITS) | (c->mapr & SWJ_CFG);
}

static void afio_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(c->exticr, 0, sizeof c->exticr);
    if (c->held) /* the ports, which come later, begin with it */
        c->mapr = 0;
    else
        afio_map(p, c, 0);
    ports_sort(c);
}

static uint32_t afio_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word >= AFIO_EXTICR1 && word <= AFIO_EXTICR4)
        value = c->exticr[(word - AFIO_EXTICR1) / 4];
    else if (word == AFIO_MAPR) /* RM 8.4.2: what SWJ_CFG reads as is not defined; here the state after a reset */
        value = c->mapr & ~SWJ_CFG;
    else if (word != AFIO_EVCR)
        no_register(p, "AFIO", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void afio_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    value = merged(afio_read(p, c, n, word, 4), value, reg & 3, bytes);
    if (word >= AFIO_EXTICR1 && word <= AFIO_EXTICR4) {
        c->exticr[(word - AFIO_EXTICR1) / 4] = value & 0xffff;
        ports_sort(c);
    } else if (word == AFIO_MAPR) {
        afio_map(p, c, mapr_allowed(p, c, value));
    } else if (word == AFIO_EVCR && value & BIT(7)) {
        refuse(p, "EVENTOUT at a pin (EVOE in AFIO_EVCR)");
    }
}

static const block_kind afio_kind = {.read = afio_read, .write = afio_write, .reset = afio_reset};

/* No block listens to a pad that it does not have as one of its functions. */
static bool pad_minds(const chip *c, int pad) {
    (void)c, (void)pad;
    return false;
}

static void pad_minded(nh_part *p, chip *c, int pad) {
    (void)p, (void)c, (void)pad;
}

/* RM table 53 and section 9.2.5, by line. Those above 18 are not there. */
static int exti_irq(int line) {
    static const uint8_t others[] = {IRQ_PVD, IRQ_RTC_ALARM, IRQ_USB_WAKEUP};
    return line <= 4    ? IRQ_EXTI0 + line
           : line <= 9  ? IRQ_EXTI9_5
           : line <= 15 ? IRQ_EXTI15_10
                        : others[line < 18 ? line - 16 : 2];
}
