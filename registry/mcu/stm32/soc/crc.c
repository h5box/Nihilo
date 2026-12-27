/* crc.c - the calculation unit for checksums. RM0440 chapter 16.
 *
 * A sum is there at once. The chip takes a cycle for each byte and holds up who reads earlier, which is
 * left out: 8 cycles at the most, with one word under way and one that waits (16.3.3). */

enum { CRC_DR = 0, CRC_IDR = 4, CRC_CR = 8, CRC_INIT = 0x10, CRC_POL = 0x14 };
#define CRC_RESET BIT(0)
#define CRC_REV_OUT BIT(7)
#define CRC_CR_BITS 0xf8u

static uint32_t turned_round(uint32_t v, int bits) {
    uint32_t r = 0;
    for (int i = 0; i < bits; i++)
        r |= (v >> i & 1) << (bits - 1 - i);
    return r;
}

/* What an AT32 has in another way, whose model takes this file: a byte of its own, and a first value that counts only
 * from the next reset of the unit. */
#ifndef CRC_IDR_BITS
#define CRC_IDR_BITS 0xffffffffu
#define CRC_INIT_COUNTS_AT_ONCE true
#endif

/* Bits of the polynomial, POLYSIZE */
static int crc_size(const chip *c) {
    static const uint8_t sizes[4] = {32, 16, 8, 7};
    return sizes[c->crc.cr >> 3 & 3];
}

static uint32_t crc_mask(const chip *c) {
    return 0xffffffffu >> (32 - crc_size(c));
}

static void crc_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(&c->crc, 0, sizeof c->crc);
    c->crc.sum = c->crc.init = 0xffffffffu;
    c->crc.polynomial = 0x04c11db7;
}

static uint32_t crc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = 0;
    switch (reg & ~3u) {
    case CRC_DR:
        word = c->crc.sum & crc_mask(c);
        if (c->crc.cr & CRC_REV_OUT)
            word = turned_round(word, crc_size(c));
        break;
    case CRC_IDR:
        word = c->crc.idr;
        break;
    case CRC_CR:
        word = c->crc.cr;
        break;
    case CRC_INIT:
        word = c->crc.init;
        break;
    case CRC_POL:
        word = c->crc.polynomial;
        break;
    default:
        no_register(p, "CRC", reg);
        break;
    }
    return word >> 8 * (reg & 3) & lanes(bytes);
}

/* One bit after the other, the highest first */
static void crc_take(nh_part *p, chip *c, uint32_t value, int bits) {
    int size = crc_size(c), reverse = (int)(c->crc.cr >> 5 & 3);
    uint32_t polynomial = c->crc.polynomial & crc_mask(c), sum = c->crc.sum & crc_mask(c);
    if (!(polynomial & 1))
        nh_fault(p, "the CRC unit does not work with an even polynomial, 0x%x (RM 16.3.3)", (unsigned)polynomial);
    if (reverse) {
        /* By 8, 16 or 32 bits. What is written is no wider than its access. */
        int unit = 4 << reverse < bits ? 4 << reverse : bits;
        uint32_t from = value, mask = 0xffffffffu >> (32 - unit);
        value = 0;
        for (int i = 0; i < bits; i += unit)
            value |= turned_round(from >> i & mask, unit) << i;
    }
    for (int i = bits - 1; i >= 0; i--) {
        bool over = (sum >> (size - 1) ^ value >> i) & 1;
        sum = (sum << 1 ^ (over ? polynomial : 0)) & crc_mask(c);
    }
    c->crc.sum = sum;
}

static void crc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if ((reg & ~3u) == CRC_DR) {
        if (reg & 3)
            nh_fault(p, "CRC_DR takes bytes and halves of a word at its lowest byte only (RM 16.3.3)");
        else
            crc_take(p, c, value, 8 * bytes);
        return;
    }
    if (bytes != 4) {
        nh_fault(p, "the CRC unit is written by %d bytes, but only takes words but for CRC_DR (RM 16.4)", bytes);
        return;
    }
    switch (reg) {
    case CRC_IDR:
        c->crc.idr = value & CRC_IDR_BITS;
        break;
    case CRC_CR:
        c->crc.cr = value & CRC_CR_BITS;
        if (value & CRC_RESET)
            c->crc.sum = c->crc.init;
        break;
    case CRC_INIT:
        c->crc.init = value;
        if (CRC_INIT_COUNTS_AT_ONCE) /* 16.3.3 */
            c->crc.sum = value;
        break;
    case CRC_POL:
        c->crc.polynomial = value;
        break;
    default:
        no_register(p, "CRC", reg);
        break;
    }
}

static const block_kind crc_kind = {.read = crc_read, .write = crc_write, .reset = crc_reset};
