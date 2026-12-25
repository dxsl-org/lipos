// SPDX-License-Identifier: MIT OR Apache-2.0
//! Design systems for [Lipos](https://github.com/dxsl-org/lipos): each is a
//! [`Design`](lipos::theme::Design) with a light and a dark theme sharing its
//! own [`Look`](lipos::theme::Look). Pick one for an app:
//!
//! ```no_run
//! # fn app(app: &mut lipos::App) {
//! app.set_design(&lipos_designs::FLUENT);
//! # }
//! ```
//!
//! or let [`native_design`] pick the one for the OS (feature `native`). The
//! app keeps following the system palette, accent and contrast.
//!
//! | Feature | Design | Look |
//! |---|---|---|
//! | `fluent` | [`FLUENT`] | Windows 11 inspired: 4 px corners, accent-filled marks, layered fills |
//! | `material` | [`MATERIAL`] | Material 3: pill buttons, tonal surfaces, state layers |
//! | `cupertino` | [`CUPERTINO`] | macOS inspired: compact, soft depth, blue focus glow |
//! | `cellos` | [`CELLOS`] | Cellos house style: dark-first, quiet borders, tight spacing |
//! | `classic` | [`CLASSIC`] | Classic desktop: grey 3D bevels, square corners |
//! | `paper` | [`PAPER`] | Cellos's reading look (usable everywhere): linear icons like `CELLOS`, book-page colours and ruled borders for calm reading |
//!
//! Both `CELLOS` and `PAPER` are house designs crafted for Cellos and
//! usable on any OS: `CELLOS` is the dark-first workspace look, while
//! `PAPER` pairs the same linear iconography with warm page- and
//! book-inspired surfaces and borders (light and dark) for relaxed reading.
//!
//! No platform fonts, icons or images are bundled: the designs are drawn.
#![no_std]
#![deny(missing_docs)]

extern crate alloc;

#[allow(dead_code)] // each design uses part of it
mod skin;
pub use skin::Themed;

#[cfg(feature = "classic")]
mod classic;
#[cfg(feature = "classic")]
pub use classic::{Classic, ClassicLook, CLASSIC, CLASSIC_DARK, CLASSIC_LIGHT};

#[cfg(feature = "cupertino")]
mod cupertino;
#[cfg(feature = "cupertino")]
pub use cupertino::{Cupertino, CupertinoLook, CUPERTINO, CUPERTINO_DARK, CUPERTINO_LIGHT};

#[cfg(feature = "fluent")]
mod fluent;
#[cfg(feature = "fluent")]
pub use fluent::{Fluent, FluentLook, FLUENT, FLUENT_DARK, FLUENT_LIGHT};

#[cfg(feature = "cellos")]
mod cellos;
#[cfg(feature = "cellos")]
pub use cellos::{Cellos, CellosLook, CELLOS, CELLOS_DARK, CELLOS_LIGHT};

/// Deprecated aliases for [`Cellos`], [`CellosLook`], [`CELLOS`], [`CELLOS_DARK`], and [`CELLOS_LIGHT`].
#[cfg(feature = "cellos")]
#[deprecated(
    since = "0.5.1",
    note = "renamed to `Cellos`, `CellosLook`, `CELLOS`, `CELLOS_LIGHT`, `CELLOS_DARK`"
)]
pub use cellos::{
    Cellos as Lipos, CellosLook as LiposLook, CELLOS as LIPOS, CELLOS_DARK as LIPOS_DARK,
    CELLOS_LIGHT as LIPOS_LIGHT,
};

#[cfg(feature = "material")]
mod material;
#[cfg(feature = "material")]
pub use material::{Material, MaterialLook, MATERIAL, MATERIAL_DARK, MATERIAL_LIGHT};

#[cfg(feature = "paper")]
mod paper;
#[cfg(feature = "paper")]
pub use paper::{Paper, PaperLook, PAPER, PAPER_DARK, PAPER_LIGHT};

/// The design for the OS this app is built for: Fluent on Windows, Cupertino
/// on macOS and iOS, Material 3 on Android, Cellos elsewhere (Linux desktops, Cellos).
#[cfg(feature = "native")]
pub fn native_design() -> &'static dyn lipos::theme::Design {
    if cfg!(windows) {
        &FLUENT
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        &CUPERTINO
    } else if cfg!(target_os = "android") {
        &MATERIAL
    } else {
        &CELLOS
    }
}
