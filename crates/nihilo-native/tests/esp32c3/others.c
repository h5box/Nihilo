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
    uint32_t before = hal_cycles();
    int locked = unlock();
    print("unlock %d after %d ms\n", locked, (hal_cycles() - before) / (hal_cycles_hertz() / 1000));
#endif
    print("done\n");
    idle(0);
    for (;;)
        hal_sleep_ms(100);
}
