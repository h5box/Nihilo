# The joint (`joint`)

Machine B: `examples/joint24`, and what every such joint needs as packages: `registry/motor`,
`registry/gear`, `registry/firmware/{foc,joint-can}`.

Read the published joints first (moteus, KRC actuator, Berkeley Humanoid Lite, mini cheetah) and
take over what they agree on. Mind the licences: `plan/facts/robots.md`, section 8.

1. **Firmware in portable C**, tested on the host from the first hour on, against a motor of your own in
   thirty lines until the solver's `pmsm` is there: Clarke, Park, current loop in the middle of the PWM period, space
   vector modulation, dead time, field weakening not yet; angle and speed from the encoder with its delay;
   position, speed and torque with stiffness and damping (the command that all such joints share);
   calibration of the electrical angle; limits of current, voltage, temperature, speed; what happens on
   time-out, lost encoder, blocked rotor, too high a supply when braking.
2. **The motor** as a part that is bought, not placed: 5010 or 6512 with published numbers, each
   number with its source; cogging, iron losses, winding that warms up.
3. **The board**: STM32G431CB, DRV8323, six transistors, three shunts of 1 to 2 mohm, AS5047P on the axis,
   CAN FD with a switchable resistor at the end, NTC, 24 V with bulk capacitance, hardware that switches the gates off
   without firmware. Round, four layers, 10 A for good, 20 A for seconds. Write the source early; it
   compiles further with every part that arrives.
4. **Protocol** `joint-can`: identifiers, command and answer in one CAN FD frame each, faults, time-out,
   parameters; documented so that others can speak it.
5. **Scenarios and attacks**: step of the current, stall torque, blocked rotor, phase to ground, encoder pulled,
   bus silent, supply that takes nothing back, too hot, wrong electrical angle, stop.
6. **The foreign witness**: KRC's published image for its G431 board turns our simulated motor, without a change.

Until the Arm core runs your firmware runs on the host inside the simulation of the motor; what
you find out about `hal_motor.h` goes to `stm32-motor` at once.

Proof: torque at stall within 5 % of kt times current; step response as calculated; temperature after ten
minutes at 10 A against the physics stage.

Facts: `plan/facts/robots.md`, sections 2, 3.2, 4 and 6.
