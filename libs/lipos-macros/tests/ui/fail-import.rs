// SPDX-License-Identifier: MIT OR Apache-2.0
// `lps!` has no file to resolve an import against.
lipos::lps!(
    r#"
import { Row } from "row.lps";
component T { Text { } }
"#
);

fn main() {}
