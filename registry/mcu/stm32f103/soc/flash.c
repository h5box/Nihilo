/* flash.c - the interface of the flash, of which only the register for its wait states is here (RM 2.3.3). Erasing and
 * programming stand in a manual of its own (PM0075) and are refused. */

enum { FLASH_ACR = 0x00 };
#define LATENCY 7u
#define HLFCYA BIT(3)
#define PRFTBE BIT(4)
#define PRFTBS BIT(5)

static void flash_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    c->flash.acr = PRFTBE | PRFTBS;
}

static uint32_t flash_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    if (reg & ~3u) {
        refuse(p, "erasing and programming the flash (the registers of FLASH behind FLASH_ACR)");
        return 0;
    }
    stays(p, c, NEVER);
    return c->flash.acr >> 8 * reg & lanes(bytes);
}

static void flash_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    if (reg & ~3u) {
        refuse(p, "erasing and programming the flash (the registers of FLASH behind FLASH_ACR)");
        return;
    }
    value = merged(c->flash.acr, value, reg, bytes);
    if ((value & LATENCY) > 2)
        nh_fault(p, "LATENCY in FLASH_ACR is set to %u, but 2 is the most (RM 2.3.3)", (unsigned)(value & LATENCY));
    if (value & HLFCYA)
        refuse(p, "reading the flash in half cycles (HLFCYA in FLASH_ACR)");
    c->flash.acr = (value & (LATENCY | HLFCYA | PRFTBE)) | (value & PRFTBE ? PRFTBS : 0);
    clocks_update(p, c);
}

static const block_kind flash_kind = {.read = flash_read, .write = flash_write, .reset = flash_reset};

static bool flash_programs(const chip *c) {
    (void)c;
    return true; /* so that a write to its second address is refused as one, see bus_write() */
}

static void flash_store(nh_part *p, chip *c, uint32_t at, uint32_t value, int bytes) {
    (void)c, (void)at, (void)value, (void)bytes;
    nh_fault(p, "the flash is written, but programming it is not modelled for this chip");
}
