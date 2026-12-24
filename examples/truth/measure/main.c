/* Measures the chip that it runs on. Sent a letter, it answers with lines `name value`, then `done`. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_spi.h"
#include "hal_store.h"
#include "hal_timer.h"
#include "hal_usb.h"

__attribute__((always_inline)) static inline uint32_t now(void) {
    uint32_t v;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(v));
    return v;
}

/* Not those of irq.h, which would bring everything here into RAM. */
__attribute__((always_inline)) static inline uint32_t irq_off(void) {
    uint32_t was;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(was) : : "memory");
    return was & 8;
}

__attribute__((always_inline)) static inline void irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

static void number(int32_t value) {
    char text[12];
    int at = sizeof text - 1;
    uint32_t rest = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest);
    if (value < 0)
        text[--at] = '-';
    hal_usb_puts(BOARD_HOST, text + at);
}

static void say(const char *name, int32_t value) {
    hal_usb_puts(BOARD_HOST, name);
    hal_usb_puts(BOARD_HOST, " ");
    number(value);
    hal_usb_puts(BOARD_HOST, "\r\n");
}

typedef uint32_t block(void *p, uint32_t x, uint32_t y);

/* Cycles from in front of the first to behind the last of `count` times `body`; all instructions of
 * 32 bits unless they say otherwise, and in front of them the start of a line of the cache. */
#define BLOCK(name, where, count, body)                                                                                \
    __attribute__((naked, noinline, used, section(where))) static uint32_t name(                                       \
        __attribute__((unused)) void *p, __attribute__((unused)) uint32_t x, __attribute__((unused)) uint32_t y) {     \
        __asm__(".option push\n .option norvc\n j 1f\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n"         \
                "1: csrr a4, 0x7e2\n .rept " #count "\n" body "\n .endr\n csrr a5, 0x7e2\n sub a0, a5, a4\n ret\n"     \
                " 9: jr t0\n .option pop");                                                                            \
    }

BLOCK(ram_nothing, ".ramcode", 64, "")
BLOCK(rom_nothing, ".text.truth", 64, "")
BLOCK(ram_add, ".ramcode", 64, "add a3, a1, a2")
BLOCK(rom_add, ".text.truth", 64, "add a3, a1, a2")
BLOCK(ram_add16, ".ramcode", 64, ".option rvc\n c.add a3, a1\n .option norvc")
BLOCK(rom_add16, ".text.truth", 64, ".option rvc\n c.add a3, a1\n .option norvc")
BLOCK(ram_chain, ".ramcode", 64, "add a1, a1, a2")
BLOCK(rom_chain, ".text.truth", 64, "add a1, a1, a2")
BLOCK(ram_mul, ".ramcode", 64, "mul a3, a1, a2")
BLOCK(rom_mul, ".text.truth", 64, "mul a3, a1, a2")
BLOCK(ram_mulh, ".ramcode", 64, "mulh a3, a1, a2")
BLOCK(rom_mulh, ".text.truth", 64, "mulh a3, a1, a2")
BLOCK(ram_mul_use, ".ramcode", 64, "mul a3, a1, a2\n add a3, a3, a1")
BLOCK(rom_mul_use, ".text.truth", 64, "mul a3, a1, a2\n add a3, a3, a1")
BLOCK(ram_divu, ".ramcode", 64, "divu a3, a1, a2")
BLOCK(rom_divu, ".text.truth", 64, "divu a3, a1, a2")
BLOCK(ram_rem, ".ramcode", 64, "rem a3, a1, a2")
BLOCK(rom_rem, ".text.truth", 64, "rem a3, a1, a2")
BLOCK(ram_lw, ".ramcode", 64, "lw a3, 0(a0)")
BLOCK(rom_lw, ".text.truth", 64, "lw a3, 0(a0)")
BLOCK(ram_lw_use, ".ramcode", 64, "lw a3, 0(a0)\n add a3, a3, a1")
BLOCK(rom_lw_use, ".text.truth", 64, "lw a3, 0(a0)\n add a3, a3, a1")
BLOCK(ram_lw_nop_use, ".ramcode", 64, "lw a3, 0(a0)\n add t1, a1, a2\n add a3, a3, a1")
BLOCK(rom_lw_nop_use, ".text.truth", 64, "lw a3, 0(a0)\n add t1, a1, a2\n add a3, a3, a1")
BLOCK(ram_lb, ".ramcode", 64, "lb a3, 1(a0)")
BLOCK(rom_lb, ".text.truth", 64, "lb a3, 1(a0)")
BLOCK(ram_sw, ".ramcode", 64, "sw a1, 0(a0)")
BLOCK(rom_sw, ".text.truth", 64, "sw a1, 0(a0)")
BLOCK(ram_sw_lw, ".ramcode", 64, "sw a1, 0(a0)\n lw a3, 0(a0)")
BLOCK(rom_sw_lw, ".text.truth", 64, "sw a1, 0(a0)\n lw a3, 0(a0)")
BLOCK(ram_not_taken, ".ramcode", 64, "bne x0, x0, 1f\n 1:")
BLOCK(rom_not_taken, ".text.truth", 64, "bne x0, x0, 1f\n 1:")
BLOCK(ram_taken, ".ramcode", 64, "beq x0, x0, 1f\n 1:")
BLOCK(rom_taken, ".text.truth", 64, "beq x0, x0, 1f\n 1:")
BLOCK(ram_taken_over, ".ramcode", 64, "beq x0, x0, 1f\n nop\n 1:")
BLOCK(rom_taken_over, ".text.truth", 64, "beq x0, x0, 1f\n nop\n 1:")
BLOCK(ram_jump, ".ramcode", 64, "j 1f\n 1:")
BLOCK(rom_jump, ".text.truth", 64, "j 1f\n 1:")
BLOCK(ram_call_return, ".ramcode", 64, "jal t0, 9f")
BLOCK(rom_call_return, ".text.truth", 64, "jal t0, 9f")
BLOCK(ram_csr, ".ramcode", 64, "csrr a3, mstatus")
BLOCK(rom_csr, ".text.truth", 64, "csrr a3, mstatus")
BLOCK(line_code, ".text.truth", 512, "nop")
BLOCK(flush, ".text.truth", 4608, "nop")
__attribute__((naked, noinline, used, section(".text.truth"))) static uint32_t scattered_first(void) {
    __asm__(
        ".option push\n .option norvc\n csrr a4, 0x7e2\n j first_10\n .balign 32\n first_0: j first_21\n .balign 32\n "
        "first_1: j first_16\n .balign 32\n first_2: j first_13\n .balign 32\n first_3: j first_63\n .balign 32\n "
        "first_4: j first_3\n .balign 32\n first_5: j first_2\n .balign 32\n first_6: j first_34\n .balign 32\n "
        "first_7: j first_36\n .balign 32\n first_8: j first_22\n .balign 32\n first_9: j first_60\n .balign 32\n "
        "first_10: j first_20\n .balign 32\n first_11: j first_54\n .balign 32\n first_12: j first_31\n .balign 32\n "
        "first_13: j first_32\n .balign 32\n first_14: j first_7\n .balign 32\n first_15: j first_57\n .balign 32\n "
        "first_16: j first_8\n .balign 32\n first_17: j first_48\n .balign 32\n first_18: j first_33\n .balign 32\n "
        "first_19: j first_56\n .balign 32\n first_20: j first_12\n .balign 32\n first_21: j first_1\n .balign 32\n "
        "first_22: j first_11\n .balign 32\n first_23: j first_6\n .balign 32\n first_24: j first_29\n .balign 32\n "
        "first_25: j first_9\n .balign 32\n first_26: j first_27\n .balign 32\n first_27: j first_5\n .balign 32\n "
        "first_28: j first_49\n .balign 32\n first_29: j first_18\n .balign 32\n first_30: j first_28\n .balign 32\n "
        "first_31: j first_50\n .balign 32\n first_32: j first_58\n .balign 32\n first_33: j first_30\n .balign 32\n "
        "first_34: j first_52\n .balign 32\n first_35: j first_47\n .balign 32\n first_36: j first_51\n .balign 32\n "
        "first_37: j first_23\n .balign 32\n first_38: j first_59\n .balign 32\n first_39: j first_14\n .balign 32\n "
        "first_40: j first_17\n .balign 32\n first_41: j first_out\n .balign 32\n first_42: j first_24\n .balign 32\n "
        "first_43: j first_45\n .balign 32\n first_44: j first_40\n .balign 32\n first_45: j first_0\n .balign 32\n "
        "first_46: j first_35\n .balign 32\n first_47: j first_15\n .balign 32\n first_48: j first_38\n .balign 32\n "
        "first_49: j first_61\n .balign 32\n first_50: j first_55\n .balign 32\n first_51: j first_46\n .balign 32\n "
        "first_52: j first_4\n .balign 32\n first_53: j first_42\n .balign 32\n first_54: j first_53\n .balign 32\n "
        "first_55: j first_19\n .balign 32\n first_56: j first_43\n .balign 32\n first_57: j first_26\n .balign 32\n "
        "first_58: j first_37\n .balign 32\n first_59: j first_62\n .balign 32\n first_60: j first_41\n .balign 32\n "
        "first_61: j first_44\n .balign 32\n first_62: j first_39\n .balign 32\n first_63: j first_25\n .balign 32\n "
        "first_out: csrr a5, 0x7e2\n sub a0, a5, a4\n ret\n .option pop");
}
__attribute__((naked, noinline, used, section(".text.truth"))) static uint32_t scattered_last(void) {
    __asm__(
        ".option push\n .option norvc\n csrr a4, 0x7e2\n j last_35\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n last_0: j last_55\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_1: j last_29\n .balign "
        "32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_2: j last_42\n .balign 32\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n nop\n last_3: j last_53\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_4: j last_38\n "
        ".balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_5: j last_61\n .balign 32\n nop\n nop\n nop\n "
        "nop\n nop\n nop\n nop\n last_6: j last_16\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_7: j "
        "last_4\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_8: j last_27\n .balign 32\n nop\n nop\n "
        "nop\n nop\n nop\n nop\n nop\n last_9: j last_60\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "last_10: j last_26\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_11: j last_50\n .balign 32\n "
        "nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_12: j last_30\n .balign 32\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n nop\n last_13: j last_59\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_14: j last_25\n "
        ".balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_15: j last_19\n .balign 32\n nop\n nop\n nop\n "
        "nop\n nop\n nop\n nop\n last_16: j last_24\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_17: "
        "j last_12\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_18: j last_28\n .balign 32\n nop\n "
        "nop\n nop\n nop\n nop\n nop\n nop\n last_19: j last_46\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n last_20: j last_45\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_21: j last_31\n "
        ".balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_22: j last_40\n .balign 32\n nop\n nop\n nop\n "
        "nop\n nop\n nop\n nop\n last_23: j last_58\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_24: "
        "j last_13\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_25: j last_47\n .balign 32\n nop\n "
        "nop\n nop\n nop\n nop\n nop\n nop\n last_26: j last_32\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n last_27: j last_37\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_28: j last_63\n "
        ".balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_29: j last_52\n .balign 32\n nop\n nop\n nop\n "
        "nop\n nop\n nop\n nop\n last_30: j last_48\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_31: "
        "j last_33\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_32: j last_7\n .balign 32\n nop\n "
        "nop\n nop\n nop\n nop\n nop\n nop\n last_33: j last_62\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n last_34: j last_23\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_35: j last_6\n .balign "
        "32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_36: j last_5\n .balign 32\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n nop\n last_37: j last_54\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_38: j last_18\n "
        ".balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_39: j last_1\n .balign 32\n nop\n nop\n nop\n "
        "nop\n nop\n nop\n nop\n last_40: j last_20\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_41: "
        "j last_17\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_42: j last_51\n .balign 32\n nop\n "
        "nop\n nop\n nop\n nop\n nop\n nop\n last_43: j last_56\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n last_44: j last_11\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_45: j last_2\n .balign "
        "32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_46: j last_out\n .balign 32\n nop\n nop\n nop\n nop\n "
        "nop\n nop\n nop\n last_47: j last_57\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_48: j "
        "last_39\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_49: j last_44\n .balign 32\n nop\n "
        "nop\n nop\n nop\n nop\n nop\n nop\n last_50: j last_15\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n last_51: j last_9\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_52: j last_43\n .balign "
        "32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_53: j last_34\n .balign 32\n nop\n nop\n nop\n nop\n "
        "nop\n nop\n nop\n last_54: j last_14\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_55: j "
        "last_41\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_56: j last_8\n .balign 32\n nop\n nop\n "
        "nop\n nop\n nop\n nop\n nop\n last_57: j last_22\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n "
        "last_58: j last_0\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_59: j last_3\n .balign 32\n "
        "nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_60: j last_10\n .balign 32\n nop\n nop\n nop\n nop\n nop\n "
        "nop\n nop\n last_61: j last_49\n .balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_62: j last_36\n "
        ".balign 32\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n last_63: j last_21\n .balign 32\n last_out: csrr a5, "
        "0x7e2\n sub a0, a5, a4\n ret\n .option pop");
}
static const uint32_t table[1024] __attribute__((aligned(32))) = {
    0x0,        0x9e3779b1, 0x3c6ef362, 0xdaa66d13, 0x78dde6c4, 0x17156075, 0xb54cda26, 0x538453d7, 0xf1bbcd88,
    0x8ff34739, 0x2e2ac0ea, 0xcc623a9b, 0x6a99b44c, 0x8d12dfd,  0xa708a7ae, 0x4540215f, 0xe3779b10, 0x81af14c1,
    0x1fe68e72, 0xbe1e0823, 0x5c5581d4, 0xfa8cfb85, 0x98c47536, 0x36fbeee7, 0xd5336898, 0x736ae249, 0x11a25bfa,
    0xafd9d5ab, 0x4e114f5c, 0xec48c90d, 0x8a8042be, 0x28b7bc6f, 0xc6ef3620, 0x6526afd1, 0x35e2982,  0xa195a333,
    0x3fcd1ce4, 0xde049695, 0x7c3c1046, 0x1a7389f7, 0xb8ab03a8, 0x56e27d59, 0xf519f70a, 0x935170bb, 0x3188ea6c,
    0xcfc0641d, 0x6df7ddce, 0xc2f577f,  0xaa66d130, 0x489e4ae1, 0xe6d5c492, 0x850d3e43, 0x2344b7f4, 0xc17c31a5,
    0x5fb3ab56, 0xfdeb2507, 0x9c229eb8, 0x3a5a1869, 0xd891921a, 0x76c90bcb, 0x1500857c, 0xb337ff2d, 0x516f78de,
    0xefa6f28f, 0x8dde6c40, 0x2c15e5f1, 0xca4d5fa2, 0x6884d953, 0x6bc5304,  0xa4f3ccb5, 0x432b4666, 0xe162c017,
    0x7f9a39c8, 0x1dd1b379, 0xbc092d2a, 0x5a40a6db, 0xf878208c, 0x96af9a3d, 0x34e713ee, 0xd31e8d9f, 0x71560750,
    0xf8d8101,  0xadc4fab2, 0x4bfc7463, 0xea33ee14, 0x886b67c5, 0x26a2e176, 0xc4da5b27, 0x6311d4d8, 0x1494e89,
    0x9f80c83a, 0x3db841eb, 0xdbefbb9c, 0x7a27354d, 0x185eaefe, 0xb69628af, 0x54cda260, 0xf3051c11, 0x913c95c2,
    0x2f740f73, 0xcdab8924, 0x6be302d5, 0xa1a7c86,  0xa851f637, 0x46896fe8, 0xe4c0e999, 0x82f8634a, 0x212fdcfb,
    0xbf6756ac, 0x5d9ed05d, 0xfbd64a0e, 0x9a0dc3bf, 0x38453d70, 0xd67cb721, 0x74b430d2, 0x12ebaa83, 0xb1232434,
    0x4f5a9de5, 0xed921796, 0x8bc99147, 0x2a010af8, 0xc83884a9, 0x666ffe5a, 0x4a7780b,  0xa2def1bc, 0x41166b6d,
    0xdf4de51e, 0x7d855ecf, 0x1bbcd880, 0xb9f45231, 0x582bcbe2, 0xf6634593, 0x949abf44, 0x32d238f5, 0xd109b2a6,
    0x6f412c57, 0xd78a608,  0xabb01fb9, 0x49e7996a, 0xe81f131b, 0x86568ccc, 0x248e067d, 0xc2c5802e, 0x60fcf9df,
    0xff347390, 0x9d6bed41, 0x3ba366f2, 0xd9dae0a3, 0x78125a54, 0x1649d405, 0xb4814db6, 0x52b8c767, 0xf0f04118,
    0x8f27bac9, 0x2d5f347a, 0xcb96ae2b, 0x69ce27dc, 0x805a18d,  0xa63d1b3e, 0x447494ef, 0xe2ac0ea0, 0x80e38851,
    0x1f1b0202, 0xbd527bb3, 0x5b89f564, 0xf9c16f15, 0x97f8e8c6, 0x36306277, 0xd467dc28, 0x729f55d9, 0x10d6cf8a,
    0xaf0e493b, 0x4d45c2ec, 0xeb7d3c9d, 0x89b4b64e, 0x27ec2fff, 0xc623a9b0, 0x645b2361, 0x2929d12,  0xa0ca16c3,
    0x3f019074, 0xdd390a25, 0x7b7083d6, 0x19a7fd87, 0xb7df7738, 0x5616f0e9, 0xf44e6a9a, 0x9285e44b, 0x30bd5dfc,
    0xcef4d7ad, 0x6d2c515e, 0xb63cb0f,  0xa99b44c0, 0x47d2be71, 0xe60a3822, 0x8441b1d3, 0x22792b84, 0xc0b0a535,
    0x5ee81ee6, 0xfd1f9897, 0x9b571248, 0x398e8bf9, 0xd7c605aa, 0x75fd7f5b, 0x1434f90c, 0xb26c72bd, 0x50a3ec6e,
    0xeedb661f, 0x8d12dfd0, 0x2b4a5981, 0xc981d332, 0x67b94ce3, 0x5f0c694,  0xa4284045, 0x425fb9f6, 0xe09733a7,
    0x7ecead58, 0x1d062709, 0xbb3da0ba, 0x59751a6b, 0xf7ac941c, 0x95e40dcd, 0x341b877e, 0xd253012f, 0x708a7ae0,
    0xec1f491,  0xacf96e42, 0x4b30e7f3, 0xe96861a4, 0x879fdb55, 0x25d75506, 0xc40eceb7, 0x62464868, 0x7dc219,
    0x9eb53bca, 0x3cecb57b, 0xdb242f2c, 0x795ba8dd, 0x1793228e, 0xb5ca9c3f, 0x540215f0, 0xf2398fa1, 0x90710952,
    0x2ea88303, 0xccdffcb4, 0x6b177665, 0x94ef016,  0xa78669c7, 0x45bde378, 0xe3f55d29, 0x822cd6da, 0x2064508b,
    0xbe9bca3c, 0x5cd343ed, 0xfb0abd9e, 0x9942374f, 0x3779b100, 0xd5b12ab1, 0x73e8a462, 0x12201e13, 0xb05797c4,
    0x4e8f1175, 0xecc68b26, 0x8afe04d7, 0x29357e88, 0xc76cf839, 0x65a471ea, 0x3dbeb9b,  0xa213654c, 0x404adefd,
    0xde8258ae, 0x7cb9d25f, 0x1af14c10, 0xb928c5c1, 0x57603f72, 0xf597b923, 0x93cf32d4, 0x3206ac85, 0xd03e2636,
    0x6e759fe7, 0xcad1998,  0xaae49349, 0x491c0cfa, 0xe75386ab, 0x858b005c, 0x23c27a0d, 0xc1f9f3be, 0x60316d6f,
    0xfe68e720, 0x9ca060d1, 0x3ad7da82, 0xd90f5433, 0x7746cde4, 0x157e4795, 0xb3b5c146, 0x51ed3af7, 0xf024b4a8,
    0x8e5c2e59, 0x2c93a80a, 0xcacb21bb, 0x69029b6c, 0x73a151d,  0xa5718ece, 0x43a9087f, 0xe1e08230, 0x8017fbe1,
    0x1e4f7592, 0xbc86ef43, 0x5abe68f4, 0xf8f5e2a5, 0x972d5c56, 0x3564d607, 0xd39c4fb8, 0x71d3c969, 0x100b431a,
    0xae42bccb, 0x4c7a367c, 0xeab1b02d, 0x88e929de, 0x2720a38f, 0xc5581d40, 0x638f96f1, 0x1c710a2,  0x9ffe8a53,
    0x3e360404, 0xdc6d7db5, 0x7aa4f766, 0x18dc7117, 0xb713eac8, 0x554b6479, 0xf382de2a, 0x91ba57db, 0x2ff1d18c,
    0xce294b3d, 0x6c60c4ee, 0xa983e9f,  0xa8cfb850, 0x47073201, 0xe53eabb2, 0x83762563, 0x21ad9f14, 0xbfe518c5,
    0x5e1c9276, 0xfc540c27, 0x9a8b85d8, 0x38c2ff89, 0xd6fa793a, 0x7531f2eb, 0x13696c9c, 0xb1a0e64d, 0x4fd85ffe,
    0xee0fd9af, 0x8c475360, 0x2a7ecd11, 0xc8b646c2, 0x66edc073, 0x5253a24,  0xa35cb3d5, 0x41942d86, 0xdfcba737,
    0x7e0320e8, 0x1c3a9a99, 0xba72144a, 0x58a98dfb, 0xf6e107ac, 0x9518815d, 0x334ffb0e, 0xd18774bf, 0x6fbeee70,
    0xdf66821,  0xac2de1d2, 0x4a655b83, 0xe89cd534, 0x86d44ee5, 0x250bc896, 0xc3434247, 0x617abbf8, 0xffb235a9,
    0x9de9af5a, 0x3c21290b, 0xda58a2bc, 0x78901c6d, 0x16c7961e, 0xb4ff0fcf, 0x53368980, 0xf16e0331, 0x8fa57ce2,
    0x2ddcf693, 0xcc147044, 0x6a4be9f5, 0x88363a6,  0xa6badd57, 0x44f25708, 0xe329d0b9, 0x81614a6a, 0x1f98c41b,
    0xbdd03dcc, 0x5c07b77d, 0xfa3f312e, 0x9876aadf, 0x36ae2490, 0xd4e59e41, 0x731d17f2, 0x115491a3, 0xaf8c0b54,
    0x4dc38505, 0xebfafeb6, 0x8a327867, 0x2869f218, 0xc6a16bc9, 0x64d8e57a, 0x3105f2b,  0xa147d8dc, 0x3f7f528d,
    0xddb6cc3e, 0x7bee45ef, 0x1a25bfa0, 0xb85d3951, 0x5694b302, 0xf4cc2cb3, 0x9303a664, 0x313b2015, 0xcf7299c6,
    0x6daa1377, 0xbe18d28,  0xaa1906d9, 0x4850808a, 0xe687fa3b, 0x84bf73ec, 0x22f6ed9d, 0xc12e674e, 0x5f65e0ff,
    0xfd9d5ab0, 0x9bd4d461, 0x3a0c4e12, 0xd843c7c3, 0x767b4174, 0x14b2bb25, 0xb2ea34d6, 0x5121ae87, 0xef592838,
    0x8d90a1e9, 0x2bc81b9a, 0xc9ff954b, 0x68370efc, 0x66e88ad,  0xa4a6025e, 0x42dd7c0f, 0xe114f5c0, 0x7f4c6f71,
    0x1d83e922, 0xbbbb62d3, 0x59f2dc84, 0xf82a5635, 0x9661cfe6, 0x34994997, 0xd2d0c348, 0x71083cf9, 0xf3fb6aa,
    0xad77305b, 0x4baeaa0c, 0xe9e623bd, 0x881d9d6e, 0x2655171f, 0xc48c90d0, 0x62c40a81, 0xfb8432,   0x9f32fde3,
    0x3d6a7794, 0xdba1f145, 0x79d96af6, 0x1810e4a7, 0xb6485e58, 0x547fd809, 0xf2b751ba, 0x90eecb6b, 0x2f26451c,
    0xcd5dbecd, 0x6b95387e, 0x9ccb22f,  0xa8042be0, 0x463ba591, 0xe4731f42, 0x82aa98f3, 0x20e212a4, 0xbf198c55,
    0x5d510606, 0xfb887fb7, 0x99bff968, 0x37f77319, 0xd62eecca, 0x7466667b, 0x129de02c, 0xb0d559dd, 0x4f0cd38e,
    0xed444d3f, 0x8b7bc6f0, 0x29b340a1, 0xc7eaba52, 0x66223403, 0x459adb4,  0xa2912765, 0x40c8a116, 0xdf001ac7,
    0x7d379478, 0x1b6f0e29, 0xb9a687da, 0x57de018b, 0xf6157b3c, 0x944cf4ed, 0x32846e9e, 0xd0bbe84f, 0x6ef36200,
    0xd2adbb1,  0xab625562, 0x4999cf13, 0xe7d148c4, 0x8608c275, 0x24403c26, 0xc277b5d7, 0x60af2f88, 0xfee6a939,
    0x9d1e22ea, 0x3b559c9b, 0xd98d164c, 0x77c48ffd, 0x15fc09ae, 0xb433835f, 0x526afd10, 0xf0a276c1, 0x8ed9f072,
    0x2d116a23, 0xcb48e3d4, 0x69805d85, 0x7b7d736,  0xa5ef50e7, 0x4426ca98, 0xe25e4449, 0x8095bdfa, 0x1ecd37ab,
    0xbd04b15c, 0x5b3c2b0d, 0xf973a4be, 0x97ab1e6f, 0x35e29820, 0xd41a11d1, 0x72518b82, 0x10890533, 0xaec07ee4,
    0x4cf7f895, 0xeb2f7246, 0x8966ebf7, 0x279e65a8, 0xc5d5df59, 0x640d590a, 0x244d2bb,  0xa07c4c6c, 0x3eb3c61d,
    0xdceb3fce, 0x7b22b97f, 0x195a3330, 0xb791ace1, 0x55c92692, 0xf400a043, 0x923819f4, 0x306f93a5, 0xcea70d56,
    0x6cde8707, 0xb1600b8,  0xa94d7a69, 0x4784f41a, 0xe5bc6dcb, 0x83f3e77c, 0x222b612d, 0xc062dade, 0x5e9a548f,
    0xfcd1ce40, 0x9b0947f1, 0x3940c1a2, 0xd7783b53, 0x75afb504, 0x13e72eb5, 0xb21ea866, 0x50562217, 0xee8d9bc8,
    0x8cc51579, 0x2afc8f2a, 0xc93408db, 0x676b828c, 0x5a2fc3d,  0xa3da75ee, 0x4211ef9f, 0xe0496950, 0x7e80e301,
    0x1cb85cb2, 0xbaefd663, 0x59275014, 0xf75ec9c5, 0x95964376, 0x33cdbd27, 0xd20536d8, 0x703cb089, 0xe742a3a,
    0xacaba3eb, 0x4ae31d9c, 0xe91a974d, 0x875210fe, 0x25898aaf, 0xc3c10460, 0x61f87e11, 0x2ff7c2,   0x9e677173,
    0x3c9eeb24, 0xdad664d5, 0x790dde86, 0x17455837, 0xb57cd1e8, 0x53b44b99, 0xf1ebc54a, 0x90233efb, 0x2e5ab8ac,
    0xcc92325d, 0x6ac9ac0e, 0x90125bf,  0xa7389f70, 0x45701921, 0xe3a792d2, 0x81df0c83, 0x20168634, 0xbe4dffe5,
    0x5c857996, 0xfabcf347, 0x98f46cf8, 0x372be6a9, 0xd563605a, 0x739ada0b, 0x11d253bc, 0xb009cd6d, 0x4e41471e,
    0xec78c0cf, 0x8ab03a80, 0x28e7b431, 0xc71f2de2, 0x6556a793, 0x38e2144,  0xa1c59af5, 0x3ffd14a6, 0xde348e57,
    0x7c6c0808, 0x1aa381b9, 0xb8dafb6a, 0x5712751b, 0xf549eecc, 0x9381687d, 0x31b8e22e, 0xcff05bdf, 0x6e27d590,
    0xc5f4f41,  0xaa96c8f2, 0x48ce42a3, 0xe705bc54, 0x853d3605, 0x2374afb6, 0xc1ac2967, 0x5fe3a318, 0xfe1b1cc9,
    0x9c52967a, 0x3a8a102b, 0xd8c189dc, 0x76f9038d, 0x15307d3e, 0xb367f6ef, 0x519f70a0, 0xefd6ea51, 0x8e0e6402,
    0x2c45ddb3, 0xca7d5764, 0x68b4d115, 0x6ec4ac6,  0xa523c477, 0x435b3e28, 0xe192b7d9, 0x7fca318a, 0x1e01ab3b,
    0xbc3924ec, 0x5a709e9d, 0xf8a8184e, 0x96df91ff, 0x35170bb0, 0xd34e8561, 0x7185ff12, 0xfbd78c3,  0xadf4f274,
    0x4c2c6c25, 0xea63e5d6, 0x889b5f87, 0x26d2d938, 0xc50a52e9, 0x6341cc9a, 0x179464b,  0x9fb0bffc, 0x3de839ad,
    0xdc1fb35e, 0x7a572d0f, 0x188ea6c0, 0xb6c62071, 0x54fd9a22, 0xf33513d3, 0x916c8d84, 0x2fa40735, 0xcddb80e6,
    0x6c12fa97, 0xa4a7448,  0xa881edf9, 0x46b967aa, 0xe4f0e15b, 0x83285b0c, 0x215fd4bd, 0xbf974e6e, 0x5dcec81f,
    0xfc0641d0, 0x9a3dbb81, 0x38753532, 0xd6acaee3, 0x74e42894, 0x131ba245, 0xb1531bf6, 0x4f8a95a7, 0xedc20f58,
    0x8bf98909, 0x2a3102ba, 0xc8687c6b, 0x669ff61c, 0x4d76fcd,  0xa30ee97e, 0x4146632f, 0xdf7ddce0, 0x7db55691,
    0x1becd042, 0xba2449f3, 0x585bc3a4, 0xf6933d55, 0x94cab706, 0x330230b7, 0xd139aa68, 0x6f712419, 0xda89dca,
    0xabe0177b, 0x4a17912c, 0xe84f0add, 0x8686848e, 0x24bdfe3f, 0xc2f577f0, 0x612cf1a1, 0xff646b52, 0x9d9be503,
    0x3bd35eb4, 0xda0ad865, 0x78425216, 0x1679cbc7, 0xb4b14578, 0x52e8bf29, 0xf12038da, 0x8f57b28b, 0x2d8f2c3c,
    0xcbc6a5ed, 0x69fe1f9e, 0x835994f,  0xa66d1300, 0x44a48cb1, 0xe2dc0662, 0x81138013, 0x1f4af9c4, 0xbd827375,
    0x5bb9ed26, 0xf9f166d7, 0x9828e088, 0x36605a39, 0xd497d3ea, 0x72cf4d9b, 0x1106c74c, 0xaf3e40fd, 0x4d75baae,
    0xebad345f, 0x89e4ae10, 0x281c27c1, 0xc653a172, 0x648b1b23, 0x2c294d4,  0xa0fa0e85, 0x3f318836, 0xdd6901e7,
    0x7ba07b98, 0x19d7f549, 0xb80f6efa, 0x5646e8ab, 0xf47e625c, 0x92b5dc0d, 0x30ed55be, 0xcf24cf6f, 0x6d5c4920,
    0xb93c2d1,  0xa9cb3c82, 0x4802b633, 0xe63a2fe4, 0x8471a995, 0x22a92346, 0xc0e09cf7, 0x5f1816a8, 0xfd4f9059,
    0x9b870a0a, 0x39be83bb, 0xd7f5fd6c, 0x762d771d, 0x1464f0ce, 0xb29c6a7f, 0x50d3e430, 0xef0b5de1, 0x8d42d792,
    0x2b7a5143, 0xc9b1caf4, 0x67e944a5, 0x620be56,  0xa4583807, 0x428fb1b8, 0xe0c72b69, 0x7efea51a, 0x1d361ecb,
    0xbb6d987c, 0x59a5122d, 0xf7dc8bde, 0x9614058f, 0x344b7f40, 0xd282f8f1, 0x70ba72a2, 0xef1ec53,  0xad296604,
    0x4b60dfb5, 0xe9985966, 0x87cfd317, 0x26074cc8, 0xc43ec679, 0x6276402a, 0xadb9db,   0x9ee5338c, 0x3d1cad3d,
    0xdb5426ee, 0x798ba09f, 0x17c31a50, 0xb5fa9401, 0x54320db2, 0xf2698763, 0x90a10114, 0x2ed87ac5, 0xcd0ff476,
    0x6b476e27, 0x97ee7d8,  0xa7b66189, 0x45eddb3a, 0xe42554eb, 0x825cce9c, 0x2094484d, 0xbecbc1fe, 0x5d033baf,
    0xfb3ab560, 0x99722f11, 0x37a9a8c2, 0xd5e12273, 0x74189c24, 0x125015d5, 0xb0878f86, 0x4ebf0937, 0xecf682e8,
    0x8b2dfc99, 0x2965764a, 0xc79ceffb, 0x65d469ac, 0x40be35d,  0xa2435d0e, 0x407ad6bf, 0xdeb25070, 0x7ce9ca21,
    0x1b2143d2, 0xb958bd83, 0x57903734, 0xf5c7b0e5, 0x93ff2a96, 0x3236a447, 0xd06e1df8, 0x6ea597a9, 0xcdd115a,
    0xab148b0b, 0x494c04bc, 0xe7837e6d, 0x85baf81e, 0x23f271cf, 0xc229eb80, 0x60616531, 0xfe98dee2, 0x9cd05893,
    0x3b07d244, 0xd93f4bf5, 0x7776c5a6, 0x15ae3f57, 0xb3e5b908, 0x521d32b9, 0xf054ac6a, 0x8e8c261b, 0x2cc39fcc,
    0xcafb197d, 0x6932932e, 0x76a0cdf,  0xa5a18690, 0x43d90041, 0xe21079f2, 0x8047f3a3, 0x1e7f6d54, 0xbcb6e705,
    0x5aee60b6, 0xf925da67, 0x975d5418, 0x3594cdc9, 0xd3cc477a, 0x7203c12b, 0x103b3adc, 0xae72b48d, 0x4caa2e3e,
    0xeae1a7ef, 0x891921a0, 0x27509b51, 0xc5881502, 0x63bf8eb3, 0x1f70864,  0xa02e8215, 0x3e65fbc6, 0xdc9d7577,
    0x7ad4ef28, 0x190c68d9, 0xb743e28a, 0x557b5c3b, 0xf3b2d5ec, 0x91ea4f9d, 0x3021c94e, 0xce5942ff, 0x6c90bcb0,
    0xac83661,  0xa8ffb012, 0x473729c3, 0xe56ea374, 0x83a61d25, 0x21dd96d6, 0xc0151087, 0x5e4c8a38, 0xfc8403e9,
    0x9abb7d9a, 0x38f2f74b, 0xd72a70fc, 0x7561eaad, 0x1399645e, 0xb1d0de0f, 0x500857c0, 0xee3fd171, 0x8c774b22,
    0x2aaec4d3, 0xc8e63e84, 0x671db835, 0x55531e6,  0xa38cab97, 0x41c42548, 0xdffb9ef9, 0x7e3318aa, 0x1c6a925b,
    0xbaa20c0c, 0x58d985bd, 0xf710ff6e, 0x9548791f, 0x337ff2d0, 0xd1b76c81, 0x6feee632, 0xe265fe3,  0xac5dd994,
    0x4a955345, 0xe8ccccf6, 0x870446a7, 0x253bc058, 0xc3733a09, 0x61aab3ba, 0xffe22d6b, 0x9e19a71c, 0x3c5120cd,
    0xda889a7e, 0x78c0142f, 0x16f78de0, 0xb52f0791, 0x53668142, 0xf19dfaf3, 0x8fd574a4, 0x2e0cee55, 0xcc446806,
    0x6a7be1b7, 0x8b35b68,  0xa6ead519, 0x45224eca, 0xe359c87b, 0x8191422c, 0x1fc8bbdd, 0xbe00358e, 0x5c37af3f,
    0xfa6f28f0, 0x98a6a2a1, 0x36de1c52, 0xd5159603, 0x734d0fb4, 0x11848965, 0xafbc0316, 0x4df37cc7, 0xec2af678,
    0x8a627029, 0x2899e9da, 0xc6d1638b, 0x6508dd3c, 0x34056ed,  0xa177d09e, 0x3faf4a4f,
};

static uint32_t cell[4];

/* The words of 64 lines of the table, `step` lines apart. */
HAL_IN_RAM static uint32_t reads(uint32_t step) {
    const volatile uint32_t *from = table;
    uint32_t began = now();
    for (uint32_t i = 0; i < 64; i++)
        (void)from[(i * step % 128) * 8];
    return now() - began;
}

static void instructions(void) {
    uint32_t before = irq_off();
    static const struct {
        const char *name;
        block *ram, *rom;
        uint8_t values;
    } blocks[] = {
        {"nothing", ram_nothing, rom_nothing, 0},
        {"add", ram_add, rom_add, 0},
        {"add16", ram_add16, rom_add16, 0},
        {"chain", ram_chain, rom_chain, 0},
        {"mul", ram_mul, rom_mul, 0},
        {"mulh", ram_mulh, rom_mulh, 0},
        {"mul_use", ram_mul_use, rom_mul_use, 0},
        {"divu", ram_divu, rom_divu, 1},
        {"rem", ram_rem, rom_rem, 1},
        {"lw", ram_lw, rom_lw, 0},
        {"lw_use", ram_lw_use, rom_lw_use, 0},
        {"lw_nop_use", ram_lw_nop_use, rom_lw_nop_use, 0},
        {"lb", ram_lb, rom_lb, 0},
        {"sw", ram_sw, rom_sw, 0},
        {"sw_lw", ram_sw_lw, rom_sw_lw, 0},
        {"not_taken", ram_not_taken, rom_not_taken, 0},
        {"taken", ram_taken, rom_taken, 0},
        {"taken_over", ram_taken_over, rom_taken_over, 0},
        {"jump", ram_jump, rom_jump, 0},
        {"call_return", ram_call_return, rom_call_return, 0},
        {"csr", ram_csr, rom_csr, 0},
    };
    for (size_t i = 0; i < sizeof blocks / sizeof blocks[0]; i++) {
        for (int large = 0; large <= blocks[i].values; large++) {
            uint32_t x = large ? 0xfffffff1 : 77, y = large ? 3 : 7;
            blocks[i].ram(cell, x, y);
            uint32_t ram = blocks[i].ram(cell, x, y);
            blocks[i].rom(cell, x, y);
            uint32_t rom = blocks[i].rom(cell, x, y);
            irq_on(before);
            hal_usb_puts(BOARD_HOST, large ? "large_" : "");
            hal_usb_puts(BOARD_HOST, "ram_");
            say(blocks[i].name, (int32_t)ram);
            hal_usb_puts(BOARD_HOST, large ? "large_" : "");
            hal_usb_puts(BOARD_HOST, "cached_");
            say(blocks[i].name, (int32_t)rom);
            before = irq_off();
        }
    }
    irq_on(before);
    /* Registers of units, and constants in flash, through the same instructions. */
    before = irq_off();
    uint32_t in = ram_lw((void *)&GPIO_IN, 0, 0), out = ram_sw((void *)&GPIO_OUT_W1TC, 0, 0);
    uint32_t timer = ram_lw((void *)0x60023000, 0, 0), rtc = ram_lw((void *)0x60008038, 0, 0);
    ram_lw((void *)table, 0, 0);
    uint32_t constant = ram_lw((void *)table, 0, 0);
    irq_on(before);
    say("ram_lw_gpio", (int32_t)in);
    say("ram_sw_gpio", (int32_t)out);
    say("ram_lw_systimer", (int32_t)timer);
    say("ram_lw_rtc", (int32_t)rtc);
    say("ram_lw_constant", (int32_t)constant);
}

static void cache(void) {
    uint32_t got[16];
    uint32_t before = irq_off();
    got[0] = flush(0, 0, 0);
    got[1] = line_code(0, 0, 0);
    got[2] = line_code(0, 0, 0);
    flush(0, 0, 0);
    got[3] = scattered_first();
    got[4] = scattered_first();
    flush(0, 0, 0);
    got[5] = scattered_last();
    got[6] = scattered_last();
    flush(0, 0, 0);
    got[7] = reads(1);
    got[8] = reads(1);
    flush(0, 0, 0);
    got[9] = reads(37);
    got[10] = reads(37);
    irq_on(before);
    static const char *const names[] = {
        "code_576_lines_cold", "code_64_lines_cold",      "code_64_lines_warm",      "jumps_64_lines_cold",
        "jumps_64_lines_warm", "jumps_to_line_ends_cold", "jumps_to_line_ends_warm", "reads_64_lines_cold",
        "reads_64_lines_warm", "reads_64_far_lines_cold", "reads_64_far_lines_warm",
    };
    for (size_t i = 0; i < sizeof names / sizeof names[0]; i++)
        say(names[i], (int32_t)got[i]);
    /* How the ROM has left the controller that fills the cache */
    say("spi0_ctrl", (int32_t)REG(0x60003008));
    say("spi0_clock", (int32_t)REG(0x60003014));
    say("spi0_user", (int32_t)REG(0x60003018));
    say("spi0_user1", (int32_t)REG(0x6000301c));
    say("spi0_user2", (int32_t)REG(0x60003020));
}

static volatile uint32_t entered;
HAL_IN_RAM static void on_edge(void) {
    entered = now();
}

static void times(void) {
    static const hal_pin pin = HAL_IO5;
    hal_pin_mode(pin, HAL_OUT);
    hal_pin_write(pin, false);
    hal_pin_watch(pin, HAL_EDGE_RISING, on_edge);
    for (int i = 0; i < 3; i++) {
        entered = 0;
        uint32_t from = now();
        hal_pin_write(pin, true);
        while (!entered) {
        }
        say("edge_to_handler", (int32_t)(entered - from));
        hal_pin_write(pin, false);
    }
    hal_pin_watch(pin, HAL_EDGE_NONE, NULL);
    hal_pin_mode(pin, HAL_IN);
    uint32_t from = now();
    hal_delay_us(1000);
    say("delay_1000us", (int32_t)(now() - from));
    from = now();
    hal_delay_us(1);
    say("delay_1us", (int32_t)(now() - from));
    from = now();
    (void)hal_micros();
    say("micros", (int32_t)(now() - from));
    from = now();
    (void)hal_millis();
    say("millis", (int32_t)(now() - from));
    static uint32_t buffer[256];
    from = now();
    __builtin_memset(buffer, 0x55, sizeof buffer);
    __asm__ volatile("" : : "r"(buffer) : "memory");
    say("memset_1024", (int32_t)(now() - from));
    from = now();
    __builtin_memcpy(buffer, buffer + 128, sizeof buffer / 2);
    __asm__ volatile("" : : "r"(buffer) : "memory");
    say("memcpy_512", (int32_t)(now() - from));
}

/* The code of the converter while the pulls of the pin are on, which hal_adc_mv() would switch off. */
static uint32_t code_with(hal_pin pin, uint8_t channel, uint32_t pulls) {
    GPIO_ENABLE_W1TC = BIT(pin);
    IO_MUX_GPIO(pin) = MCU_SEL_GPIO | FUN_DRV_DEFAULT | pulls;
    hal_delay_us(2000);
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++) {
        uint32_t sample = SARADC1_ONETIME | (uint32_t)channel << 25 | SARADC_ATTEN_12DB;
        SARADC_ONETIME = sample;
        SARADC_INT_CLR = SARADC1_DONE;
        hal_delay_us(2);
        SARADC_ONETIME = sample | SARADC_ONETIME_START;
        while (!(SARADC_INT_RAW & SARADC1_DONE)) {
        }
        sum += SARADC1_DATA & 0xfff;
        SARADC_ONETIME = 0;
    }
    return sum;
}

static void analog(void) {
    static const hal_pin pins[] = {HAL_IO0, HAL_IO1, HAL_IO3, HAL_IO4};
    static const uint8_t channels[] = {0, 1, 3, 4};
    say("efuse_calibration_version", (int32_t)(EFUSE_SYS_PART1(4) & 3));
    say("efuse_part1_5", (int32_t)EFUSE_SYS_PART1(5));
    say("efuse_part1_6", (int32_t)EFUSE_SYS_PART1(6));
    say("efuse_part1_7", (int32_t)EFUSE_SYS_PART1(7));
    for (size_t i = 0; i < sizeof pins; i++) {
        hal_adc in = {pins[i], channels[i]};
        say("pin", pins[i]);
        hal_pin_mode(pins[i], HAL_OUT);
        hal_pin_write(pins[i], false);
        hal_delay_us(100);
        uint32_t from = now();
        int mv = hal_adc_mv(in);
        uint32_t took = now() - from;
        say(" driven_low_then_left_mv", mv);
        say(" conversion_cycles", (int32_t)took);
        say(" code16_pulled_down", (int32_t)code_with(pins[i], channels[i], FUN_WPD));
        say(" code16_both_pulls", (int32_t)code_with(pins[i], channels[i], FUN_WPD | FUN_WPU));
        say(" code16_pulled_up", (int32_t)code_with(pins[i], channels[i], FUN_WPU));
        hal_pin_mode(pins[i], HAL_IN);
    }
}

static void serial(void) {
    static const uint32_t bauds[] = {9600, 115200, 1000000, 5000000};
    static const hal_uart port = {HAL_IO5, HAL_IO5, 1};
    for (size_t b = 0; b < sizeof bauds / sizeof bauds[0]; b++) {
        hal_uart_init(port, bauds[b]);
        hal_delay_us(300);
        while (hal_uart_get(port) >= 0) {
        }
        static const char text[] = "0123456789abcdefghijklmnopqrstuvwxyzABCD";
        uint32_t from = now(), right = 0;
        hal_uart_write(port, text, 40);
        for (uint32_t since = hal_micros(); right < 40 && hal_micros() - since < 100000;) {
            int c = hal_uart_get(port);
            if (c >= 0) {
                if (c != text[right])
                    break;
                right++;
            }
        }
        uint32_t took = now() - from;
        say("uart_baud", (int32_t)bauds[b]);
        say(" right_of_40", (int32_t)right);
        say(" cycles", (int32_t)took);
    }
    hal_pin_mode(HAL_IO5, HAL_IN);
}

static void spi(void) {
    static const uint32_t rates[] = {1000000, 10000000, 20000000, 40000000};
    static const hal_spi bus = {HAL_IO4, HAL_IO5, HAL_IO5};
    static uint8_t out[128], in[128];
    for (size_t i = 0; i < sizeof out; i++)
        out[i] = (uint8_t)(i * 73 + 5);
    hal_pin_mode(HAL_IO6, HAL_OUT);
    hal_pin_write(HAL_IO6, true);
    for (size_t r = 0; r < sizeof rates / sizeof rates[0]; r++) {
        say("spi_hertz", hal_spi_init(bus, rates[r], 0));
        __builtin_memset(in, 0, sizeof in);
        uint32_t from = now();
        hal_spi_exchange(bus, HAL_IO6, out, in, sizeof out);
        uint32_t took = now() - from, right = 0;
        while (right < sizeof out && in[right] == out[right])
            right++;
        say(" right_of_128", (int32_t)right);
        say(" cycles", (int32_t)took);
        from = now();
        hal_spi_exchange16(bus, HAL_IO6, 0x1234);
        say(" exchange16_cycles", (int32_t)(now() - from));
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
    hal_pin_mode(HAL_IO5, HAL_IN);
    hal_pin_mode(HAL_IO6, HAL_IN);
}

HAL_IN_RAM static uint32_t until(uint32_t mask, uint32_t level) {
    uint32_t since = now(), t;
    do {
        t = now();
    } while ((GPIO_IN & mask) != level && t - since < 80000000);
    return t;
}

static void pwm(void) {
    static const hal_pwm out = {HAL_IO6, HAL_LEDC0, 0};
    static const struct {
        uint32_t hertz, permille;
    } ask[] = {{1000, 250}, {20000, 333}, {100000, 500}, {50, 75}};
    const uint32_t mask = BIT(HAL_IO6);
    for (size_t i = 0; i < sizeof ask / sizeof ask[0]; i++) {
        hal_pwm_set(out, ask[i].hertz, ask[i].permille);
        IO_MUX_GPIO(HAL_IO6) |= FUN_IE;
        hal_delay_us(50000);
        uint32_t before = irq_off();
        until(mask, 0);
        uint32_t rise = until(mask, mask), fall = until(mask, 0), again = until(mask, mask);
        irq_on(before);
        say("pwm_hertz", (int32_t)ask[i].hertz);
        say(" period_cycles", (int32_t)(again - rise));
        say(" high_cycles", (int32_t)(fall - rise));
    }
    hal_pwm_set(out, 1000, 0);
    hal_pin_mode(HAL_IO6, HAL_IN);
}

static void store(void) {
    static uint8_t block[200];
    say("store_read_before", hal_store_read(block, sizeof block));
    say(" first_byte", block[0]);
    uint8_t next = (uint8_t)(block[0] + 1);
    for (size_t i = 0; i < sizeof block; i++)
        block[i] = (uint8_t)(next + i);
    uint32_t from = hal_micros();
    int r = hal_store_write(block, sizeof block);
    say("store_write", r);
    say(" micros", (int32_t)(hal_micros() - from));
    __builtin_memset(block, 0, sizeof block);
    say("store_read_after", hal_store_read(block, sizeof block));
    say(" first_byte", block[0]);
    say(" last_byte", block[sizeof block - 1]);
}

static void sleeping(void) {
    uint32_t from = hal_micros(), cycles = now();
    hal_sleep_ms(100);
    say("sleep_100ms_micros", (int32_t)(hal_micros() - from));
    say(" cycles_counted", (int32_t)(now() - cycles));
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    uint32_t started = hal_micros();
    for (;;) {
        int c = hal_usb_get(BOARD_HOST);
        if (c < 0) {
            hal_idle();
            continue;
        }
        switch (c) {
        case '?':
            say("truth 1, reset", hal_reset_reason());
            say("main_at_micros", (int32_t)started);
            break;
        case 'i':
            instructions();
            break;
        case 'c':
            cache();
            break;
        case 't':
            times();
            break;
        case 'a':
            analog();
            break;
        case 'u':
            serial();
            break;
        case 's':
            spi();
            break;
        case 'p':
            pwm();
            break;
        case 'n':
            store();
            break;
        case 'z':
            sleeping();
            break;
        case 'b':
            hal_usb_puts(BOARD_HOST, "watchdog of 1000 ms, not fed\r\n");
            hal_watchdog_start(1000);
            for (;;) {
            }
        default:
            continue;
        }
        hal_usb_puts(BOARD_HOST, "done\r\n");
    }
}
