/* buses.c - in what way SPI of an STM32F103 differs from that of an STM32F405, whose file models it, and what the
 * shared files tell to blocks that this chip does not have. */

/* RM 23.5.1, and DS table 43: 18 MHz either way */
#define SPI_CR2_MORE 0u
#define SAY_SPI_TABLE "DS table 43"
static uint32_t spi_divider(const spi *s) {
    return 2u << (s->cr1 >> 3 & 7);
}

static double spi_top(nh_part *p, int n, bool target) {
    (void)p, (void)n, (void)target;
    return 18e6;
}

/* There is no DAC. */
static void dac_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    (void)p, (void)c, (void)timer, (void)what, (void)edges;
}

static uint32_t dac_listens(const chip *c, int timer) {
    (void)c, (void)timer;
    return 0;
}

static void dac_line(nh_part *p, chip *c, int line) {
    (void)p, (void)c, (void)line;
}
