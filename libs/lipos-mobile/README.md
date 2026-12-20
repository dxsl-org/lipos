# lipos-mobile

Shared pure-Rust mobile runtime for Lipos on Android (`lipos-android`) and iOS (`lipos-ios`).

Provides:
- [`MobileSession`]: decouples `lipos::App` lifetime from suspendable native graphics surfaces so `Suspended`/`Detached` transitions never lose UI state or submit background GPU work.
- [`SoftPresenter`] (`softbuffer` over `ANativeWindow` / `UIKit`) and [`GpuPresenter`] (`wgpu` over Metal / Vulkan with dirty-row uploads).
- Shared URL validation (`http`, `https`, `mailto`), standard directories, `LIPOS_SMOKE` automation hooks, and AccessKit tree conversion (`feature = "accesskit"`).
