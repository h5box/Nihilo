/* buses.c - in what way the serial ports, SPI and I2C of an AT32M41x differ from those of ST whose files model them: RM
 * chapters 12, 13 and 11. */

/* RM 12.12.4 to 12.12.6: frames of 7 bits (DBN1), and what is refused of the rest */
#define SEVEN BIT(28)
#define CR1_MORE (BIT(14) | BIT(26) | BIT(27))
#define SAY_CR1_MORE "finding a character or the end of a message (CMDIE and RTODEN in USART_CTRL1)"
#define CR2_MORE 0x000f8000u
#define SAY_USART_MORE "the time without a character that a receiver waits (USART_RTOV and USART_IFC)"
#define SAY_CR2_MORE "swapped pins, other polarities and the highest bit first (TRPSWAP to MTF in USART_CTRL2)"
#define CR3_MORE (BIT(14) | BIT(15))
#define SAY_CR3_MORE "a pin for the direction of RS485 (RS485EN in USART_CTRL3)"

/* RM 13.4.2: a fourth bit for the clock, and one that divides by 3 */
#define MDIV_3 BIT(8)
#define MDIV3EN BIT(9)
#define SPI_CR2_MORE (MDIV_3 | MDIV3EN)
#define SAY_SPI_TABLE "DS table 40"
static uint32_t spi_divider(const spi *s) {
    return s->cr2 & MDIV3EN ? 3 : 2u << ((s->cr1 >> 3 & 7) | (s->cr2 & MDIV_3 ? 8 : 0));
}

/* DS table 40, of a target that is read */
static double spi_top(nh_part *p, int n, bool target) {
    (void)p;
    (void)n;
    return target ? 32e6 : 40e6;
}

/* RM 11.4.1: I2C has the clock of its bus. */
static uint64_t kernel_fs(const chip *c, int block) {
    return c->rcc.hclk * bus_cycles(c, block);
}

static const uint8_t i2c_blocks[I2CS] = {B_I2C1, B_I2C2};
static const uint8_t i2c_irqs[I2CS][2] = {{IRQ_I2C1_EVT, IRQ_I2C1_ERR}, {IRQ_I2C2_EVT, IRQ_I2C2_ERR}};
static const uint8_t i2c_requests[I2CS] = {DMA_I2C1_RX, DMA_I2C2_RX}; /* those for sending come next */
