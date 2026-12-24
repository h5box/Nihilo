# Dynamics (`dynamics`)

Bodies, joints and what moves them; a new crate `nihilo-motion` and `rt/nh_bodies.[ch]`.

1. **Engine** in C, small and without memory of its own, state in one block without pointers so that
   snapshots and forks work: articulated bodies on a tree, hinges, slides and fixed joints; per joint
   rotor inertia times ratio squared, viscous and dry friction (implicit), limits; forces on any body from
   scenarios; payload; semi-implicit steps of 0.1 to 1 ms. The torque comes from the electrical side, angle and
   speed go back, contract C6. Fixed base first, floating base second, contact only as springs against a
   plane or a box, last.
   Judge: MuJoCo 4.2.0 - accelerations of random states within 1e-9, one second with friction and limits
   within 0.1 degree, energy of a pendulum. A sketch of fifty lines has reached 3e-14 on the SO-101.
2. **MJCF and URDF**, in and out. In: SO-101 from the MuJoCo menagerie (Apache-2.0, notice), meshes stay
   outside of the repository or are replaced by simple solids of our own. Out: our machines with masses,
   motors, friction and delays, so that a policy trains on what the board really does; MuJoCo loads
   it and moves alike.
3. **Gearing**: ratio, efficiency that depends on load and direction, stiffness, backlash with a side for
   the rotor and one for the joint.
4. **Reduced joints**, contract C6: fitted from runs of the real firmware on the real board; error reported.
5. **Geometry of motion**: reach, joints that hit their limits or each other, forward and inverse
   kinematics for scenarios and for `firmware/motion`; holding torque over the reach against what the
   motors can do for good.
6. A picture of the machine at any moment for the page (`nihilo view`): poses over time, small.

`arm` needs 1 and SO-101 by midnight, first with ideal motors.

Facts: `plan/facts/robots.md`, sections 4 and 7.
