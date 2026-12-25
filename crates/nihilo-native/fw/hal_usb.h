/* hal_usb.h - the chip's own USB; a computer sees a serial port, whose baud rate means nothing.
 *
 * `mcu.usbfs(host)` becomes BOARD_HOST, made by HAL_USBFS(dp, dm, unit). Not for interrupts.
 *
 * A program on the computer has to open the port raw (`stty raw -echo`, in Python pyserial does it). The terminal
 * of Linux otherwise echoes: what the device says comes back to it as if somebody had typed it.
 */
#ifndef HAL_USB_H
#define HAL_USB_H

#include "hal.h"
#ifndef HAL_HAS_USB
#error "this chip has no USB"
#endif

void hal_usb_init(hal_usb port);
/* Both wait while the buffer is full. If the computer fetches nothing for 20 ms the rest is
 * dropped: HAL_ETIMEOUT, and from then on at once, until it fetches again. A device must not hang
 * because it is plugged into a charger. So what is said before a computer has found the device is lost: a greeting
 * waits for hal_usb_connected(). */
int hal_usb_write(hal_usb port, const void *data, size_t n);
int hal_usb_puts(hal_usb port, const char *text);
/* Next received byte, or -1. Nothing is lost: while the buffer is full the computer has to wait. */
int hal_usb_get(hal_usb port);
/* A computer is at the other end. Whether a program there listens not every chip can tell. */
bool hal_usb_connected(hal_usb port);
/* A computer has tried to talk to the device, got no right answer, because a wire was loose or shorted, and
 * has been silent for a second. It leaves the device alone then until it is plugged in anew. False with a
 * charger, and while a computer sleeps that had found the device. For a program that asks for this or for
 * hal_usb_connected() at least once in some seconds. */
bool hal_usb_given_up(hal_usb port);
/* As if the cable were pulled for 10 ms, for a program whose computer has given up. Not whenever none is
 * there: that would wake a computer that sleeps, again and again. */
void hal_usb_replug(hal_usb port);

#endif
