/* tamp.c - the backup registers of TAMP (RM chapter 38, RM0444 chapter 31): words that a program finds again after a
 * reset, for they belong to the domain of the clock.
 *
 * Left out and refused: watching pins. The internal tampers are on after a reset of the domain, as in a real chip, and
 * never find anything here. */

enum {
    TAMP_CR1 = 0x00,
    TAMP_CR2 = 0x04,
    TAMP_FLTCR = 0x0c,
    TAMP_IER = 0x2c,
    TAMP_SR = 0x30,
    TAMP_MISR = 0x34,
    TAMP_SCR = 0x3c,
    TAMP_BKP0R = 0x100,
};
#define TAMP_INSIDE 0xffff0000u /* of TAMP_CR1 and TAMP_IER */

static uint32_t tamp_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word >= TAMP_BKP0R && word < TAMP_BKP0R + 4 * BACKUPS)
        value = c->rtc.backup[(word - TAMP_BKP0R) / 4];
    else if (word == TAMP_CR1)
        value = TAMP_INSIDE & ~c->rtc.tampers_off;
    else if (word == TAMP_IER)
        value = c->rtc.tampers_told;
    else if (word > TAMP_SCR)
        no_register(p, "TAMP", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void tamp_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    if (bytes != 4)
        value = merged(tamp_read(p, c, n, word, 4), value, reg & 3, bytes);
    if (!(c->pwr.cr1 & BIT(8))) {
        nh_fault(p, "TAMP is written while DBP in PWR_CR1 protects it (" CITE("38.3.3", "31.3.3") ")");
        return;
    }
    if (word >= TAMP_BKP0R && word < TAMP_BKP0R + 4 * BACKUPS) {
        c->rtc.backup[(word - TAMP_BKP0R) / 4] = value;
    } else if (word == TAMP_CR1 || word == TAMP_IER) {
        if (value & ~TAMP_INSIDE)
            refuse(p, "a pin that TAMP watches");
        if (word == TAMP_CR1)
            c->rtc.tampers_off = TAMP_INSIDE & ~value;
        else
            c->rtc.tampers_told = TAMP_INSIDE & value;
    } else if (word == TAMP_CR2 || word == TAMP_FLTCR) {
        if (value)
            refuse(p, "how TAMP watches its pins (TAMP_CR2, TAMP_FLTCR)");
    } else if (word > TAMP_SCR) {
        no_register(p, "TAMP", reg);
    }
}

static const block_kind tamp_kind = {.read = tamp_read, .write = tamp_write};
