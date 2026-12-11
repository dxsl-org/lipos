# lipos-build

Compile [Lipos](https://crates.io/crates/lipos) `.lps` files from `build.rs`:

```rust,ignore
// build.rs
fn main() {
    lipos_build::compile("ui/*.lps");
}
```

Each `ui/<name>.lps` becomes `$OUT_DIR/<name>.rs`, and files they import are
compiled too. `$OUT_DIR/lps.rs` includes them all; include it in one module:
`include!(concat!(env!("OUT_DIR"), "/lps.rs"));`.

License: MIT OR Apache-2.0.
