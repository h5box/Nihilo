/* usb.c - of USB only the switch that turns its transceiver off (DS 12.7.6), which the maker's SDK throws at each
 * start. The model does not know what the transceiver takes and never charges for it. */

enum { USB_SIE_CTRL = 0x4c };
#define SIE_PULLDOWN_EN BIT(15)
#define SIE_TRANSCEIVER_PD BIT(18)

static uint32_t usb_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg == USB_SIE_CTRL)
        return c->usb_sie;
    refuse(p, "USB");
    return 0;
}
static void usb_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    uint32_t next = put(c->usb_sie, value, how);
    if (reg != USB_SIE_CTRL || next & ~(SIE_PULLDOWN_EN | SIE_TRANSCEIVER_PD))
        refuse(p, "USB");
    else
        c->usb_sie = next;
}
static void usb_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    c->usb_sie = SIE_PULLDOWN_EN;
}
static const block_kind usb_kind = {.read = usb_read, .write = usb_write, .reset = usb_reset};
