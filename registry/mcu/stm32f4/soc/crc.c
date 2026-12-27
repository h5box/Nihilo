/* crc.c - the calculation unit for checksums. RM chapter 4: whole words, and one polynomial.
 *
 * A sum is there at once. The chip holds up for 4 cycles of HCLK who writes one word behind another or reads the sum
 * (RM 4.2 and 4.3), which is left out. */

enum { CRC_DR = 0, CRC_IDR = 4, CRC_CR = 8 };
#define CRC_POLYNOMIAL 0x04c11db7u

static void crc_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    c->crc.sum = 0xffffffffu;
    c->crc.kept = 0;
}

static uint32_t crc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    if (bytes != 4 || reg > CRC_CR) {
        no_register(p, "CRC", reg);
        return 0;
    }
    return reg == CRC_DR ? c->crc.sum : reg == CRC_IDR ? c->crc.kept : 0;
}

static void crc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (bytes != 4 || reg > CRC_CR) {
        no_register(p, "CRC", reg);
    } else if (reg == CRC_IDR) {
        c->crc.kept = (uint8_t)value;
    } else if (reg == CRC_CR) {
        if (value & 1)
            c->crc.sum = 0xffffffffu;
    } else {
        uint32_t sum = c->crc.sum ^ value;
        for (int i = 0; i < 32; i++)
            sum = sum << 1 ^ (sum >> 31 ? CRC_POLYNOMIAL : 0);
        c->crc.sum = sum;
    }
}

static const block_kind crc_kind = {.read = crc_read, .write = crc_write, .reset = crc_reset};
