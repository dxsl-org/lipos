# lipos-preview

Live `.lipos` preview and dynamic widget-tree evaluator for
[Lipos](https://github.com/dxsl-org/lipos).

`lipos-preview` parses `.lipos` files via `lipos-compiler` and constructs a
live, interactive `lipos::Node` tree directly in memory — without invoking
`rustc` — powering instant hot-reload previews in `cargo lipos preview` and
in-browser `.lipos` playgrounds.

License: MIT OR Apache-2.0.
