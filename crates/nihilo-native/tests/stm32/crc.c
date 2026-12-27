/* crc.c - the calculation unit for checksums. RM chapter 16. The sums are the published check values of
 * well-known codes over the nine characters "123456789", as in the catalogue of parametrised CRCs. */
#include "rig.h"

#include <string.h>

#define CRC 0x40023000u
#define DR (CRC + 0)
#define KEPT (CRC + 4)
#define CR (CRC + 8)
#define INIT (CRC + 0x10)
#define POL (CRC + 0x14)
#define RESET BIT(0)
enum { SIZE_32, SIZE_16, SIZE_8, SIZE_7 };
#define SIZE(n) ((uint32_t)(n) << 3)
#define BY_BYTES (1u << 5)
#define BY_HALVES (2u << 5)
#define BY_WORDS (3u << 5)
#define REV_OUT BIT(7)

static const uint8_t digits[] = "123456789";

static void start(void) {
    rig_start();
    rig_fast();
    set_bits(RCC_AHB1ENR, BIT(12));
}

static uint32_t sum(uint32_t cr, uint32_t polynomial, uint32_t init) {
    set(POL, polynomial);
    set(INIT, init);
    set(CR, cr | RESET);
    for (int i = 0; i < 9; i++)
        set8(DR, digits[i]);
    return get(DR);
}

TEST(resets) {
    start();
    CHECK(get(DR) == 0xffffffff && get(KEPT) == 0 && get(CR) == 0);
    CHECK(get(INIT) == 0xffffffff && get(POL) == 0x04c11db7);
}

TEST(known_codes) {
    start();
    CHECK(sum(0, 0x04c11db7, 0xffffffff) == 0x0376e6e7);                      /* CRC-32/MPEG-2 */
    CHECK(~sum(0, 0x04c11db7, 0xffffffff) == 0xfc891918);                     /* CRC-32/BZIP2 */
    CHECK(~sum(BY_BYTES | REV_OUT, 0x04c11db7, 0xffffffff) == 0xcbf43926);    /* CRC-32, Ethernet */
    CHECK(~sum(BY_BYTES | REV_OUT, 0x1edc6f41, 0xffffffff) == 0xe3069283);    /* CRC-32C */
    CHECK(sum(SIZE(SIZE_16), 0x1021, 0xffff) == 0x29b1);                      /* CRC-16/CCITT-FALSE */
    CHECK(sum(SIZE(SIZE_16), 0x1021, 0) == 0x31c3);                           /* CRC-16/XMODEM */
    CHECK(sum(SIZE(SIZE_16) | BY_BYTES | REV_OUT, 0x8005, 0xffff) == 0x4b37); /* CRC-16/MODBUS */
    CHECK(sum(SIZE(SIZE_8), 0x07, 0) == 0xf4);                                /* CRC-8/SMBUS */
    CHECK(sum(SIZE(SIZE_8) | BY_BYTES | REV_OUT, 0x31, 0) == 0xa1);           /* CRC-8/MAXIM */
    CHECK(sum(SIZE(SIZE_7), 0x09, 0) == 0x75);                                /* CRC-7/MMC */
}

/* The same characters by words and halves of them: the highest byte goes first. */
TEST(widths) {
    start();
    set(CR, RESET);
    set(DR, 0x31323334);
    set16(DR, 0x3536);
    set16(DR, 0x3738);
    set8(DR, 0x39);
    CHECK(get(DR) == 0x0376e6e7);
    CHECK(get16(DR) == 0xe6e7 && get8(DR) == 0xe7);
    /* As memory has them, with the first at the lowest address: reversed as a whole, bytes and bits come right. */
    set(CR, RESET | BY_WORDS | REV_OUT);
    set(DR, 0x34333231);
    set(DR, 0x38373635);
    set8(DR, 0x39);
    CHECK(~get(DR) == 0xcbf43926);
    /* 16.3.3: 0x1A2B3C4D is turned round by bytes, halves and as a whole. */
    static const struct {
        uint32_t how, same;
    } ways[] = {{BY_BYTES, 0x58d43cb2}, {BY_HALVES, 0xd458b23c}, {BY_WORDS, 0xb23cd458}};
    for (int i = 0; i < 3; i++) {
        set(CR, RESET | ways[i].how);
        set(DR, 0x1a2b3c4d);
        uint32_t turned = get(DR);
        set(CR, RESET);
        set(DR, ways[i].same);
        CHECK(get(DR) == turned);
    }
}

TEST(registers) {
    start();
    set(KEPT, 0x12345678);
    set(INIT, 0x11223344); /* fills the data register too */
    CHECK(get(DR) == 0x11223344);
    set(CR, REV_OUT); /* the example of 16.3.3 */
    CHECK(get(DR) == 0x22cc4488);
    set(DR, 1);
    CHECK(get(DR) != 0x22cc4488);
    set(CR, REV_OUT | RESET);
    CHECK(get(DR) == 0x22cc4488 && get(CR) == REV_OUT);
    CHECK(get(KEPT) == 0x12345678);
}

TEST(dma) {
    start();
    uint32_t from = 0x20000100;
    set_bits(RCC_AHB1ENR, MHZ > 64 ? 7 : 1); /* DMA2 and DMAMUX have clocks of their own on the STM32G4 */
    memcpy(rig_ram() + 0x100, digits, 9);
    set(CR, RESET);
    set(CPAR(DMA1, 1), from); /* from memory to memory, PAR is where it reads */
    set(CMAR(DMA1, 1), DR);
    set(CNDTR(DMA1, 1), 9);
    set(CCR_(DMA1, 1), BIT(14) | 1 << 6 | 1);
    run_for(5 * NH_US);
    CHECK(get(CNDTR(DMA1, 1)) == 0);
    CHECK(get(DR) == 0x0376e6e7);
}

TEST(misuse) {
    start();
    set(POL, 0x04c11db6);
    set(DR, 1);
    expect_fault("even polynomial");
    set(POL, 0x04c11db7);
    set8(DR + 1, 1);
    expect_fault("at its lowest byte only");
    set16(CR, 1);
    expect_fault("only takes words");
    get(CRC + 0xc);
    expect_fault("no such register");
}

int main(void) {
    RUN(resets);
    RUN(known_codes);
    RUN(widths);
    RUN(registers);
    RUN(dma);
    RUN(misuse);
    return verdict();
}
