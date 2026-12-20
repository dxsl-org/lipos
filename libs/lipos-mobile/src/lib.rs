// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../README.md")]
#![deny(missing_docs)]

#[cfg(feature = "accesskit")]
pub mod access;
pub mod present;
#[cfg(feature = "gpu")]
pub mod present_gpu;
pub mod present_soft;
pub mod services;
pub mod session;

pub use present::{Backend, HeadlessPresenter, MobilePresent, RawSurface};
#[cfg(feature = "gpu")]
pub use present_gpu::GpuPresenter;
pub use present_soft::SoftPresenter;
pub use session::{FrameOutcome, MobileSession};
