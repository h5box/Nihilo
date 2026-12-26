/* rom_flash.c - functions of the ROM for the flash and for the cache in front of it. Their names and arguments are
 * those of ESP-IDF's esp_rom_spiflash.h and esp32c3/rom/cache.h; which registers they set and what they give back was
 * tried out in Espressif's emulator. How long they take is an estimate: no chip was asked. */

/* t0 counts what has been done of a function that waits for the flash. False: it is over, and its result is in a0. */
static bool rom_steps(nh_part *p, chip *c, uint32_t at) {
    enum { FINE, WRONG, AT_ONCE = 32 /* bytes that the ROM programs with one command */ };
    uint32_t done = c->cpu.x[T0], size = bus_read(p, c, ROM_FLASH_CHIP + 4, 4);
    if (c->flash.bytes) {
        rom_keeps(c, ROM_STEPS, c->due[WAIT_FLASH]);
        return true;
    }
    uint32_t from = at == 0x40000128 ? A(0) * 4096 : A(0), bytes = at == 0x40000128 ? 4096 : A(2);
    if (at == 0x4000010c) { /* esp_rom_spiflash_wait_idle() */
        A(0) = FINE;
        return false;
    }
    if (from > size || bytes > size - from || (at == 0x40000128 && A(0) >= size / 4096)) {
        A(0) = WRONG;
        return false;
    }
    if (at == 0x40000130) { /* esp_rom_spiflash_read() */
        for (uint32_t i = 0; i < bytes; i++) {
            uint8_t byte;
            nh_flash_load(p, FLASH_CODE + from + i, &byte, 1);
            bus_write(p, c, A(1) + i, byte, 1);
        }
        A(0) = FINE;
        rom_keeps(c, ROM_WORKS, c->now + (100 + 5 * (uint64_t)bytes) * c->period);
        return true;
    }
    if (done >= bytes) {
        A(0) = FINE;
        return false;
    }
    c->flash.enabled = true;
    if (at == 0x40000128) { /* esp_rom_spiflash_erase_sector() */
        c->cpu.x[T0] = bytes;
        flash_begins(p, c, from, bytes, true);
    } else { /* esp_rom_spiflash_write() */
        uint32_t page = 256 - (from + done) % 256, n = bytes - done < AT_ONCE ? bytes - done : AT_ONCE;
        n = n < page ? n : page;
        for (uint32_t i = 0; i < n; i++)
            flash_buffer(c, 0)[i] = (uint8_t)bus_read(p, c, A(1) + done + i, 1);
        c->cpu.x[T0] = done + n;
        flash_begins(p, c, from + done, n, false);
    }
    rom_keeps(c, ROM_STEPS, c->due[WAIT_FLASH]);
    return true;
}

static bool rom_flash(nh_part *p, chip *c, uint32_t at) {
    if (at != 0x4000010c && at != 0x40000128 && at != 0x4000012c && at != 0x40000130)
        return false;
    c->cpu.x[T0] = 0;
    if (!rom_steps(p, c, at))
        rom_returns(p, c, ROM_CYCLES);
    return true;
}

static void cache_sets(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    c->extmem[at] = value;
    cache_wrote(p, c, at);
}

static bool rom_cache(nh_part *p, chip *c, uint32_t at) {
    switch (at) {
    case 0x400004b0: /* Cache_Get_ICache_Line_Size */
        A(0) = 32;
        return true;
    case 0x400004c8: /* ROM_Boot_Cache_Init */
        cache_empty(c);
        pages_reset(p, c, false);
        return true;
    case 0x400004d4: /* Cache_Invalidate_Addr */
        A(0) = !A(1) || !in_windows(A(0));
        return true;
    case 0x400004d8: /* Cache_Invalidate_ICache_All */
        cache_empty(c);
        return true;
    case 0x4000051c: /* Cache_Disable_ICache */
        cache_empty(c);
        cache_sets(p, c, CACHE_CTRL, 0);
        A(0) = 0; /* lines are never loaded ahead */
        return true;
    case 0x40000524: /* Cache_Suspend_ICache */
        cache_sets(p, c, CACHE_CTRL, 0);
        A(0) = 0;
        return true;
    case 0x40000520: /* Cache_Enable_ICache */
    case 0x40000528: /* Cache_Resume_ICache */
        if (A(0))
            nh_note_once(p, "the program lets the cache load lines ahead, which this one does not do");
        cache_sets(p, c, CACHE_CTRL, CACHE_ON);
        return true;
    case 0x4000052c: /* Cache_Freeze_ICache_Enable */
        cache_sets(p, c, CACHE_FREEZE, CACHE_FROZEN | (A(0) & 1) << 1);
        return true;
    case 0x40000530: /* Cache_Freeze_ICache_Disable */
        cache_sets(p, c, CACHE_FREEZE, 0);
        return true;
    case 0x40000548: /* Cache_Set_IDROM_MMU_Size: it changes nothing that a program could see */
        return true;
    }
    return false;
}
