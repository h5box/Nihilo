/* Functions of the ROM that an interrupt catches in the middle, and which it calls itself. */
#include "hal.h"
#include "hal_timer.h"

#define ROM(at, type, ...) ((type(*)(__VA_ARGS__))(at))
#define print ROM(0x40000040, int, const char *, ...)
#define delay_us ROM(0x40000050, void, uint32_t)
#define copy ROM(0x40000358, void, void *, const void *, uint32_t)
#define same ROM(0x40000360, int, const void *, const void *, uint32_t)
#define length ROM(0x40000374, uint32_t, const char *)
#define divide ROM(0x400008ac, uint64_t, uint64_t, uint64_t)

static volatile uint32_t beats, wrong;
static uint32_t from[512], to[512], beneath[16];

static void beat(void *context) {
    (void)context;
    beats++;
    copy(beneath, from + beats % 256, 64);
    if (same(beneath, from + beats % 256, 64) || length("twelve of it") != 12)
        wrong++;
    delay_us(20);
    /* The FIFO of the ROM's port is full most of the time, so this waits for it as well. */
    if (beats % 64 == 0)
        print("<%d>", 7);
}

static __attribute__((noinline, used)) void work(void) {
    *(volatile uint16_t *)0x3fcdffd0 = 0x100; /* to UART0 alone */
    ROM(0x40000048, void, void)();
    ROM(0x4000004c, void, void *)(0);
    ROM(0x40000588, void, uint32_t)(hal_cycles_hertz() / 1000000);
    for (uint32_t i = 0; i < 512; i++)
        from[i] = i * 0x01000193;
    hal_every(10000, beat, 0);
    for (int i = 0; i < 40; i++)
        print("line %02d of a text that is longer than the buffer %08x\n", i, i * 0x11111);
    for (int i = 0; i < 200; i++) {
        to[511] = 0;
        copy(to, from, sizeof to);
        if (same(to, from, sizeof to) || divide(1234567890123456789, 1000000007) != 1234567881)
            wrong++;
    }
    uint32_t begins = hal_micros();
    delay_us(5000);
    uint32_t took = hal_micros() - begins, seen = beats;
    print("\ndelay %s, beats %s, wrong %d\ndone\n", took >= 5000 && took < 5100 ? "right" : "wrong",
          seen > 500 ? "right" : "wrong", wrong);
    for (;;)
        ;
}

int main(void) {
    __asm__("li t0, 0x2000\n sub sp, sp, t0\n call work"); /* below what the ROM keeps at the end of the RAM */
    for (;;)
        ;
}
