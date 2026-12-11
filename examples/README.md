# Lipos examples

Small `.lps` programs, one feature each, the [7GUIs](https://eugenkiss.github.io/7guis/tasks)
tasks, and four demo apps. Every component is compiled by `build.rs`, its first
frame is checked against a recorded hash, and its behaviour is tested headless:

```sh
cargo test -p lipos-examples                  # all of it
UPDATE_FRAMES=1 cargo test -p lipos-examples  # re-record frames after a visible change
```

| Group | Files | Desktop runner |
|---|---|---|
| Language features | `lps/{hello,counter,two_way,element_names,callbacks,structs_enums,slots,imports,lists,list_view,conditionals}.lps` | `cargo run -p lipos-examples --bin feature -- <name>` |
| Visual and input features | `lps/{styled_text,boxes,text_fields,keys,focus,timer,animation,flex,drawing,rich_text}.lps` | `cargo run -p lipos-examples --bin feature -- <name>` |
| 7GUIs | `lps/gui7_*.lps` | `cargo run -p lipos-examples --bin gui7_<task>` |
| Demo apps | `lps/app_*.lps`: image generator (background thread), settings (pages, theme switch), dashboard (timers, charts), notes (long list, clipboard, CJK fallback) | `cargo run -p lipos-examples --bin app_<name>` |
| Port of Cellos' robot dashboard | `lps/robot_dashboard.lps`: the original simulation in `.lps`, tested against it | `cargo run -p lipos-examples --bin robot_dashboard` |

The Rust each group's `.lps` names (paint functions, models, workers) is in
`src/{features,features2,gui7,apps}.rs`. All `.lps` files of the crate share one
namespace, so component names are unique across files.
