// SPDX-License-Identifier: MIT OR Apache-2.0
//! Extended widget-tree helpers for `lipos-preview`: `states` folding, flex
//! item property wrapping, `KeepHandlesNode`, reactive `DynamicForNode`, and
//! reactive `ListView::rows` construction.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use lipos::prelude::widget::*;
use lipos_compiler::preview_ast::{Binding, Component, Element, Expr, ExprKind, For, TypeDecl};

use crate::build::{find_binding, parse_align_items, wrap_nodes, Builder};
use crate::eval::{collect_deps, EvalEnv};
use crate::value::PreviewValue;

/// Owned snapshot of `Builder` context for closures (`PopupAnchor`, `HoverCard`,
/// `DynamicForNode`, `ListView::rows`).
#[derive(Clone)]
pub(crate) struct BuilderData {
    pub(crate) components: Rc<HashMap<String, Component>>,
    pub(crate) types: Rc<HashMap<String, TypeDecl>>,
    pub(crate) root: Option<PathBuf>,
    pub(crate) component_dirs: Rc<HashMap<String, PathBuf>>,
    pub(crate) comp_dir: Option<PathBuf>,
    pub(crate) depth: usize,
}

impl BuilderData {
    pub(crate) fn from_builder(b: &Builder<'_>, types: Rc<HashMap<String, TypeDecl>>) -> Self {
        Self {
            components: Rc::new(b.components.clone()),
            types,
            root: b.root.map(PathBuf::from),
            component_dirs: Rc::new(b.component_dirs.clone()),
            comp_dir: b.comp_dir.map(PathBuf::from),
            depth: b.depth,
        }
    }

    pub(crate) fn as_builder(&self) -> Builder<'_> {
        Builder {
            components: &self.components,
            types: &self.types,
            root: self.root.as_deref(),
            component_dirs: &self.component_dirs,
            comp_dir: self.comp_dir.as_deref(),
            depth: self.depth,
        }
    }
}

/// Transparent 1-child wrapper that keeps reactive [`SubscriptionHandle`]s alive
/// for the exact lifetime of the wrapped subtree.
pub(crate) struct KeepHandlesNode {
    child: Box<dyn Node>,
    _handles: Rc<RefCell<Vec<SubscriptionHandle>>>,
}

impl KeepHandlesNode {
    pub(crate) fn wrap(
        child: Box<dyn Node>,
        handles: Rc<RefCell<Vec<SubscriptionHandle>>>,
    ) -> Box<dyn Node> {
        Box::new(Self {
            child,
            _handles: handles,
        })
    }
}

impl Node for KeepHandlesNode {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn translate(&mut self, d: Point) -> bool {
        self.child.translate(d)
    }

    fn is_collapsed(&self) -> bool {
        self.child.is_collapsed()
    }

    fn paints_over_children(&self) -> bool {
        false
    }

    fn layout_in_place(&mut self, cx: &mut LayoutCx<'_>) -> bool {
        self.child.layout_in_place(cx)
    }

    fn relayout_inside(&mut self, cx: &mut LayoutCx<'_>) -> bool {
        self.child.relayout_inside(cx)
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}

/// Layout configuration inherited by a [`DynamicForNode`] from its parent container.
#[derive(Clone, Copy)]
pub(crate) struct ForContainerCfg {
    pub(crate) horizontal: bool,
    pub(crate) hug: bool,
    pub(crate) gap: f32,
    pub(crate) align_items: Option<AlignItems>,
    pub(crate) justify: Option<Justify>,
    pub(crate) wrap: Option<FlexWrap>,
    pub(crate) align_content: Option<AlignContent>,
    pub(crate) flex_items: bool,
}

impl Default for ForContainerCfg {
    fn default() -> Self {
        Self {
            horizontal: false,
            hug: true,
            gap: 4.0,
            align_items: None,
            justify: None,
            wrap: None,
            align_content: None,
            flex_items: false,
        }
    }
}

/// Reactive `Node` for `.lipos` `for item[i] in list { ... }` blocks.
///
/// Subscribes to every signal read by the iterable expression, marks bounds dirty
/// and requests layout on change, and rebuilds its child widgets on the next
/// `measure` / `layout` pass.
pub(crate) struct DynamicForNode {
    loop_node: For,
    env: EvalEnv,
    builder_data: BuilderData,
    cfg: ForContainerCfg,
    dep_signals: Vec<Signal<PreviewValue>>,
    dirty_rebuild: Rc<Cell<bool>>,
    _watch_handles: Vec<SubscriptionHandle>,
    inner: Box<dyn Node>,
    inner_handles: Rc<RefCell<Vec<SubscriptionHandle>>>,
    item_count: usize,
    bounds: Rect,
}

impl DynamicForNode {
    pub(crate) fn new(
        loop_node: For,
        env: EvalEnv,
        builder_data: BuilderData,
        cfg: ForContainerCfg,
    ) -> Self {
        let mut dep_names = HashSet::new();
        collect_deps(&loop_node.iter, &env, &mut dep_names);
        let mut dep_signals = Vec::new();
        let dirty_rebuild = Rc::new(Cell::new(false));
        let mut watch_handles = Vec::new();
        for name in dep_names {
            if let Some(sig) = env.get_signal(&name) {
                let flag = Rc::clone(&dirty_rebuild);
                watch_handles.push(sig.subscribe(move || {
                    flag.set(true);
                }));
                dep_signals.push(sig);
            }
        }
        let (inner, inner_handles, item_count) =
            Self::build_inner(&loop_node, &env, &builder_data, cfg);
        Self {
            loop_node,
            env,
            builder_data,
            cfg,
            dep_signals,
            dirty_rebuild,
            _watch_handles: watch_handles,
            inner,
            inner_handles,
            item_count,
            bounds: Rect::ZERO,
        }
    }

    fn build_inner(
        loop_node: &For,
        env: &EvalEnv,
        builder_data: &BuilderData,
        cfg: ForContainerCfg,
    ) -> (Box<dyn Node>, Rc<RefCell<Vec<SubscriptionHandle>>>, usize) {
        let iter_env = env.with_fresh_handles();
        let list = match iter_env.eval(&loop_node.iter) {
            PreviewValue::List(xs) => xs,
            _ => Vec::new(),
        };
        let count = list.len();
        let mut fb = if cfg.horizontal {
            FlexBox::row()
        } else {
            FlexBox::column()
        };
        if cfg.hug {
            fb = fb.hug();
        }
        fb = fb.gap(cfg.gap);
        if let Some(a) = cfg.align_items {
            fb = fb.align_items(a);
        }
        if let Some(j) = cfg.justify {
            fb = fb.justify(j);
        }
        if let Some(w) = cfg.wrap {
            fb = fb.wrap(w);
        }
        if let Some(ac) = cfg.align_content {
            fb = fb.align_content(ac);
        }
        let builder = builder_data.as_builder();
        let mut no_slot = None;
        for (idx, item) in list.into_iter().enumerate() {
            let mut locals = vec![(loop_node.var.text.clone(), item)];
            if let Some(index_name) = &loop_node.index {
                locals.push((index_name.text.clone(), PreviewValue::Int(idx as i32)));
            }
            let sub_env = iter_env.with_locals(locals);
            if cfg.flex_items {
                fb = builder.add_flex_children(&loop_node.body, &sub_env, &mut no_slot, fb);
            } else {
                let children = builder.build_nodes(&loop_node.body, &sub_env, &mut no_slot);
                fb = fb.with_children(children);
            }
        }
        (fb.into_node(), iter_env.handles, count)
    }

    fn sync_if_dirty(&mut self) {
        if self.dirty_rebuild.replace(false) {
            let (inner, handles, count) =
                Self::build_inner(&self.loop_node, &self.env, &self.builder_data, self.cfg);
            self.inner = inner;
            self.inner_handles = handles;
            self.item_count = count;
        }
    }
}

struct RebuildProbe {
    dirty: Rc<Cell<bool>>,
}

impl Measure for RebuildProbe {
    fn changed(&self, _font: &mut lipos::render::FontContext) -> bool {
        self.dirty.get()
    }
}

impl Node for DynamicForNode {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.sync_if_dirty();
        let size = self.inner.layout(constraints, cx);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.sync_if_dirty();
        self.inner.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        if self.item_count > 0 && !self.dirty_rebuild.get() {
            self.inner.paint(cx);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if self.item_count > 0 && !self.dirty_rebuild.get() {
            self.inner.event(event, cx)
        } else {
            false
        }
    }

    fn translate(&mut self, d: Point) -> bool {
        let moved = self.inner.translate(d);
        if moved {
            self.bounds = self.inner.bounds();
        }
        moved
    }

    fn is_collapsed(&self) -> bool {
        if self.dirty_rebuild.get() {
            match self.env.eval(&self.loop_node.iter) {
                PreviewValue::List(xs) => xs.is_empty(),
                _ => true,
            }
        } else {
            self.item_count == 0
        }
    }

    fn paints_over_children(&self) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = Vec::with_capacity(self.dep_signals.len());
        let rect = self.bounds;
        let probe: Rc<dyn Measure> = Rc::new(RebuildProbe {
            dirty: Rc::clone(&self.dirty_rebuild),
        });
        for sig in &self.dep_signals {
            let flag = Rc::clone(&self.dirty_rebuild);
            let reg = region.clone();
            let probe_c = Rc::clone(&probe);
            handles.push(sig.subscribe(move || {
                flag.set(true);
                reg.borrow_mut().mark_measure(rect, Rc::clone(&probe_c));
            }));
        }
        handles
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.inner)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.inner)
    }
}

/// Fold `el.states` into conditional ternary expressions on `el.bindings`.
pub(crate) fn fold_states(el: &Element) -> Cow<'_, Element> {
    if el.states.is_empty() {
        return Cow::Borrowed(el);
    }
    let mut out = el.clone();
    out.states.clear();

    let mut prop_names: Vec<&str> = Vec::new();
    for s in &el.states {
        for b in &s.bindings {
            if !b.two_way && !prop_names.contains(&b.name.text.as_str()) {
                prop_names.push(b.name.text.as_str());
            }
        }
    }

    for prop_name in prop_names {
        let base_idx = if let Some(idx) = out.bindings.iter().position(|b| b.name.text == prop_name)
        {
            idx
        } else {
            let fallback = default_state_base_expr(prop_name);
            let name = el
                .states
                .iter()
                .flat_map(|s| s.bindings.iter())
                .find(|b| b.name.text == prop_name)
                .unwrap()
                .name
                .clone();
            out.bindings.push(Binding {
                name,
                two_way: false,
                value: fallback,
            });
            out.bindings.len() - 1
        };

        let mut value = out.bindings[base_idx].value.clone();
        for s in el.states.iter().rev() {
            if let Some(b) = s.bindings.iter().find(|b| b.name.text == prop_name) {
                let span = b.value.span.clone();
                value = Expr {
                    kind: ExprKind::Ternary(
                        Box::new(s.when.clone()),
                        Box::new(b.value.clone()),
                        Box::new(value),
                    ),
                    span,
                };
            }
        }
        out.bindings[base_idx].value = value;
    }

    Cow::Owned(out)
}

fn default_state_base_expr(prop: &str) -> Expr {
    let kind = match prop {
        "opacity" => ExprKind::Float(1.0),
        "enabled" => ExprKind::Bool(true),
        "clip" | "focusable" => ExprKind::Bool(false),
        "border_radius"
        | "border_width"
        | "padding"
        | "drop_shadow_blur"
        | "drop_shadow_offset_x"
        | "drop_shadow_offset_y" => ExprKind::Float(0.0),
        "background" | "border_color" | "color" | "drop_shadow_color" => {
            ExprKind::Color([0, 0, 0, 0])
        }
        _ => ExprKind::Int(0),
    };
    Expr { kind, span: 0..0 }
}

/// Returns `true` if `name` is a flex-child layout property (`grow`, `shrink`, etc.).
pub(crate) fn is_flex_child_only(name: &str) -> bool {
    matches!(
        name,
        "grow" | "shrink" | "min_size" | "max_size" | "align_self"
    )
}

/// Returns `true` if `el` specifies any flex-child layout property.
pub(crate) fn has_flex_child_props(el: &Element) -> bool {
    el.bindings.iter().any(|b| is_flex_child_only(&b.name.text))
}

/// Wrap `node` in a [`FlexItem`] honoring `grow`, `shrink`, `min_size`, `max_size`, and `align_self`.
pub(crate) fn wrap_flex_item(node: Box<dyn Node>, el: &Element, env: &EvalEnv) -> FlexItem {
    let mut item = match find_binding(el, "grow") {
        Some(b) => FlexItem::grow(node, env.eval(&b.value).as_float().max(0.0)),
        None => FlexItem::fixed(node),
    };
    if let Some(b) = find_binding(el, "shrink") {
        item = item.shrink(env.eval(&b.value).as_float().max(0.0));
    }
    if let Some(b) = find_binding(el, "min_size") {
        item = item.min_size(env.eval(&b.value).as_float().max(0.0));
    }
    if let Some(b) = find_binding(el, "max_size") {
        item = item.max_size(env.eval(&b.value).as_float().max(0.0));
    }
    if let Some(b) = find_binding(el, "align_self") {
        item = item.align_self(parse_align_items(&env.eval(&b.value).as_str()));
    }
    item
}

/// Build a reactive [`VirtualListView`] for `ListView { for item[i] in list { ... } }`.
pub(crate) fn build_list_view_rows(
    loop_node: &For,
    row_h: f32,
    builder_data: BuilderData,
    env: &EvalEnv,
) -> VirtualListView {
    let items = env.derived(&loop_node.iter, |v| match v {
        PreviewValue::List(xs) => xs.clone(),
        _ => Vec::new(),
    });
    let model_sig = Signal::new(ModelRc::from(items.get().clone()));
    {
        let items_c = items.clone();
        let model_c = model_sig.clone();
        let handle = items.subscribe(move || {
            model_c.set(ModelRc::from(items_c.get().clone()));
        });
        env.handles.borrow_mut().push(handle);
    }

    let env_c = env.clone();
    let loop_c = loop_node.clone();
    let mut w = ListView::rows(&model_sig, move |item_sig, idx_sig| {
        let mut locals = vec![(loop_c.var.text.clone(), item_sig.get().clone())];
        if let Some(idx_name) = &loop_c.index {
            locals.push((idx_name.text.clone(), PreviewValue::Int(*idx_sig.get())));
        }
        let sub_env = env_c.with_fresh_handles().with_locals(locals);
        let builder = builder_data.as_builder();
        let mut no_slot = None;
        let node = wrap_nodes(builder.build_nodes(&loop_c.body, &sub_env, &mut no_slot));
        KeepHandlesNode::wrap(node, sub_env.handles)
    });
    if row_h > 0.0 {
        w = w.item_height(row_h);
    }
    w
}
