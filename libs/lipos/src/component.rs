// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a component struct is made of, whether `.lps` generated it or a person
//! wrote it: [`Callback`]s for the events it raises and a [`TreeSlot`] for its
//! widget tree. Both are cheap shared handles, so the struct can be `Clone`:
//! keep one clone to talk to the component, place another in the tree.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc};
use core::cell::RefCell;

use crate::node::{IntoNode, Node};
use crate::widgets::Space;

/// An event a component raises, with arguments `A` (a tuple) and a result `R`.
///
/// The component calls it; the code using the component attaches what runs.
/// Clones share the attached handler.
///
/// ```rust
/// use lipos::Callback;
///
/// let submitted = Callback::<(String,), bool>::new();
/// assert!(!submitted.call((String::from("lipos"),))); // nothing attached: `false`
/// submitted.set(|(query,)| query == "lipos");
/// assert!(submitted.call((String::from("lipos"),)));
/// ```
pub struct Callback<A, R = ()> {
    handler: Rc<RefCell<Option<Handler<A, R>>>>,
}

/// An attached callback handler, shared so `call` can run it unborrowed.
type Handler<A, R> = Rc<dyn Fn(A) -> R>;

impl<A, R> Clone for Callback<A, R> {
    fn clone(&self) -> Self {
        Self {
            handler: Rc::clone(&self.handler),
        }
    }
}

impl<A, R> Default for Callback<A, R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A, R> Callback<A, R> {
    /// A callback with no handler attached.
    pub fn new() -> Self {
        Self {
            handler: Rc::new(RefCell::new(None)),
        }
    }

    /// Attach `f`, replacing the handler attached before.
    pub fn set(&self, f: impl Fn(A) -> R + 'static) {
        *self.handler.borrow_mut() = Some(Rc::new(f));
    }

    /// Run the attached handler; with none attached, return `R::default()`.
    /// The handler may attach another one while it runs.
    pub fn call(&self, args: A) -> R
    where
        R: Default,
    {
        let handler = self.handler.borrow().clone();
        handler.map_or_else(R::default, |f| f(args))
    }
}

/// A component's widget tree, held until a parent places it.
///
/// Clones share the slot; [`IntoNode`] takes the tree out, so a component is
/// placed once. Placing it twice is a mistake: debug builds panic, release
/// builds place an empty node the second time.
#[derive(Clone)]
pub struct TreeSlot {
    tree: Rc<RefCell<Option<Box<dyn Node>>>>,
}

impl TreeSlot {
    /// A slot holding `tree`.
    pub fn new(tree: impl IntoNode) -> Self {
        Self {
            tree: Rc::new(RefCell::new(Some(tree.into_node()))),
        }
    }
}

impl IntoNode for TreeSlot {
    fn into_node(self) -> Box<dyn Node> {
        let tree = self.tree.borrow_mut().take();
        debug_assert!(tree.is_some(), "a component's tree is placed only once");
        tree.unwrap_or_else(|| Box::new(Space::new(0.0, 0.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use alloc::string::String;

    #[test]
    fn a_callback_runs_its_latest_handler_and_clones_share_it() {
        let changed = Callback::<(i32,)>::new();
        let seen = Signal::new(0);
        let s = seen.clone();
        let raiser = changed.clone();
        changed.set(move |(n,)| s.set(n));
        raiser.call((3,));
        assert_eq!(*seen.get(), 3);
        changed.set(|_| {});
        raiser.call((4,));
        assert_eq!(*seen.get(), 3);
    }

    #[test]
    fn a_follower_tracks_its_source_and_bound_signals_share_writes() {
        let source = Signal::new(1);
        let follower = Signal::new(0);
        follower.follow(source.map(|n| n * 10));
        assert_eq!(*follower.get(), 10);
        source.set(2);
        assert_eq!(*follower.get(), 20);

        let (a, b) = (Signal::new(String::from("a")), Signal::new(String::new()));
        b.bind(&a);
        assert_eq!(*b.get(), "a");
        b.set(String::from("b"));
        assert_eq!(*a.get(), "b");
        a.set(String::from("c"));
        assert_eq!(*b.get(), "c");
    }
}
