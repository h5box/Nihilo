//! MJCF, the format of MuJoCo, in both directions. Written after its documentation,
//! <https://mujoco.readthedocs.io/en/stable/XMLreference.html>.

mod read;
mod write;

pub use read::read;
pub use write::write;
