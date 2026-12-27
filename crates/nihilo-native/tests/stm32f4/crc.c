/* crc.c - the calculation unit for checksums. RM chapter 4. What it has to give are published sums of the CRC-32 of
 * Ethernet, which takes the lowest bit of each byte first and turns the result round. */
#include "rig.h"

enum { CRC = 0x40023000, DR = CRC, KEPT = CRC + 4, CR = CRC + 8 };

static uint32_t turned(uint32_t v) {
    uint32_t r = 0;
    for (int i = 0; i < 32; i++)
        r |= (v >> i & 1) << (31 - i);
    return r;
}

TEST(sums) {
    rig_start();
    get(DR);
    expect_fault("CRC is used while its clock is off");
    set_bits(RCC_AHB1ENR, BIT(12));
    CHECK(get(DR) == 0xffffffff && get(KEPT) == 0 && get(CR) == 0);
    set(DR, 0);
    CHECK(get(DR) == 0xc704dd7b && turned(~get(DR)) == 0x2144df1c); /* of four bytes of 0 */
    set(CR, 1);
    CHECK(get(DR) == 0xffffffff && get(CR) == 0);
    set(DR, turned(0x34333231));
    set(DR, turned(0x38373635));
    CHECK(turned(~get(DR)) == 0x9ae0daaf); /* of "12345678" */
    set(DR, get(DR));
    CHECK(get(DR) == 0);
}

TEST(resets) {
    rig_start();
    set_bits(RCC_AHB1ENR, BIT(12));
    set(KEPT, 0x1234);
    set(DR, 5);
    CHECK(get(KEPT) == 0x34);
    set(CR, 1);
    CHECK(get(KEPT) == 0x34); /* 4.4.2 */
    set(RCC_AHB1RSTR, BIT(12));
    set(RCC_AHB1RSTR, 0);
    CHECK(get(KEPT) == 0 && get(DR) == 0xffffffff);
    no_fault();
    set8(DR, 1);
    expect_fault("CRC has no such register");
}

int main(void) {
    RUN(sums);
    RUN(resets);
    return verdict();
}
