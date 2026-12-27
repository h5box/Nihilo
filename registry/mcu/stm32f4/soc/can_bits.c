/* can_bits.c - how many bits a frame has that never leaves the chip: up to the third of the pause behind it, with
 * those that are stuffed in. `fast` are those between the bits BRS and the end of the checksum. */

typedef struct {
    uint8_t bit[29 + 11 + 8 * 64];
    uint32_t count;
} can_raw;

static void can_put(can_raw *r, uint32_t value, int width) {
    for (int i = width - 1; i >= 0; i--)
        r->bit[r->count++] = value >> i & 1;
}

/* With one more after five that are alike */
static uint32_t can_stuffed(const uint8_t *bit, uint32_t count) {
    uint32_t run = 0, last = 2, all = count;
    for (uint32_t i = 0; i < count; i++) {
        run = bit[i] == last ? run + 1 : 1;
        last = bit[i];
        if (run == 5) {
            all++;
            last = !last;
            run = 1;
        }
    }
    return all;
}

static uint32_t can_code(uint32_t length) {
    static const uint8_t longer[] = {12, 16, 20, 24, 32, 48, 64};
    uint32_t code = length < 9 ? length : 9;
    while (length > 8 && code < 15 && longer[code - 9] < length)
        code++;
    return code;
}

static uint32_t can_length(const nh_msg *m, uint32_t *fast) {
    can_raw r = {.count = 0};
    bool fd = m->flags & NH_FD, remote = !fd && (m->flags & NH_REMOTE);
    can_put(&r, 0, 1);
    if (m->flags & NH_EXTENDED) {
        can_put(&r, m->id >> 18, 11);
        can_put(&r, 3, 2);
        can_put(&r, m->id, 18);
        can_put(&r, remote, 1);
    } else {
        can_put(&r, m->id, 11);
        can_put(&r, (uint32_t)remote << 1, 2);
    }
    uint32_t arbitration = 0;
    if (fd) {
        can_put(&r, 2, 2);
        can_put(&r, m->fast_ps != 0, 1);
        arbitration = r.count;
        can_put(&r, 0, 1);
    } else {
        can_put(&r, 0, m->flags & NH_EXTENDED ? 2 : 1);
    }
    can_put(&r, can_code(m->length), 4);
    for (uint32_t k = 0; k < m->length && !remote; k++)
        can_put(&r, m->data[k], 8);
    *fast = 0;
    if (fd) {
        /* The count of what was stuffed, the checksum and its fixed bits, then its delimiter */
        uint32_t all = can_stuffed(r.bit, r.count) + (m->length > 16 ? 4 + 21 + 7 : 4 + 17 + 6) + 1;
        if (m->fast_ps)
            *fast = all - can_stuffed(r.bit, arbitration);
        return all - *fast + 12;
    }
    uint32_t crc = 0;
    for (uint32_t i = 0; i < r.count; i++)
        crc = (crc << 1 ^ ((crc >> 14 ^ r.bit[i]) & 1 ? 0x4599u : 0)) & 0x7fff;
    can_put(&r, crc, 15);
    return can_stuffed(r.bit, r.count) + 13; /* CRC delimiter, two of the acknowledge, seven of the end, three */
}

static nh_time can_lasts(const nh_msg *m) {
    uint32_t fast, slow = can_length(m, &fast);
    return slow * (nh_time)m->bit_ps + fast * (nh_time)m->fast_ps;
}
