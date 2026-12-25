/* What programs made with ESP-IDF and esp-hal do before their first line: they ask the eFuses which chip it is, set
 * analog registers through the ROM, take away what forces supplies on, and unlock the flash. */
#include "hal.h"
#include "hal_timer.h"

#define REG(at) (*(volatile uint32_t *)(at))
#define ROM(at, type, ...) ((type(*)(__VA_ARGS__))(at))
#define print ROM(0x40000040, int, const char *, ...)
#define idle ROM(0x40000084, void, int)
#define i2c_read ROM(0x40001954, uint8_t, uint32_t, uint32_t, uint32_t)
#define i2c_read_mask ROM(0x40001958, uint8_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t)
#define i2c_write ROM(0x4000195c, void, uint32_t, uint32_t, uint32_t, uint32_t)
#define i2c_write_mask ROM(0x40001960, void, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t)
#define unlock ROM(0x40000140, int, void)
#define ANA_CONFIG REG(0x6000e044)
#define ANA_CONFIG2 REG(0x6000e048)
#define DIG_PWC REG(0x60008088)
#define DIG_ISO REG(0x6000808c)
#define EFUSE(n) REG(0x6000882c + 4 * (n))

int main(void) {
#ifdef ANALOG
    /* The PLL, the converter and the regulators. The emulator has no memory behind ANA_CONFIG, but the function of its
     * ROM that says which bit opens a block can be called: the table of pointers at 0x3fcdf5b8 has it at 376. */
    static const uint8_t blocks[] = {0x66, 0x69, 0x6d};
    for (int i = 0; i < 3; i++) {
        i2c_read(blocks[i], 0, 2);
        uint32_t opened = ~ANA_CONFIG;
        if (ANA_CONFIG == 0xffffff)
            opened = ((uint32_t(*)(uint8_t))REG(REG(0x3fcdf5b8) + 376))(blocks[i]);
        i2c_write(blocks[i], 0, 2, 0x50);
        i2c_write_mask(blocks[i], 0, 2, 6, 4, 5);
        print("block %x opened by %x\n", blocks[i], opened);
    }
    print("unlock %d\n", unlock());
#else
    for (int i = 0; i < 2; i++) {
        uint8_t block = i ? 0x6d : 0x69;
        i2c_read(block, 0, 5); /* this opens the block */
        i2c_write(block, 0, 5, 0xa5);
        i2c_write_mask(block, 0, 5, 6, 3, 9);
        print("%x %x %x\n", i2c_read(block, 0, 5), i2c_read_mask(block, 0, 5, 6, 3), i2c_read_mask(block, 0, 5, 7, 0));
    }
    print("address %x %x\n", EFUSE(7) & 0xffff, EFUSE(6));
    uint32_t minor = (EFUSE(11) >> 23 & 1) << 3 | (EFUSE(9) >> 18 & 7);
    print("revision %d.%d, package %d, flash %d\n", EFUSE(11) >> 24 & 3, minor, EFUSE(9) >> 21 & 7, EFUSE(9) >> 27 & 7);
    print("checks %d\n", EFUSE(5) & 3);
    DIG_PWC &= ~(1u << 20 | 1u << 18 | 1u << 12 | 1u << 22 | 1u << 14 | 1u << 4 | 1u << 16);
    DIG_ISO &= ~(1u << 31 | 1u << 29 | 1u << 23 | 1u << 25 | 1u << 27 | 1u << 14 | 1u << 12);
    print("supplies %x %x\n", DIG_PWC, DIG_ISO);
    /* The start of esp-hal, in its order: guards of the core, what a sleep may switch off, clocks of the radio */
    asm volatile("csrw 0x7a0, zero\n csrw 0x7a1, %0\n csrw 0x7a2, %1\n csrw 0x7a5, %2" ::"r"(0xc2), "r"(0x3fc817f1),
                 "r"(0x88));
    asm volatile("csrw 0x3b0, %0\n csrw 0x3b1, %1\n csrw 0x3a0, %2\n csrw 0x3b1, zero" ::"r"(0x0ff205ed),
                 "r"(0x0ff379c4), "r"(0x8b00));
    uint32_t trigger, entries, address;
    asm volatile("csrr %0, 0x7a1\n csrr %1, 0x3a0\n csrr %2, 0x3b1" : "=r"(trigger), "=r"(entries), "=r"(address));
    print("guards %x %x %x\n", trigger, entries, address);
    i2c_write(0x61, 0, 6, 0);
    static const uint32_t starts[][2] = {
        {0x60004f20, 0},          {0x60008024, 0x02010201}, {0x60008028, 0x02010201}, {0x60008030, 0x02010000},
        {0x600c40ac, 0},          {0x600020dc, 0},          {0x600030dc, 0},          {0x600c4008, 0},
        {0x6002609c, 0},          {0x600c000c, 0},          {0x600c0008, 4},          {0x60026000, 0},
        {0x60008070, 0x11580210}, {0x60008070, 0x31583618}, {0x600c0020, 0},          {0x600c0024, 0x01000000},
        {0x60008074, 0},          {0x60008074, 0x00400000}, {0x6001d054, 0},          {0x600050f0, 0},
        {0x60000034, 0},          {0x600080d4, 0},          {0x6001f0fc, 0x20000000},
    };
    for (size_t i = 0; i < sizeof starts / sizeof starts[0]; i++)
        REG(starts[i][0]) = starts[i][1];
    REG(0x60008080) |= 0x3fc000;
    REG(0x6001f000) |= 0x200;
    *(volatile uint8_t *)0x60006090 &= (uint8_t)~0x20;
    *(volatile uint8_t *)0x6001ccd4 &= (uint8_t)~0xaa;
    print("timer %x, wakes %x\n", REG(0x6001f000), REG(0x60008110));
    uint32_t before = hal_cycles();
    int locked = unlock();
    print("unlock %d after %d ms\n", locked, (hal_cycles() - before) / (hal_cycles_hertz() / 1000));
#endif
    print("done\n");
    idle(0);
    for (;;)
        hal_sleep_ms(100);
}
