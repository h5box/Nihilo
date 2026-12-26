/* All of a loader, in RAM. The flash behind it holds a table of partitions, one for data with a number in it, and an
 * application, which this never starts. */
#include <stdint.h>

#define ROM(at, result, ...) ((result(*)(__VA_ARGS__))(at))
#define print ROM(0x40000040, int, const char *, ...)
#define erase_sector ROM(0x40000128, int, uint32_t)
#define flash_write ROM(0x4000012c, int, uint32_t, const uint32_t *, int32_t)
#define flash_read ROM(0x40000130, int, uint32_t, uint32_t *, int32_t)

__attribute__((section(".first"), noreturn)) void loader(void) {
    enum { DATA = 0x9000, APPLICATION = 0x10000 };
    uint32_t count, beside;
    /* The watchdogs that a loader finds running, which the application is to stop */
    *(volatile uint32_t *)0x600080a8 = 0x50d83aa1;
    *(volatile uint32_t *)0x60008090 = 0;
    *(volatile uint32_t *)0x6001f064 = 0x50d83aa1;
    *(volatile uint32_t *)0x6001f048 = 0;
    flash_read(DATA, &count, 4);
    flash_read(DATA + 2048, &beside, 4);
    print("started %d, beside %x\n", count, beside);
    count++;
    int wrong = erase_sector(DATA / 4096) | flash_write(DATA, &count, 4);
    flash_read(DATA, &count, 4);
    flash_read(DATA + 2048, &beside, 4);
    print("now %d, beside %x, wrong %d\n", count, beside, wrong);
#ifdef CARELESS
    erase_sector(APPLICATION / 4096);
    flash_read(APPLICATION, &count, 1);
    print("the application begins with %x\n", count & 0xff);
#endif
    print("done\n");
    for (;;) {
    }
}
