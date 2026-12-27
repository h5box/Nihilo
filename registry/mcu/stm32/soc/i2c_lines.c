/* i2c_lines.c - for i2c.c: the blocks, the interrupts for events and errors, and the requests to the DMA for receiving,
 * behind which come those for sending */
#ifdef CHIP_IS_G0
static const uint8_t i2c_blocks[I2CS] = {B_I2C1, B_I2C2};
static const uint8_t i2c_irqs[I2CS][2] = {{IRQ_I2C1, IRQ_I2C1}, {IRQ_I2C2, IRQ_I2C2}};
static const uint8_t i2c_requests[I2CS] = {DMA_I2C1_RX, DMA_I2C2_RX};
#else
static const uint8_t i2c_blocks[I2CS] = {B_I2C1, B_I2C2, B_I2C3, COMMS_BIG(B_I2C4)};
static const uint8_t i2c_irqs[I2CS][2] = {{IRQ_I2C1_EV, IRQ_I2C1_ER},
                                          {IRQ_I2C2_EV, IRQ_I2C2_ER},
                                          {IRQ_I2C3_EV, IRQ_I2C3_ER},
                                          COMMS_BIG({IRQ_I2C4_EV, IRQ_I2C4_ER})};
static const uint8_t i2c_requests[I2CS] = {DMA_I2C1_RX, DMA_I2C2_RX, DMA_I2C3_RX, COMMS_BIG(DMA_I2C4_RX)};
#endif
