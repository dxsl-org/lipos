// SPDX-License-Identifier: MIT OR Apache-2.0
//! `animate p { .. }` and `states { .. }` inside an element.

use super::ast::{Animation, State};
use super::lexer::Tok;
use super::parser::{PResult, Parser};

impl Parser<'_> {
    /// `animate prop { duration: e; easing: name; }`
    pub(super) fn animation(&mut self) -> PResult<Animation> {
        self.bump();
        let prop = self.name("the property to animate")?;
        self.expect_punct("{")?;
        let mut a = Animation {
            prop,
            duration: None,
            easing: None,
        };
        while !self.eat_punct("}") {
            if self.at_word("duration") && self.peek_at(1).kind == Tok::Punct(":") {
                self.bump();
                self.bump();
                a.duration = Some(self.expr()?);
            } else if self.at_word("easing") && self.peek_at(1).kind == Tok::Punct(":") {
                self.bump();
                self.bump();
                a.easing = Some(self.name("an easing: linear, ease_in, ease_out or ease_in_out")?);
            } else {
                return self.unexpected("`duration: ..;` or `easing: ..;`");
            }
            self.expect_punct(";")?;
        }
        Ok(a)
    }

    /// `states { name when cond { p: v; .. } .. }`
    pub(super) fn states(&mut self) -> PResult<Vec<State>> {
        self.bump();
        self.expect_punct("{")?;
        let mut out = Vec::new();
        while !self.eat_punct("}") {
            let name = self.name("a state name")?;
            if !self.at_word("when") {
                return self.unexpected("`when`");
            }
            self.bump();
            let when = self.header_expr()?;
            self.expect_punct("{")?;
            let mut bindings = Vec::new();
            while !self.eat_punct("}") {
                bindings.push(self.binding()?);
            }
            out.push(State {
                name,
                when,
                bindings,
            });
        }
        Ok(out)
    }
}
