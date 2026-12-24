/* Loops whose speed matters. COMPUTE rounds of a checksum over 4 KiB, WAIT for so many
 * ns for a flag of which the chip says nothing, or PAUSES like those between two bits of
 * a bus, by a counter that the chip has explained. */
#include "chip_registers.h"
#include "firmware.h"

#ifdef COMPUTE
static uint8_t data[4096];

static uint32_t crc32(uint32_t crc) {
    crc = ~crc;
    for (uint32_t i = 0; i < sizeof data; i++) {
        crc ^= data[i];
        for (int k = 0; k < 8; k++)
            crc = crc >> 1 ^ (crc & 1 ? 0xedb88320 : 0);
    }
    return ~crc;
}

int main(void) {
    for (uint32_t i = 0; i < sizeof data; i++)
        data[i] = (uint8_t)(i ^ i >> 5);
    uint32_t crc = 0;
    for (int round = 0; round < COMPUTE; round++)
        crc = crc32(crc);
    put(&crc, sizeof crc);
    return 42;
}
#elif defined(PAUSES)
int main(void) {
    CHIP(REG_PACE) = 1;
    for (uint32_t i = 0; i < PAUSES; i++) {
        uint32_t since = CHIP(REG_COUNT);
        while (CHIP(REG_COUNT) - since < 120)
            ;
        CHIP(REG_SCRATCH) = i;
    }
    return 42;
}
#else
int main(void) {
    CHIP(REG_READY) = WAIT;
    while (!CHIP(REG_READY))
        ;
    return 42;
}
#endif
