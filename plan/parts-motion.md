# Parts: motion (`parts-motion`)

Read `plan/parts.md`, then your list, `plan/lists/parts-motion.txt`. You own `registry/transistor`,
`registry/gate-driver`, `registry/motor-driver`, `registry/encoder`, `registry/imu`, `registry/load-cell`.

First what machine B needs: DRV8323RS and DRV8323H with their buck converter, sense amplifiers, dead time and
protection; a power transistor of 60 V and some milliohm in 5 x 6 mm; the magnetic encoders AS5047P
and MT6701; an NTC on the winding. `joint` waits for them, in this order.

A gate driver tells its transistors with `nh_pwm` what they do (contract C12), so that the solver can take a
leg as one averaged element; in `exact` it drives gates with its real currents. Shoot-through, a gate that
lags, a bootstrap that runs empty at full duty, a phase shorted to ground or supply have to show.

An encoder reads the shaft of contract C6, with resolution, noise, delay and the error of a magnet that
sits off the axis.
