/* The arm SO-101 of The Robot Studio, made from crates/nihilo-motion/models/so101.xml, which
 * comes from robotstudio_so101/so101.xml of the MuJoCo Menagerie, https://github.com/google-deepmind/mujoco_menagerie,
 * commit 0b8773ab17a2472e819ac366cd9f73d4df352435. Apache License 2.0, see LICENSE beside this file. Changed for
 * Nihilo: masses, joints and limits written as a table; no shapes; friction and rotors belong to the servos.
 * Do not edit: NIHILO_WRITE=1 cargo test -p nihilo-motion --test so101 */
/* clang-format off */
#include "nh_bodies.h"

static const nh_link machine_link[] = {
    {.parent = -1, .joint = NH_FIXED, .at = {0e0, 0e0, 0e0}, .turn = {1e0, 0e0, 0e0, 0e0}, .mass = 1.47e-1, .centre = {1.37179e-2, -5.19711e-5, 3.34843e-2}, .inertia = {1.14686e-4, 1.36117e-4, 1.30364e-4, -4.59787e-7, 4.97151e-6, 9.75275e-8}}, /* base */
    {.parent = 0, .joint = NH_HINGE, .at = {3.88353e-2, 0e0, 6.24e-2}, .turn = {0e0, 0e0, -1e0, 0e0}, .mass = 1.00006e-1, .centre = {-3.07604e-2, -1.7e-5, -2.52713e-2}, .inertia = {8.3759e-5, 8.10403e-5, 2.39783e-5, 7.55525e-8, -1.16342e-6, 1.54663e-7},
     .axis = {0e0, 0e0, 1e0}, .lower = -1.91986e0, .upper = 1.91986e0, .stop_stiffness = 6.584927638963794e6, .stop_damping = 1.3169855277927588e3, .ratio = 1e0, .efficiency = 1e0, .efficiency_back = 1e0}, /* shoulder */
    {.parent = 1, .joint = NH_HINGE, .at = {-3.03992e-2, -1.82778e-2, -5.42e-2}, .turn = {5e-1, -5e-1, -5e-1, -5e-1}, .mass = 1.03e-1, .centre = {-8.9847e-2, -8.382e-3, 1.8409e-2}, .inertia = {4.08002e-5, 1.47318e-4, 1.42487e-4, -1.97819e-5, -4.03016e-8, 8.97326e-9},
     .axis = {0e0, 0e0, 1e0}, .lower = -1.7453293e0, .upper = 1.7453293e0, .stop_stiffness = 6.966270649472752e6, .stop_damping = 1.3932541298945503e3, .ratio = 1e0, .efficiency = 1e0, .efficiency_back = 1e0}, /* upper_arm */
    {.parent = 2, .joint = NH_HINGE, .at = {-1.1257e-1, -2.8e-2, 0e0}, .turn = {7.071067811865476e-1, 0e0, 0e0, 7.071067811865476e-1}, .mass = 1.04e-1, .centre = {-9.807e-2, 3.2438e-3, 1.8283e-2}, .inertia = {2.87438e-5, 1.59844e-4, 1.4529e-4, 7.41152e-6, 1.26409e-6, -4.90188e-8},
     .axis = {0e0, 0e0, 1e0}, .lower = -1.69e0, .upper = 1.69e0, .stop_stiffness = 3.7354844447237025e6, .stop_damping = 7.470968889447405e2, .ratio = 1e0, .efficiency = 1e0, .efficiency_back = 1e0}, /* lower_arm */
    {.parent = 3, .joint = NH_HINGE, .at = {-1.349e-1, 5.2e-3, 0e0}, .turn = {7.071067811865476e-1, 0e0, 0e0, -7.071067811865476e-1}, .mass = 7.9e-2, .centre = {-1.03312e-4, -3.86143e-2, 2.81156e-2}, .inertia = {3.68263e-5, 2.5391e-5, 2.1e-5, 1.7893e-8, -5.28128e-8, 3.6412e-6},
     .axis = {0e0, 0e0, 1e0}, .lower = -1.658063e0, .upper = 1.658063e0, .stop_stiffness = 4.5081555962999305e5, .stop_damping = 9.01631119259986e1, .ratio = 1e0, .efficiency = 1e0, .efficiency_back = 1e0}, /* wrist */
    {.parent = 4, .joint = NH_HINGE, .at = {5.55112e-17, -6.11e-2, 1.81e-2}, .turn = {1.7209108230571014e-2, -1.7209108230571014e-2, 7.068973380865913e-1, 7.068973380865913e-1}, .mass = 8.7e-2, .centre = {2.14e-4, 2.45e-4, -2.5187e-2}, .inertia = {2.75087e-5, 4.33657e-5, 3.45059e-5, -3.35241e-7, -5.7352e-6, -5.17847e-8},
     .axis = {0e0, 0e0, 1e0}, .lower = -2.7438473e0, .upper = 2.8412063e0, .stop_stiffness = 3.213450607032702e4, .stop_damping = 6.4269012140654045e0, .ratio = 1e0, .efficiency = 1e0, .efficiency_back = 1e0}, /* gripper */
    {.parent = 5, .joint = NH_FIXED, .at = {0e0, 0e0, 0e0}, .turn = {1e0, 0e0, 0e0, 0e0}, .mass = 1.3444e-2, .centre = {-9.4002276e-4, 5.11713702e-2, -3.648128964e-2}, .inertia = {4.243445968113457e-6, 2.251929256516004e-6, 4.550321633370537e-6, 1.792694593947049e-8, -1.5935265136896477e-8, 1.6708227320502613e-6}}, /* camera_mount */
    {.parent = 5, .joint = NH_HINGE, .at = {2.02e-2, 1.88e-2, -2.34e-2}, .turn = {7.071067811865476e-1, 7.071067811865476e-1, 0e0, 0e0}, .mass = 1.2e-2, .centre = {-1.575e-3, -3.00244e-2, 1.92755e-2}, .inertia = {6.61427e-6, 1.89032e-6, 5.28738e-6, -3.19807e-7, -5.90717e-9, -1.09945e-7},
     .axis = {0e0, 0e0, 1e0}, .lower = -1.74533e-1, .upper = 1.7453292e0, .stop_stiffness = 6.4538890577280035e3, .stop_damping = 1.2907778115456008e0, .ratio = 1e0, .efficiency = 1e0, .efficiency_back = 1e0}, /* moving_jaw_so101_v1 */
};

static const nh_machine machine = {8, machine_link, {0e0, 0e0, -9.81e0}, 0, 0, 0, 0, 0, 0, 0};

/* The links that turn. */
static const int JOINT[] = {1, 2, 3, 4, 5, 7};

enum { GRIP_LINK = 5 };
static const double GRIP_AT[3] = {1.2e-2, -2.18e-4, -9.8127e-2};
