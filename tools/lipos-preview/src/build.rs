// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dynamic widget tree construction mapping `.lipos` AST nodes onto real `lipos` widgets.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use lipos::date::DateLabels;
use lipos::insets::SafeEdges;
use lipos::layout::Length;
use lipos::node::Node as LiposNode;
use lipos::platform::{CursorIcon, ReturnKeyAction, TextInputKind};
use lipos::prelude::*;
use lipos::text::{FontWeight, HorizontalAlignment, TextOverflow, TextWrap, VerticalAlignment};
use lipos_compiler::preview_ast::{
    Binding, Component, Element, Expr, ExprKind, Handler, Node, TypeDecl,
};

use crate::build_ext::{
    build_list_view_rows, fold_states, has_flex_child_props, is_flex_child_only, wrap_flex_item,
    BuilderData, DynamicForNode, ForContainerCfg, KeepHandlesNode,
};
use crate::eval::{
    access_field, collect_deps, link_signals_two_way, link_typed_two_way, CallbackMap, EvalEnv,
    PreviewMethod,
};
use crate::value::PreviewValue;

/// Maximum nested component instantiation depth before returning an error alert.
pub(crate) const MAX_COMPONENT_DEPTH: usize = 32;

/// One-way reactive property binding payload (boxed to keep `PropBinding` compact).
pub(crate) struct OneWayBinding {
    pub(crate) initial: PreviewValue,
    pub(crate) parent_env: EvalEnv,
    pub(crate) expr: Expr,
}

/// How a parent component binds a property onto a child component.
pub(crate) enum PropBinding {
    /// One-way reactive binding (`prop: expr;`): child follows parent expression.
    OneWay(Box<OneWayBinding>),
    /// Two-way binding (`prop @= parent_prop;`): parent and child stay synchronized.
    TwoWay { parent_signal: Signal<PreviewValue> },
}

pub(crate) struct Builder<'a> {
    pub(crate) components: &'a HashMap<String, Component>,
    pub(crate) types: &'a HashMap<String, TypeDecl>,
    pub(crate) root: Option<&'a Path>,
    pub(crate) component_dirs: &'a HashMap<String, PathBuf>,
    pub(crate) comp_dir: Option<&'a Path>,
    pub(crate) depth: usize,
}

impl<'a> Builder<'a> {
    pub(crate) fn instantiate(
        &self,
        comp: &Component,
        mut prop_bindings: HashMap<String, PropBinding>,
        callbacks: CallbackMap,
        slot_children: Vec<Box<dyn LiposNode>>,
        parent_expose: Option<(&EvalEnv, &str)>,
    ) -> Box<dyn LiposNode> {
        if self.depth >= MAX_COMPONENT_DEPTH {
            return Alert::new("Maximum component nesting depth exceeded")
                .kind(AlertKind::Error)
                .into_node();
        }
        let env = EvalEnv::new(comp, self.types);
        for (name, cb) in callbacks {
            env.callbacks.borrow_mut().insert(name, cb);
        }
        // Define component properties in declaration order so later defaults can read earlier ones.
        for prop in &comp.properties {
            let binding = prop_bindings.remove(&prop.name.text);
            let initial = match &binding {
                Some(PropBinding::TwoWay { parent_signal }) => parent_signal.get().clone(),
                Some(PropBinding::OneWay(ow)) => ow.initial.clone(),
                None => {
                    if let Some(def) = &prop.default {
                        env.eval(def)
                    } else {
                        PreviewValue::default_for_type_with(&prop.ty.text, &env.types)
                    }
                }
            };
            let child_sig = if prop.public {
                if let Some((parent_env, id)) = parent_expose {
                    let key = format!("{id}.{}", prop.name.text);
                    if let Some(existing) = parent_env.get_signal(&key) {
                        existing.set(initial);
                        env.signals
                            .borrow_mut()
                            .insert(prop.name.text.clone(), existing.clone());
                        existing
                    } else {
                        let sig = env.define_signal(&prop.name.text, initial);
                        parent_env.signals.borrow_mut().insert(key, sig.clone());
                        sig
                    }
                } else {
                    env.define_signal(&prop.name.text, initial)
                }
            } else {
                env.define_signal(&prop.name.text, initial)
            };

            match binding {
                Some(PropBinding::TwoWay { parent_signal }) => {
                    link_signals_two_way(&parent_signal, &child_sig, &env.handles);
                }
                Some(PropBinding::OneWay(ow)) => {
                    let OneWayBinding {
                        parent_env, expr, ..
                    } = *ow;
                    let mut deps = HashSet::new();
                    collect_deps(&expr, &parent_env, &mut deps);
                    for dep in deps {
                        if let Some(p_sig) = parent_env.get_signal(&dep) {
                            let p_env_c = parent_env.clone();
                            let expr_c = expr.clone();
                            let c_sig = child_sig.clone();
                            env.handles.borrow_mut().push(p_sig.subscribe(move || {
                                let next = p_env_c.eval(&expr_c);
                                if *c_sig.get() != next {
                                    c_sig.set(next);
                                }
                            }));
                        }
                    }
                }
                None => {}
            }
        }

        // Expose `pub fn` methods on named child component instances (`Child as c`).
        if let Some((parent_env, id)) = parent_expose {
            for f in &comp.functions {
                if f.public {
                    let child_env_c = env.clone();
                    let f_name = f.name.text.clone();
                    let method_cb: PreviewMethod = Rc::new(move |args, depth| {
                        child_env_c.call_function_at_depth(&f_name, args, depth)
                    });
                    parent_env
                        .methods
                        .borrow_mut()
                        .insert(format!("{id}.{}", f.name.text), method_cb);
                }
            }
        }

        // Pre-register named widget/component members, focus handles, and popup handles
        // so sibling references resolve in any order.
        predeclare_members(&comp.body, &env, self.components);

        let sub_builder = Builder {
            components: self.components,
            types: self.types,
            root: self.root,
            component_dirs: self.component_dirs,
            comp_dir: self
                .component_dirs
                .get(&comp.name.text)
                .map(PathBuf::as_path)
                .or(self.comp_dir),
            depth: self.depth + 1,
        };
        let top_popups: Vec<Element> = comp
            .body
            .iter()
            .filter_map(|n| match n {
                Node::Element(el) if el.name.text == "PopupWindow" => Some(el.clone()),
                _ => None,
            })
            .collect();
        let mut slot_box = Some(slot_children);
        let nodes = sub_builder.build_nodes(&comp.body, &env, &mut slot_box);
        let root = if nodes.len() == 1 {
            nodes.into_iter().next().unwrap()
        } else {
            FlexBox::column().hug().with_children(nodes).into_node()
        };
        let root = sub_builder.attach_popups(root, &top_popups, &env);
        KeepHandlesNode::wrap(root, env.handles)
    }

    pub(crate) fn build_nodes(
        &self,
        nodes: &[Node],
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
    ) -> Vec<Box<dyn LiposNode>> {
        self.build_nodes_with_for_cfg(nodes, env, slot_children, ForContainerCfg::default())
    }

    fn build_nodes_with_for_cfg(
        &self,
        nodes: &[Node],
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
        for_cfg: ForContainerCfg,
    ) -> Vec<Box<dyn LiposNode>> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                Node::Element(el) => {
                    if el.name.text == "PopupWindow" {
                        continue;
                    }
                    out.push(self.build_element(el, env, slot_children));
                }
                Node::If(cond_node) => {
                    let cond_sig = env.derived(&cond_node.cond, PreviewValue::as_bool);
                    let then_children =
                        self.build_nodes_with_for_cfg(&cond_node.then, env, slot_children, for_cfg);
                    let then_widget = wrap_nodes(then_children);
                    let mut when = When::new(&cond_sig, then_widget);
                    if let Some(other) = &cond_node.otherwise {
                        let else_children =
                            self.build_nodes_with_for_cfg(other, env, slot_children, for_cfg);
                        when = when.otherwise(wrap_nodes(else_children));
                    }
                    out.push(when.into_node());
                }
                Node::For(loop_node) => {
                    let data = BuilderData::from_builder(self, Rc::clone(&env.types));
                    let dyn_for =
                        DynamicForNode::new(loop_node.clone(), env.clone(), data, for_cfg);
                    out.push(dyn_for.into_node());
                }
                Node::Slot(_) => {
                    if let Some(children) = slot_children.take() {
                        out.extend(children);
                    }
                }
            }
        }
        out
    }

    fn attach_popups(
        &self,
        node: Box<dyn LiposNode>,
        popups: &[Element],
        env: &EvalEnv,
    ) -> Box<dyn LiposNode> {
        let named_popups: Vec<(&str, &Element)> = popups
            .iter()
            .filter_map(|p| p.id.as_ref().map(|id| (id.text.as_str(), p)))
            .collect();
        if named_popups.is_empty() {
            return node;
        }
        let mut anchor = PopupAnchor::new(node);
        for (id, p) in named_popups {
            let handle = env
                .popup_handles
                .borrow()
                .get(id)
                .cloned()
                .unwrap_or_else(|| {
                    let h = PopupHandle::new();
                    env.popup_handles
                        .borrow_mut()
                        .insert(id.to_string(), h.clone());
                    h
                });
            let data = BuilderData::from_builder(self, Rc::clone(&env.types));
            let env_c = env.clone();
            let children_c = p.children.clone();
            anchor = anchor.popup(&handle, move || {
                let sub_env = env_c.with_fresh_handles();
                let builder = data.as_builder();
                let mut no_slot = None;
                let content = wrap_nodes(builder.build_nodes(&children_c, &sub_env, &mut no_slot));
                KeepHandlesNode::wrap(content, sub_env.handles)
            });
        }
        anchor.into_node()
    }

    #[inline(never)]
    fn build_element(
        &self,
        el: &Element,
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
    ) -> Box<dyn LiposNode> {
        let folded = fold_states(el);
        let el = folded.as_ref();
        let popups: Vec<Element> = el
            .children
            .iter()
            .filter_map(|n| match n {
                Node::Element(c) if c.name.text == "PopupWindow" => Some(c.clone()),
                _ => None,
            })
            .collect();
        let name = el.name.text.as_str();

        // Custom component defined in this project?
        if let Some(comp) = self.components.get(name) {
            return self.build_custom_component(comp, el, &popups, env, slot_children);
        }

        let focus_handle = el
            .id
            .as_ref()
            .and_then(|id| env.focus_handles.borrow().get(&id.text).cloned());

        let (node, owns_padding, owns_background) = match name {
            "Column" | "Row" | "FlexRow" | "FlexColumn" | "Toolbar" => {
                self.build_flex_or_toolbar(name, el, env, slot_children)
            }
            "Text" | "Button" | "StandardButton" | "ToggleButton" | "Checkbox" | "Switch"
            | "TextEdit" | "Slider" | "RangeSlider" | "SpinBox" | "NumberInput" | "Rating"
            | "OtpInput" | "ProgressBar" | "Spinner" | "Skeleton" | "RadioGroup"
            | "SegmentedControl" | "Dropdown" | "ComboBox" | "DatePicker" | "Calendar"
            | "TimePicker" | "ColorPicker" => self.build_basic_widget(name, el, env, focus_handle),
            "Card" | "GroupBox" | "Collapsible" | "ScrollArea" | "SafeArea" | "Stack" | "Align"
            | "Splitter" | "TabWidget" | "Divider" | "Space" | "Icon" | "Badge" | "Tag"
            | "Avatar" | "Kbd" | "Alert" | "EmptyState" | "Markdown" | "Breadcrumb"
            | "Pagination" | "StatusBar" => {
                self.build_layout_and_display_widget(name, el, env, slot_children, focus_handle)
            }
            _ => self.build_advanced_widget(name, el, env, slot_children, focus_handle),
        };

        let decorated = apply_decoration(node, el, env, owns_padding || owns_background);
        self.attach_popups(decorated, &popups, env)
    }

    #[inline(never)]
    fn build_custom_component(
        &self,
        comp: &Component,
        el: &Element,
        popups: &[Element],
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
    ) -> Box<dyn LiposNode> {
        {
            let mut prop_bindings = HashMap::new();
            let mut comp_prop_names = HashSet::new();
            for p in &comp.properties {
                comp_prop_names.insert(p.name.text.as_str());
            }
            for b in &el.bindings {
                let is_comp_prop = comp_prop_names.contains(b.name.text.as_str());
                if is_comp_prop
                    || (!is_deco_only(&b.name.text) && !is_flex_child_only(&b.name.text))
                {
                    let binding = if b.two_way {
                        let parent_sig = resolve_target_signal(&b.value, env);
                        if let Some(parent_signal) = parent_sig {
                            PropBinding::TwoWay { parent_signal }
                        } else {
                            PropBinding::OneWay(Box::new(OneWayBinding {
                                initial: env.eval(&b.value),
                                parent_env: env.clone(),
                                expr: b.value.clone(),
                            }))
                        }
                    } else {
                        PropBinding::OneWay(Box::new(OneWayBinding {
                            initial: env.eval(&b.value),
                            parent_env: env.clone(),
                            expr: b.value.clone(),
                        }))
                    };
                    prop_bindings.insert(b.name.text.clone(), binding);
                }
            }
            let mut cbs: CallbackMap = HashMap::new();
            for h in &el.handlers {
                let env_c = env.clone();
                let h_owned = h.clone();
                cbs.insert(
                    h.name.text.clone(),
                    Rc::new(move |args| run_handler(&env_c, &h_owned, args)),
                );
            }
            let passed_children = self.build_nodes(&el.children, env, slot_children);
            let parent_expose = el.id.as_ref().map(|id| (env, id.text.as_str()));
            let node = self.instantiate(comp, prop_bindings, cbs, passed_children, parent_expose);
            let skip_pad_bg =
                comp_prop_names.contains("padding") || comp_prop_names.contains("background");
            let decorated = apply_decoration(node, el, env, skip_pad_bg);
            self.attach_popups(decorated, popups, env)
        }
    }

    #[inline(never)]
    fn build_flex_or_toolbar(
        &self,
        name: &str,
        el: &Element,
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
    ) -> (Box<dyn LiposNode>, bool, bool) {
        match name {
            "Column" | "Row" | "FlexRow" | "FlexColumn" => {
                let horizontal = matches!(name, "Row" | "FlexRow");
                let hug = matches!(name, "Column" | "Row");
                let flex_items = matches!(name, "FlexRow" | "FlexColumn");
                let mut fb = if horizontal {
                    FlexBox::row()
                } else {
                    FlexBox::column()
                };
                if hug {
                    fb = fb.hug();
                }
                let mut cfg = ForContainerCfg {
                    horizontal,
                    hug,
                    gap: 4.0,
                    align_items: None,
                    justify: None,
                    wrap: None,
                    align_content: None,
                    flex_items,
                };
                if let Some(b) = find_binding(el, "padding") {
                    fb = fb.padding(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "gap") {
                    let g = env.eval(&b.value).as_float();
                    fb = fb.gap(g);
                    cfg.gap = g;
                }
                if let Some(b) = find_binding(el, "width") {
                    fb = fb.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    fb = fb.height(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "align_items") {
                    let a = parse_align_items(&env.eval(&b.value).as_str());
                    fb = fb.align_items(a);
                    cfg.align_items = Some(a);
                }
                if let Some(b) = find_binding(el, "justify") {
                    let j = parse_justify(&env.eval(&b.value).as_str());
                    fb = fb.justify(j);
                    cfg.justify = Some(j);
                }
                if let Some(b) = find_binding(el, "align_content") {
                    let ac = parse_align_content(&env.eval(&b.value).as_str());
                    fb = fb.align_content(ac);
                    cfg.align_content = Some(ac);
                }
                if let Some(b) = find_binding(el, "wrap") {
                    let val = env.eval(&b.value);
                    let w = match val.as_str().as_str() {
                        "wrap" => Some(FlexWrap::Wrap),
                        "wrap_reverse" => Some(FlexWrap::WrapReverse),
                        _ if val.as_bool() => Some(FlexWrap::Wrap),
                        _ => None,
                    };
                    if let Some(mode) = w {
                        fb = fb.wrap(mode);
                        cfg.wrap = Some(mode);
                    }
                }
                if flex_items {
                    fb = self.add_flex_children_with_cfg(&el.children, env, slot_children, fb, cfg);
                } else {
                    let children =
                        self.build_nodes_with_for_cfg(&el.children, env, slot_children, cfg);
                    fb = fb.with_children(children);
                }
                (fb.into_node(), true, false)
            }
            "Toolbar" => {
                let mut w = Toolbar::new();
                let mut cfg = ForContainerCfg {
                    horizontal: true,
                    hug: true,
                    gap: 6.0,
                    flex_items: true,
                    ..ForContainerCfg::default()
                };
                if let Some(b) = find_binding(el, "padding") {
                    w = w.padding(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "gap") {
                    let g = env.eval(&b.value).as_float();
                    w = w.gap(g);
                    cfg.gap = g;
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                for child_node in &el.children {
                    match child_node {
                        Node::Element(child_el) => {
                            if child_el.name.text == "PopupWindow" {
                                continue;
                            }
                            let built = self.build_element(child_el, env, slot_children);
                            if has_flex_child_props(child_el) {
                                w = w.item(wrap_flex_item(built, child_el, env));
                            } else {
                                w = w.child(built);
                            }
                        }
                        Node::If(cond_node) => {
                            let flex_el = match cond_node.then.as_slice() {
                                [Node::Element(c)] if has_flex_child_props(c) => Some(c),
                                _ => None,
                            };
                            let built_nodes = self.build_nodes_with_for_cfg(
                                std::slice::from_ref(child_node),
                                env,
                                slot_children,
                                cfg,
                            );
                            for built in built_nodes {
                                if let Some(fel) = flex_el {
                                    w = w.item(wrap_flex_item(built, fel, env));
                                } else {
                                    w = w.child(built);
                                }
                            }
                        }
                        other => {
                            let built_nodes = self.build_nodes_with_for_cfg(
                                std::slice::from_ref(other),
                                env,
                                slot_children,
                                cfg,
                            );
                            w = w.with_children(built_nodes);
                        }
                    }
                }
                (w.into_node(), true, false)
            }
            _ => unreachable!(),
        }
    }

    #[inline(never)]
    fn build_basic_widget(
        &self,
        name: &str,
        el: &Element,
        env: &EvalEnv,
        focus_handle: Option<FocusHandle>,
    ) -> (Box<dyn LiposNode>, bool, bool) {
        match name {
            "Text" => {
                let text_sig = bind_str(el, "text", env);
                let mut w = Text::new(&text_sig);
                if let Some(b) = find_binding(el, "color") {
                    let c = env.derived(&b.value, PreviewValue::as_color);
                    w = w.color(&c);
                }
                if let Some(b) = find_binding(el, "font_size") {
                    w = w.font_size(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "font_weight") {
                    w = w.font_weight(parse_font_weight(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "font_italic") {
                    w = w.font_italic(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "font_family") {
                    let fam = env.eval(&b.value).as_str();
                    w = w.font_family(fam.as_str());
                }
                if let Some(b) = find_binding(el, "letter_spacing") {
                    w = w.letter_spacing(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "horizontal_alignment") {
                    w = w.horizontal_alignment(match env.eval(&b.value).as_str().as_str() {
                        "center" => HorizontalAlignment::Center,
                        "right" => HorizontalAlignment::Right,
                        _ => HorizontalAlignment::Left,
                    });
                }
                if let Some(b) = find_binding(el, "vertical_alignment") {
                    w = w.vertical_alignment(match env.eval(&b.value).as_str().as_str() {
                        "center" => VerticalAlignment::Center,
                        "bottom" => VerticalAlignment::Bottom,
                        _ => VerticalAlignment::Top,
                    });
                }
                if let Some(b) = find_binding(el, "wrap") {
                    if env.eval(&b.value).as_str() == "word_wrap" {
                        w = w.wrap(TextWrap::WordWrap);
                    }
                }
                if let Some(b) = find_binding(el, "overflow") {
                    if env.eval(&b.value).as_str() == "elide" {
                        w = w.overflow(TextOverflow::Elide);
                    }
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                (w.into_node(), false, false)
            }
            "Button" => {
                let text_sig = bind_str(el, "text", env);
                let mut w = Button::new(&text_sig);
                if let Some(b) = find_binding(el, "font_size") {
                    w = w.font_size(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "font_weight") {
                    w = w.font_weight(parse_font_weight(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "variant") {
                    w = w.variant(match env.eval(&b.value).as_str().as_str() {
                        "primary" => ButtonVariant::Primary,
                        "outline" => ButtonVariant::Outline,
                        "ghost" => ButtonVariant::Ghost,
                        "danger" => ButtonVariant::Danger,
                        _ => ButtonVariant::Default,
                    });
                }
                if let Some(b) = find_binding(el, "icon") {
                    if let Some(ic) = parse_line_icon(&env.eval(&b.value).as_str()) {
                        w = w.icon(ic);
                    }
                }
                if let Some(h) = find_handler(el, "clicked") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_clicked(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "StandardButton" => {
                let kind = find_binding(el, "kind")
                    .map(|b| parse_std_button(&env.eval(&b.value).as_str()))
                    .unwrap_or(StandardButtonKind::Ok);
                let mut w = StandardButton::new(kind);
                if let Some(h) = find_handler(el, "clicked") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_clicked(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "ToggleButton" => {
                let checked = bind_bool_prop(el, "checked", env);
                let label = bind_str(el, "label", env);
                let mut w = ToggleButton::new(&checked, &label);
                if let Some(b) = find_binding(el, "icon") {
                    if let Some(ic) = parse_line_icon(&env.eval(&b.value).as_str()) {
                        w = w.icon(ic);
                    }
                }
                if let Some(h) = find_handler(el, "toggled") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_toggled(move |on| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Bool(on)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Checkbox" => {
                let checked = bind_bool_prop(el, "checked", env);
                let mut w = Checkbox::new(&checked);
                if let Some(b) = find_binding(el, "label") {
                    let s = env.derived(&b.value, PreviewValue::as_str);
                    w = w.label(&s);
                }
                if let Some(b) = find_binding(el, "indeterminate") {
                    let ind = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.indeterminate(&ind);
                }
                if let Some(h) = find_handler(el, "toggled") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_toggled(move |on| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Bool(on)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Switch" => {
                let checked = bind_bool_prop(el, "checked", env);
                let mut w = Switch::new(&checked);
                if let Some(b) = find_binding(el, "label") {
                    let s = env.derived(&b.value, PreviewValue::as_str);
                    w = w.label(&s);
                }
                if let Some(h) = find_handler(el, "toggled") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_toggled(move |on| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Bool(on)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "TextEdit" => {
                let text = bind_str_prop(el, "text", env);
                let mut w = TextEdit::new(&text);
                if let Some(b) = find_binding(el, "placeholder") {
                    let p = env.derived(&b.value, PreviewValue::as_str);
                    w = w.placeholder(&p);
                }
                if let Some(b) = find_binding(el, "multiline") {
                    w = w.multiline(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "password") {
                    w = w.password(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "read_only") {
                    w = w.read_only(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "max_length") {
                    w = w.max_length(env.eval(&b.value).as_int().max(0) as usize);
                }
                if let Some(b) = find_binding(el, "input_type") {
                    w = w.input_type(parse_input_type(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "return_key") {
                    w = w.return_key(parse_return_key(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "font_size") {
                    w = w.font_size(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "font_family") {
                    let fam = env.eval(&b.value).as_str();
                    w = w.font_family(fam.as_str());
                }
                if let Some(b) = find_binding(el, "min_height") {
                    let v = env.derived(&b.value, PreviewValue::as_float);
                    w = w.min_height(&v);
                }
                if let Some(b) = find_binding(el, "max_height") {
                    let v = env.derived(&b.value, PreviewValue::as_float);
                    w = w.max_height(&v);
                }
                if let Some(b) = find_binding(el, "submit_on_enter") {
                    let v = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.submit_on_enter(&v);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "edited") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_edited(move |t| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Str(t.to_string())]);
                    });
                }
                if let Some(h) = find_handler(el, "submitted") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_submitted(move |t| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Str(t.to_string())]);
                    });
                }
                if let Some(h) = find_handler(el, "focus") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_focus(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(h) = find_handler(el, "blur") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_blur(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(h) = find_handler(el, "key_down") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_key_down(move |ev| {
                        run_handler(&env_c, &h_c, &[key_event_to_value(ev)]).as_bool()
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Slider" => {
                let val = bind_float_prop(el, "value", env);
                let mut w = Slider::new(&val);
                if let Some(b) = find_binding(el, "minimum") {
                    w = w.minimum(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "maximum") {
                    w = w.maximum(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "step") {
                    w = w.step(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "vertical") {
                    if env.eval(&b.value).as_bool() {
                        w = w.vertical();
                    }
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |v| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Float(v)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "RangeSlider" => {
                let low = bind_float_prop_default(el, "low", env, 0.0);
                let high = bind_float_prop_default(el, "high", env, 1.0);
                let mut w = RangeSlider::new(&low, &high);
                if let Some(b) = find_binding(el, "minimum") {
                    w = w.minimum(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "maximum") {
                    w = w.maximum(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "step") {
                    w = w.step(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |lo, hi| {
                        run_handler(
                            &env_c,
                            &h_c,
                            &[PreviewValue::Float(lo), PreviewValue::Float(hi)],
                        );
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "SpinBox" => {
                let val = bind_int_prop(el, "value", env);
                let mut w = SpinBox::new(&val);
                if let Some(b) = find_binding(el, "minimum") {
                    w = w.minimum(env.eval(&b.value).as_int());
                }
                if let Some(b) = find_binding(el, "maximum") {
                    w = w.maximum(env.eval(&b.value).as_int());
                }
                if let Some(b) = find_binding(el, "step") {
                    w = w.step(env.eval(&b.value).as_int());
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |v| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(v)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "NumberInput" => {
                let val = bind_float_prop(el, "value", env);
                let mut w = NumberInput::new(&val);
                if let Some(b) = find_binding(el, "minimum") {
                    w = w.minimum(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "maximum") {
                    w = w.maximum(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "step") {
                    w = w.step(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "decimals") {
                    w = w.decimals(env.eval(&b.value).as_int().max(0) as usize);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |v| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Float(v)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Rating" => {
                let val = bind_int_prop(el, "value", env);
                let mut w = Rating::new(&val);
                if let Some(b) = find_binding(el, "maximum") {
                    w = w.maximum(env.eval(&b.value).as_int().max(1));
                }
                if let Some(b) = find_binding(el, "read_only") {
                    w = w.read_only(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "size") {
                    w = w.size(env.eval(&b.value).as_float());
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |v| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(v)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "OtpInput" => {
                let text = bind_str_prop(el, "text", env);
                let mut w = OtpInput::new(&text);
                if let Some(b) = find_binding(el, "length") {
                    w = w.length(env.eval(&b.value).as_int().max(1) as usize);
                }
                if let Some(b) = find_binding(el, "password") {
                    w = w.password(env.eval(&b.value).as_bool());
                }
                if let Some(h) = find_handler(el, "edited") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_edited(move |t| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Str(t.to_string())]);
                    });
                }
                if let Some(h) = find_handler(el, "completed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_completed(move |t| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Str(t.to_string())]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "ProgressBar" => {
                let val = find_binding(el, "value")
                    .map(|b| env.derived(&b.value, PreviewValue::as_float))
                    .unwrap_or_else(|| Signal::new(0.0));
                let mut w = ProgressBar::new(&val);
                if let Some(b) = find_binding(el, "color") {
                    w = w.color(env.eval(&b.value).as_color());
                }
                if let Some(b) = find_binding(el, "track") {
                    w = w.track(env.eval(&b.value).as_color());
                }
                if let Some(b) = find_binding(el, "vertical") {
                    if env.eval(&b.value).as_bool() {
                        w = w.vertical();
                    }
                }
                if let Some(b) = find_binding(el, "show_label") {
                    if env.eval(&b.value).as_bool() {
                        w = w.show_label();
                    }
                }
                (w.into_node(), false, false)
            }
            "Spinner" => {
                let mut w = Spinner::new();
                if let Some(b) = find_binding(el, "progress") {
                    let p = env.derived(&b.value, PreviewValue::as_float);
                    w = w.progress(&p);
                }
                (w.into_node(), false, false)
            }
            "Skeleton" => {
                let mut w = Skeleton::new();
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "circle") {
                    if env.eval(&b.value).as_bool() {
                        w = w.circle();
                    }
                }
                if let Some(b) = find_binding(el, "animated") {
                    w = w.animated(env.eval(&b.value).as_bool());
                }
                (w.into_node(), false, false)
            }
            "RadioGroup" => {
                let selected = bind_int_prop_default(el, "selected", env, -1);
                let options = find_binding(el, "options")
                    .map(|b| env.derived(&b.value, PreviewValue::as_str_list))
                    .unwrap_or_else(|| Signal::new(Vec::new()));
                let mut w = RadioGroup::new(&selected, &options);
                if let Some(b) = find_binding(el, "horizontal") {
                    if env.eval(&b.value).as_bool() {
                        w = w.horizontal();
                    }
                }
                if let Some(h) = find_handler(el, "selected") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_selected(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "SegmentedControl" => {
                let selected = bind_int_prop_default(el, "selected", env, 0);
                let options = find_binding(el, "options")
                    .map(|b| env.derived(&b.value, PreviewValue::as_str_list))
                    .unwrap_or_else(|| Signal::new(Vec::new()));
                let mut w = SegmentedControl::new(&selected, &options);
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Dropdown" => {
                let selected = bind_str_prop(el, "selected", env);
                let items = find_binding(el, "items")
                    .map(|b| env.derived(&b.value, PreviewValue::as_str_list))
                    .unwrap_or_else(|| Signal::new(Vec::new()));
                let mut w = Dropdown::new(&selected, &items);
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "selected") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_selected(move |s| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Str(s.to_string())]);
                    });
                }
                (w.into_node(), false, false)
            }
            "ComboBox" => {
                let selected = bind_str_prop(el, "selected", env);
                let items = find_binding(el, "items")
                    .map(|b| env.derived(&b.value, PreviewValue::as_str_list))
                    .unwrap_or_else(|| Signal::new(Vec::new()));
                let mut w = ComboBox::new(&selected, &items);
                if let Some(b) = find_binding(el, "allow_custom") {
                    if env.eval(&b.value).as_bool() {
                        w = w.allow_custom();
                    }
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "selected") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_selected(move |s| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Str(s.to_string())]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "DatePicker" => {
                let val = bind_date_prop(el, "value", env);
                let mut w = DatePicker::new(&val);
                if let Some(b) = find_binding(el, "today") {
                    w = w.today(env.eval(&b.value).as_date());
                }
                if let Some(b) = find_binding(el, "labels") {
                    w = w.labels(parse_date_labels(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "minimum") {
                    w = w.minimum(env.eval(&b.value).as_date());
                }
                if let Some(b) = find_binding(el, "maximum") {
                    w = w.maximum(env.eval(&b.value).as_date());
                }
                if let Some(h) = find_handler(el, "accepted") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_accepted(move |d| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Date(d)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Calendar" => {
                let val = bind_date_prop(el, "value", env);
                let mut w = Calendar::new(&val);
                if let Some(b) = find_binding(el, "today") {
                    w = w.today(env.eval(&b.value).as_date());
                }
                if let Some(b) = find_binding(el, "labels") {
                    w = w.labels(parse_date_labels(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "minimum") {
                    w = w.minimum(env.eval(&b.value).as_date());
                }
                if let Some(b) = find_binding(el, "maximum") {
                    w = w.maximum(env.eval(&b.value).as_date());
                }
                if let Some(h) = find_handler(el, "selected") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_selected(move |d| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Date(d)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "TimePicker" => {
                let val = bind_time_prop(el, "value", env);
                let mut w = TimePicker::new(&val);
                if let Some(b) = find_binding(el, "twelve_hour") {
                    if env.eval(&b.value).as_bool() {
                        w = w.twelve_hour();
                    }
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "ColorPicker" => {
                let val = bind_color_prop(el, "value", env);
                let mut w = ColorPicker::new(&val);
                if let Some(b) = find_binding(el, "show_hex") {
                    w = w.show_hex(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "show_alpha") {
                    w = w.show_alpha(env.eval(&b.value).as_bool());
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |c| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Color(c)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            _ => unreachable!(),
        }
    }

    #[inline(never)]
    fn build_layout_and_display_widget(
        &self,
        name: &str,
        el: &Element,
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
        focus_handle: Option<FocusHandle>,
    ) -> (Box<dyn LiposNode>, bool, bool) {
        match name {
            "Card" => {
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                let mut w = Card::new(child);
                if let Some(b) = find_binding(el, "padding") {
                    w = w.padding(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "background") {
                    let bg = env.derived(&b.value, PreviewValue::as_paint);
                    w = w.background(&bg);
                }
                if let Some(b) = find_binding(el, "border") {
                    let br = env.derived(&b.value, PreviewValue::as_color);
                    w = w.border(&br);
                }
                (w.into_node(), true, true)
            }
            "GroupBox" => {
                let title = bind_str(el, "title", env);
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                (GroupBox::new(&title, child).into_node(), false, false)
            }
            "Collapsible" => {
                let title = bind_str(el, "title", env);
                let open = bind_bool_prop(el, "open", env);
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                let mut w = Collapsible::new(&title, child).open(&open);
                if let Some(h) = find_handler(el, "toggled") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_toggled(move |on| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Bool(on)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "ScrollArea" => {
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                let mut w = ScrollArea::new(child);
                if let Some(b) = find_binding(el, "horizontal") {
                    if env.eval(&b.value).as_bool() {
                        w = w.horizontal();
                    }
                }
                (w.into_node(), false, false)
            }
            "SafeArea" => {
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                let mut w = SafeArea::new(child);
                if let Some(b) = find_binding(el, "edges") {
                    w = w.edges(parse_safe_edges(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "avoid_keyboard") {
                    w = w.avoid_keyboard(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "padding") {
                    w = w.padding(env.eval(&b.value).as_float());
                }
                (w.into_node(), true, false)
            }
            "Stack" => {
                let mut w = Stack::new();
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                for c in self.build_nodes(&el.children, env, slot_children) {
                    w = w.child(c);
                }
                (w.into_node(), false, false)
            }
            "Align" => {
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                let mut w = Align::new(child);
                if let Some(b) = find_binding(el, "horizontal") {
                    w = w.horizontal(parse_align_items(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "vertical") {
                    w = w.vertical(parse_align_items(&env.eval(&b.value).as_str()));
                }
                (w.into_node(), false, false)
            }
            "Splitter" => {
                let mut children = self.build_nodes(&el.children, env, slot_children);
                let first = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let second = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let mut w = Splitter::new(first, second);
                if find_binding(el, "ratio").is_some() || el.id.is_some() {
                    let ratio = bind_float_prop_default(el, "ratio", env, 0.5);
                    w = w.ratio(&ratio);
                }
                if let Some(b) = find_binding(el, "vertical") {
                    if env.eval(&b.value).as_bool() {
                        w = w.vertical();
                    }
                }
                (w.into_node(), false, false)
            }
            "TabWidget" => {
                let current = bind_int_prop_default(el, "current", env, 0);
                let mut w = TabWidget::new(&current);
                for node in &el.children {
                    if let Node::Element(tab) = node {
                        if tab.name.text == "Tab" {
                            let title = bind_str(tab, "title", env);
                            let body =
                                wrap_nodes(self.build_nodes(&tab.children, env, slot_children));
                            w = w.tab(&title, body);
                        }
                    }
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Divider" => {
                let mut w = Divider::horizontal();
                if let Some(b) = find_binding(el, "vertical") {
                    if env.eval(&b.value).as_bool() {
                        w = Divider::vertical();
                    }
                }
                if let Some(b) = find_binding(el, "color") {
                    w = w.color(env.eval(&b.value).as_color());
                }
                (w.into_node(), false, false)
            }
            "Space" => {
                let w_px = find_binding(el, "width")
                    .map(|b| env.eval(&b.value).as_float())
                    .unwrap_or(0.0);
                let h_px = find_binding(el, "height")
                    .map(|b| env.eval(&b.value).as_float())
                    .unwrap_or(0.0);
                (Space::new(w_px, h_px).into_node(), false, false)
            }
            "Icon" => {
                let icon = find_binding(el, "icon")
                    .and_then(|b| parse_line_icon(&env.eval(&b.value).as_str()))
                    .unwrap_or(LineIcon::Blocks);
                let mut w = Icon::new(icon);
                if let Some(b) = find_binding(el, "size") {
                    w = w.size(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "color") {
                    let c = env.derived(&b.value, PreviewValue::as_color);
                    w = w.color(&c);
                }
                (w.into_node(), false, false)
            }
            "Badge" => {
                let text = bind_str(el, "text", env);
                let mut w = Badge::new(&text);
                if let Some(b) = find_binding(el, "kind") {
                    w = w.kind(parse_badge_kind(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "dot") {
                    if env.eval(&b.value).as_bool() {
                        w = w.dot();
                    }
                }
                (w.into_node(), false, false)
            }
            "Tag" => {
                let text = bind_str(el, "text", env);
                let mut w = Tag::new(&text);
                if let Some(b) = find_binding(el, "kind") {
                    w = w.kind(parse_badge_kind(&env.eval(&b.value).as_str()));
                }
                if let Some(b) = find_binding(el, "selected") {
                    let sel = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.selected(&sel);
                }
                if let Some(b) = find_binding(el, "closable") {
                    if env.eval(&b.value).as_bool() {
                        w = w.closable();
                    }
                }
                if let Some(h) = find_handler(el, "clicked") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_clicked(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(h) = find_handler(el, "closed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_closed(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Avatar" => {
                let name_sig = bind_str(el, "name", env);
                let mut w = Avatar::new(&name_sig);
                if let Some(b) = find_binding(el, "size") {
                    w = w.size(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "status") {
                    w = w.status(match env.eval(&b.value).as_str().as_str() {
                        "online" => AvatarStatus::Online,
                        "busy" => AvatarStatus::Busy,
                        "away" => AvatarStatus::Away,
                        "offline" => AvatarStatus::Offline,
                        _ => AvatarStatus::None,
                    });
                }
                if let Some(b) = find_binding(el, "color") {
                    w = w.color(env.eval(&b.value).as_color());
                }
                (w.into_node(), false, false)
            }
            "Kbd" => {
                let keys = bind_str(el, "keys", env);
                (Kbd::new(&keys).into_node(), false, false)
            }
            "Alert" => {
                let msg = bind_str(el, "message", env);
                let mut w = Alert::new(&msg);
                if let Some(b) = find_binding(el, "title") {
                    let t = env.derived(&b.value, PreviewValue::as_str);
                    w = w.title(&t);
                }
                if let Some(b) = find_binding(el, "kind") {
                    w = w.kind(match env.eval(&b.value).as_str().as_str() {
                        "success" => AlertKind::Success,
                        "warning" => AlertKind::Warning,
                        "error" => AlertKind::Error,
                        _ => AlertKind::Info,
                    });
                }
                if let Some(b) = find_binding(el, "closable") {
                    if env.eval(&b.value).as_bool() {
                        w = w.closable();
                    }
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "dismissed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_dismissed(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                (w.into_node(), false, false)
            }
            "EmptyState" => {
                let title = bind_str(el, "title", env);
                let mut w = EmptyState::new(&title);
                if let Some(b) = find_binding(el, "description") {
                    let d = env.derived(&b.value, PreviewValue::as_str);
                    w = w.description(&d);
                }
                if let Some(b) = find_binding(el, "icon") {
                    if let Some(ic) = parse_line_icon(&env.eval(&b.value).as_str()) {
                        w = w.icon(ic);
                    }
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                for c in self.build_nodes(&el.children, env, slot_children) {
                    w = w.child(c);
                }
                (w.into_node(), false, false)
            }
            "Markdown" => {
                let text = bind_str(el, "text", env);
                let mut w = Markdown::new(&text);
                if let Some(b) = find_binding(el, "font_scale") {
                    let scale = env.derived(&b.value, PreviewValue::as_float);
                    w = w.font_scale(&scale);
                }
                if let Some(h) = find_handler(el, "link") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_link(move |url| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Str(url.to_string())]);
                    });
                }
                (w.into_node(), false, false)
            }
            "Breadcrumb" => {
                let items = find_binding(el, "items")
                    .map(|b| env.derived(&b.value, PreviewValue::as_str_list))
                    .unwrap_or_else(|| Signal::new(Vec::new()));
                let mut w = Breadcrumb::new(&items);
                if let Some(b) = find_binding(el, "separator") {
                    w = w.separator(env.eval(&b.value).as_str());
                }
                if let Some(h) = find_handler(el, "activated") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_activated(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Pagination" => {
                let page = bind_int_prop_default(el, "page", env, 1);
                let total = find_binding(el, "total_pages")
                    .map(|b| env.derived(&b.value, PreviewValue::as_int))
                    .unwrap_or_else(|| Signal::new(1));
                let mut w = Pagination::new(&page, &total);
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |p| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(p)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "StatusBar" => {
                let mut w = StatusBar::new();
                if let Some(b) = find_binding(el, "left") {
                    let s = env.derived(&b.value, PreviewValue::as_str);
                    w = w.left(&s);
                }
                if let Some(b) = find_binding(el, "center") {
                    let s = env.derived(&b.value, PreviewValue::as_str);
                    w = w.center(&s);
                }
                if let Some(b) = find_binding(el, "right") {
                    let s = env.derived(&b.value, PreviewValue::as_str);
                    w = w.right(&s);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                (w.into_node(), false, false)
            }
            _ => unreachable!(),
        }
    }

    #[inline(never)]
    fn build_advanced_widget(
        &self,
        name: &str,
        el: &Element,
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
        focus_handle: Option<FocusHandle>,
    ) -> (Box<dyn LiposNode>, bool, bool) {
        match name {
            "ListView" => {
                let sel_opt = if find_binding(el, "selected").is_some() || el.id.is_some() {
                    Some(bind_index_prop(el, "selected", env))
                } else {
                    None
                };
                let sel_handler = find_handler(el, "selected").map(|h| (env.clone(), h.clone()));
                let non_popup_children: Vec<&Node> = el
                    .children
                    .iter()
                    .filter(|n| !matches!(n, Node::Element(c) if c.name.text == "PopupWindow"))
                    .collect();
                if let [Node::For(loop_node)] = non_popup_children.as_slice() {
                    let row_h = find_binding(el, "item_height")
                        .map(|b| env.eval(&b.value).as_float().max(0.0))
                        .unwrap_or(0.0);
                    let data = BuilderData::from_builder(self, Rc::clone(&env.types));
                    let mut w = build_list_view_rows(loop_node, row_h, data, env);
                    if let Some(s) = sel_opt {
                        w = w.selected(s);
                    }
                    if let Some(b) = find_binding(el, "width") {
                        w = w.width(eval_length(b, env));
                    }
                    if let Some(b) = find_binding(el, "height") {
                        w = w.height(eval_length(b, env));
                    }
                    if let Some((env_c, h_c)) = sel_handler {
                        w = w.on_selected(move |idx| {
                            run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                        });
                    }
                    (w.into_node(), false, false)
                } else {
                    let items = find_binding(el, "items")
                        .map(|b| env.derived(&b.value, PreviewValue::as_str_list))
                        .unwrap_or_else(|| Signal::new(Vec::new()));
                    let mut w = ListView::new(&items);
                    if let Some(b) = find_binding(el, "item_height") {
                        w = w.item_height(env.eval(&b.value).as_float().max(1.0));
                    }
                    if let Some(s) = sel_opt {
                        w = w.selected(s);
                    }
                    if let Some(b) = find_binding(el, "width") {
                        w = w.width(eval_length(b, env));
                    }
                    if let Some(b) = find_binding(el, "height") {
                        w = w.height(eval_length(b, env));
                    }
                    if let Some((env_c, h_c)) = sel_handler {
                        w = w.on_selected(move |idx| {
                            run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                        });
                    }
                    (w.into_node(), false, false)
                }
            }
            "TableView" => {
                let rows_sig = find_binding(el, "rows")
                    .map(|b| {
                        env.derived(&b.value, |v| match v {
                            PreviewValue::List(xs) => xs.clone(),
                            _ => Vec::new(),
                        })
                    })
                    .unwrap_or_else(|| Signal::new(Vec::new()));
                let model_sig = Signal::new(ModelRc::from(rows_sig.get().clone()));
                {
                    let rows_c = rows_sig.clone();
                    let model_c = model_sig.clone();
                    env.handles.borrow_mut().push(rows_sig.subscribe(move || {
                        model_c.set(ModelRc::from(rows_c.get().clone()));
                    }));
                }
                let mut w = TableView::new(&model_sig);
                for child in &el.children {
                    if let Node::Element(col) = child {
                        if col.name.text == "TableColumn" {
                            let title = find_binding(col, "title")
                                .map(|b| env.eval(&b.value).as_str())
                                .unwrap_or_default();
                            let field_name = find_binding(col, "field")
                                .map(|b| match &b.value.kind {
                                    ExprKind::Name(n) => n.clone(),
                                    _ => env.eval(&b.value).as_str(),
                                })
                                .unwrap_or_default();
                            let mut tc = TableColumn::new(title, move |row: &PreviewValue| {
                                access_field(row, &field_name).as_str()
                            });
                            if let Some(b) = find_binding(col, "width") {
                                tc = tc.width(env.eval(&b.value).as_float());
                            }
                            w = w.column(tc);
                        }
                    }
                }
                if find_binding(el, "current_row").is_some() || el.id.is_some() {
                    let cr = bind_int_prop_default(el, "current_row", env, -1);
                    w = w.current_row(&cr);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "sort_requested") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_sort_requested(move |col, asc| {
                        run_handler(
                            &env_c,
                            &h_c,
                            &[PreviewValue::Int(col), PreviewValue::Bool(asc)],
                        );
                    });
                }
                if let Some(h) = find_handler(el, "row_activated") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_row_activated(move |row| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(row)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Accordion" => {
                let current = bind_int_prop_default(el, "current", env, -1);
                let mut w = Accordion::new(&current);
                if let Some(b) = find_binding(el, "multiple") {
                    if env.eval(&b.value).as_bool() {
                        w = w.multiple();
                    }
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                for child in &el.children {
                    if let Node::Element(item) = child {
                        if item.name.text == "AccordionItem" {
                            let title = bind_str(item, "title", env);
                            let body =
                                wrap_nodes(self.build_nodes(&item.children, env, slot_children));
                            w = w.section(&title, body);
                        }
                    }
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "TreeView" => {
                let mut w = TreeView::new();
                if find_binding(el, "selected").is_some() || el.id.is_some() {
                    let sel = bind_int_prop_default(el, "selected", env, -1);
                    w = w.selected(&sel);
                }
                if let Some(b) = find_binding(el, "item_height") {
                    w = w.item_height(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                for child in &el.children {
                    if let Node::Element(item) = child {
                        if item.name.text == "TreeItem" {
                            w = w.item(build_tree_node(item, env));
                        }
                    }
                }
                if let Some(h) = find_handler(el, "selected") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_selected(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(h) = find_handler(el, "activated") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_activated(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Sidebar" => {
                let selected = bind_int_prop_default(el, "selected", env, 0);
                let mut w = Sidebar::new(&selected);
                if find_binding(el, "collapsed").is_some() || el.id.is_some() {
                    let collapsed = bind_bool_prop(el, "collapsed", env);
                    w = w.collapsed(&collapsed);
                }
                if let Some(b) = find_binding(el, "title") {
                    let title = env.derived(&b.value, PreviewValue::as_str);
                    w = w.title(&title);
                }
                if let Some(b) = find_binding(el, "expanded_width") {
                    w = w.expanded_width(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "collapsed_width") {
                    w = w.collapsed_width(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                for child in &el.children {
                    if let Node::Element(item) = child {
                        if item.name.text == "SidebarItem" {
                            let label = find_binding(item, "label")
                                .map(|b| env.eval(&b.value).as_str())
                                .unwrap_or_default();
                            let mut si = SidebarItem::new(label);
                            if let Some(b) = find_binding(item, "icon") {
                                if let Some(ic) = parse_line_icon(&env.eval(&b.value).as_str()) {
                                    si = si.icon(ic);
                                }
                            }
                            if let Some(b) = find_binding(item, "badge") {
                                let badge = env.derived(&b.value, PreviewValue::as_str);
                                si = si.badge(&badge);
                            }
                            w = w.item(si);
                        }
                    }
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(h) = find_handler(el, "toggled") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_toggled(move |collapsed| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Bool(collapsed)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "DescriptionList" => {
                let mut w = DescriptionList::new();
                if let Some(b) = find_binding(el, "label_width") {
                    w = w.label_width(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "striped") {
                    if env.eval(&b.value).as_bool() {
                        w = w.striped();
                    }
                }
                if let Some(b) = find_binding(el, "bordered") {
                    if env.eval(&b.value).as_bool() {
                        w = w.bordered();
                    }
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                for child in &el.children {
                    if let Node::Element(item) = child {
                        if item.name.text == "DescriptionItem" {
                            let label = bind_str(item, "label", env);
                            let content =
                                wrap_nodes(self.build_nodes(&item.children, env, slot_children));
                            w = w.row(&label, content);
                        }
                    }
                }
                (w.into_node(), false, false)
            }
            "Carousel" => {
                let current = bind_int_prop_default(el, "current", env, 0);
                let mut w = Carousel::new(&current);
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "show_arrows") {
                    w = w.show_arrows(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "show_dots") {
                    w = w.show_dots(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "loop_around") {
                    if env.eval(&b.value).as_bool() {
                        w = w.loop_around();
                    }
                }
                for slide in self.build_nodes(&el.children, env, slot_children) {
                    w = w.child(slide);
                }
                if let Some(h) = find_handler(el, "changed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_changed(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Drawer" => {
                let mut children = self.build_nodes(&el.children, env, slot_children);
                let body = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let panel = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let open = bind_bool_prop(el, "open", env);
                let mut w = Drawer::new(body, panel).open(&open);
                if let Some(b) = find_binding(el, "side") {
                    w = w.side(match env.eval(&b.value).as_str().as_str() {
                        "left" => DrawerSide::Left,
                        "bottom" => DrawerSide::Bottom,
                        "top" => DrawerSide::Top,
                        _ => DrawerSide::Right,
                    });
                }
                if let Some(b) = find_binding(el, "size") {
                    w = w.size(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "title") {
                    let title = env.derived(&b.value, PreviewValue::as_str);
                    w = w.title(&title);
                }
                if let Some(b) = find_binding(el, "chromeless") {
                    let chromeless = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.chromeless(&chromeless);
                }
                if let Some(h) = find_handler(el, "closed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_closed(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                (w.into_node(), false, false)
            }
            "Modal" => {
                let mut children = self.build_nodes(&el.children, env, slot_children);
                let under = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let dialog = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let open = bind_bool_prop(el, "open", env);
                let mut w = Modal::new(under, dialog).open(&open);
                if let Some(b) = find_binding(el, "dismissible") {
                    let v = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.dismissible(&v);
                }
                if let Some(b) = find_binding(el, "close_on_backdrop") {
                    let v = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.close_on_backdrop(&v);
                }
                if let Some(b) = find_binding(el, "dialog_width") {
                    w = w.dialog_width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "dialog_height") {
                    w = w.dialog_height(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "max_width") {
                    w = w.max_width(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "max_height") {
                    w = w.max_height(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "top_offset") {
                    let v = env.derived(&b.value, PreviewValue::as_float);
                    w = w.top_offset(&v);
                }
                if let Some(h) = find_handler(el, "closed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_closed(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(h) = find_handler(el, "close_requested") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_close_requested(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                (w.into_node(), false, false)
            }
            "ResponsiveBox" => {
                let mut children = self.build_nodes(&el.children, env, slot_children);
                let narrow = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let wide = if children.is_empty() {
                    Space::new(0.0, 0.0).into_node()
                } else {
                    children.remove(0)
                };
                let mut w = ResponsiveBox::new(narrow, wide);
                if let Some(b) = find_binding(el, "breakpoint") {
                    let v = env.derived(&b.value, PreviewValue::as_float);
                    w = w.breakpoint(&v);
                }
                (w.into_node(), false, false)
            }
            "HoverCard" => {
                let non_popup: Vec<&Node> = el
                    .children
                    .iter()
                    .filter(|n| !matches!(n, Node::Element(c) if c.name.text == "PopupWindow"))
                    .collect();
                let trigger = non_popup
                    .first()
                    .map(|n| {
                        wrap_nodes(self.build_nodes(std::slice::from_ref(*n), env, slot_children))
                    })
                    .unwrap_or_else(|| Space::new(0.0, 0.0).into_node());
                let card_node = non_popup.get(1).copied().cloned();
                let data = BuilderData::from_builder(self, Rc::clone(&env.types));
                let env_c = env.clone();
                let mut w = HoverCard::new(trigger, move || {
                    if let Some(node) = &card_node {
                        let sub_env = env_c.with_fresh_handles();
                        let builder = data.as_builder();
                        let mut no_slot = None;
                        let content = wrap_nodes(builder.build_nodes(
                            std::slice::from_ref(node),
                            &sub_env,
                            &mut no_slot,
                        ));
                        KeepHandlesNode::wrap(content, sub_env.handles)
                    } else {
                        Space::new(0.0, 0.0).into_node()
                    }
                });
                if let Some(b) = find_binding(el, "delay_ms") {
                    w = w.delay_ms(env.eval(&b.value).as_int());
                }
                if let Some(b) = find_binding(el, "close_delay_ms") {
                    w = w.close_delay_ms(env.eval(&b.value).as_int());
                }
                (w.into_node(), false, false)
            }
            "CommandPalette" => {
                let items = find_binding(el, "items")
                    .map(|b| env.derived(&b.value, PreviewValue::as_str_list))
                    .unwrap_or_else(|| Signal::new(Vec::new()));
                let mut w = CommandPalette::new(&items);
                if find_binding(el, "query").is_some() || el.id.is_some() {
                    let q = bind_str_prop(el, "query", env);
                    w = w.query(&q);
                }
                if let Some(b) = find_binding(el, "placeholder") {
                    let p = env.derived(&b.value, PreviewValue::as_str);
                    w = w.placeholder(&p);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                if let Some(h) = find_handler(el, "activated") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_activated(move |idx| {
                        run_handler(&env_c, &h_c, &[PreviewValue::Int(idx)]);
                    });
                }
                if let Some(h) = find_handler(el, "dismissed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_dismissed(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "MenuBar" => {
                let menus: Vec<Menu> = el
                    .children
                    .iter()
                    .filter_map(|n| match n {
                        Node::Element(m) if m.name.text == "Menu" => Some(build_menu(m, env)),
                        _ => None,
                    })
                    .collect();
                (MenuBar::new(menus).into_node(), false, false)
            }
            "ContextMenuArea" => {
                let mut menu = None;
                let mut rest = Vec::new();
                for child in &el.children {
                    match child {
                        Node::Element(m) if m.name.text == "Menu" => {
                            if menu.is_none() {
                                menu = Some(build_menu(m, env));
                            }
                        }
                        Node::Element(p) if p.name.text == "PopupWindow" => {}
                        other => rest.push(other.clone()),
                    }
                }
                let area = wrap_nodes(self.build_nodes(&rest, env, slot_children));
                let menu = menu.unwrap_or_else(|| Menu::new(""));
                (ContextMenuArea::new(area, menu).into_node(), false, false)
            }
            "Menu" | "MenuItem" | "MenuSeparator" => {
                (Space::new(0.0, 0.0).into_node(), false, false)
            }
            "Image" => {
                let bmp = find_binding(el, "source")
                    .and_then(|b| self.load_asset_bytes(&b.value, env))
                    .and_then(|bytes| Bitmap::decode(&bytes).ok());
                let mut w = Image::new(bmp);
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(env.eval(&b.value).as_float().max(0.0));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(env.eval(&b.value).as_float().max(0.0));
                }
                if let Some(b) = find_binding(el, "fit") {
                    w = w.fit(match env.eval(&b.value).as_str().as_str() {
                        "contain" => Fit::Contain,
                        "cover" => Fit::Cover,
                        "none" => Fit::None,
                        _ => Fit::Fill,
                    });
                }
                (w.into_node(), false, false)
            }
            "Svg" => {
                let bytes = find_binding(el, "source")
                    .and_then(|b| self.load_asset_bytes(&b.value, env))
                    .unwrap_or_default();
                let mut w = Svg::new(bytes);
                if let Some(b) = find_binding(el, "colorize") {
                    let tint = env.derived(&b.value, PreviewValue::as_color);
                    w = w.colorize(&tint);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(env.eval(&b.value).as_float().max(0.0));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(env.eval(&b.value).as_float().max(0.0));
                }
                (w.into_node(), false, false)
            }
            "PieChart" => {
                let mut w = PieChart::new();
                for node in &el.children {
                    if let Node::Element(slice) = node {
                        if slice.name.text == "PieSlice" {
                            let label = bind_str(slice, "label", env);
                            let value = find_binding(slice, "value")
                                .map(|b| env.derived(&b.value, PreviewValue::as_float))
                                .unwrap_or_else(|| Signal::new(1.0));
                            let mut s = PieSlice::new(&label, &value);
                            if let Some(cb) = find_binding(slice, "color") {
                                s = s.color(env.eval(&cb.value).as_color());
                            }
                            w = w.slice(s);
                        }
                    }
                }
                if let Some(b) = find_binding(el, "hole_ratio") {
                    w = w.hole_ratio(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "show_legend") {
                    w = w.show_legend(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                (w.into_node(), false, false)
            }
            "Sparkline" => {
                let data = find_binding(el, "data")
                    .map(|b| env.derived(&b.value, PreviewValue::as_float_list))
                    .unwrap_or_else(|| Signal::new(vec![1.0, 2.5, 1.8, 3.2, 2.9, 4.0]));
                let mut w = Sparkline::new(&data);
                if let Some(b) = find_binding(el, "color") {
                    w = w.color(env.eval(&b.value).as_color());
                }
                if let Some(b) = find_binding(el, "fill_area") {
                    w = w.fill_area(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                (w.into_node(), false, false)
            }
            "DiffView" => {
                let diff = bind_str(el, "diff", env);
                let mut w = DiffView::new(&diff);
                if let Some(b) = find_binding(el, "show_line_numbers") {
                    w = w.show_line_numbers(env.eval(&b.value).as_bool());
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                (w.into_node(), false, false)
            }
            "CodeView" => {
                let text = bind_str(el, "text", env);
                let mut w = CodeView::new(&text);
                if let Some(b) = find_binding(el, "language") {
                    let lang = env.derived(&b.value, PreviewValue::as_str);
                    w = w.language(&lang);
                }
                if let Some(b) = find_binding(el, "line_numbers") {
                    let v = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.line_numbers(&v);
                }
                if let Some(b) = find_binding(el, "start_line") {
                    let v = env.derived(&b.value, |val| val.as_int().max(0) as usize);
                    w = w.start_line(&v);
                }
                if let Some(b) = find_binding(el, "font_size") {
                    let v = env.derived(&b.value, PreviewValue::as_float);
                    w = w.font_size(&v);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                if let Some(b) = find_binding(el, "height") {
                    w = w.height(eval_length(b, env));
                }
                (w.into_node(), false, false)
            }
            "QrCode" => {
                let data = bind_str(el, "data", env);
                let mut w = QrCode::new(&data);
                if let Some(b) = find_binding(el, "cell_size") {
                    w = w.cell_size(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "error_correction") {
                    w = w.error_correction(match env.eval(&b.value).as_str().as_str() {
                        "low" => QrErrorCorrection::Low,
                        "quartile" => QrErrorCorrection::Quartile,
                        "high" => QrErrorCorrection::High,
                        _ => QrErrorCorrection::Medium,
                    });
                }
                (w.into_node(), false, false)
            }
            "TouchArea" => {
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                let mut w = TouchArea::new(child);
                if find_binding(el, "has_hover").is_some() || el.id.is_some() {
                    let hovered = bind_bool_prop(el, "has_hover", env);
                    w = w.has_hover(hovered);
                }
                if let Some(b) = find_binding(el, "mouse_cursor") {
                    w = w.mouse_cursor(match env.eval(&b.value).as_str().as_str() {
                        "pointer" => CursorIcon::Pointer,
                        "text" => CursorIcon::Text,
                        "resize_horizontal" => CursorIcon::ResizeHorizontal,
                        "resize_vertical" => CursorIcon::ResizeVertical,
                        "move" => CursorIcon::Move,
                        "not_allowed" => CursorIcon::NotAllowed,
                        _ => CursorIcon::Default,
                    });
                }
                if let Some(h) = find_handler(el, "tapped") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_tapped(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(h) = find_handler(el, "dragged") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_dragged(move |p| {
                        run_handler(
                            &env_c,
                            &h_c,
                            &[PreviewValue::Float(p.x), PreviewValue::Float(p.y)],
                        );
                    });
                }
                if let Some(h) = find_handler(el, "secondary_tapped") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_secondary_tapped(move |p| {
                        run_handler(
                            &env_c,
                            &h_c,
                            &[PreviewValue::Float(p.x), PreviewValue::Float(p.y)],
                        );
                    });
                }
                if let Some(h) = find_handler(el, "double_tapped") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_double_tapped(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                if let Some(h) = find_handler(el, "scrolled") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_scrolled(move |dx, dy| {
                        run_handler(
                            &env_c,
                            &h_c,
                            &[PreviewValue::Float(dx), PreviewValue::Float(dy)],
                        );
                    });
                }
                (w.into_node(), false, false)
            }
            "KeyArea" => {
                let child = wrap_nodes(self.build_nodes(&el.children, env, slot_children));
                let mut w = KeyArea::new(child);
                if let Some(h) = find_handler(el, "key_pressed") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_key_pressed(move |ev| {
                        run_handler(&env_c, &h_c, &[key_event_to_value(ev)]).as_bool()
                    });
                }
                if let Some(h) = find_handler(el, "key_released") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_key_released(move |ev| {
                        run_handler(&env_c, &h_c, &[key_event_to_value(ev)]).as_bool()
                    });
                }
                if let Some(fh) = &focus_handle {
                    w = w.focus_handle(fh);
                }
                (w.into_node(), false, false)
            }
            "Timer" => {
                let interval = find_binding(el, "interval")
                    .map(|b| env.derived(&b.value, |v| v.as_int().max(16)))
                    .unwrap_or_else(|| Signal::new(1000));
                let mut w = Timer::new(&interval);
                if let Some(b) = find_binding(el, "running") {
                    let r = env.derived(&b.value, PreviewValue::as_bool);
                    w = w.running(&r);
                }
                if let Some(b) = find_binding(el, "repeat") {
                    w = w.repeat(env.eval(&b.value).as_bool());
                }
                if let Some(h) = find_handler(el, "triggered") {
                    let env_c = env.clone();
                    let h_c = h.clone();
                    w = w.on_triggered(move || {
                        run_handler(&env_c, &h_c, &[]);
                    });
                }
                (w.into_node(), false, false)
            }
            "Grid" => {
                let mut w = Grid::new();
                if let Some(b) = find_binding(el, "gap") {
                    w = w.gap(env.eval(&b.value).as_float());
                }
                if let Some(b) = find_binding(el, "stretch_column") {
                    w = w.stretch_column(env.eval(&b.value).as_int().max(0) as usize);
                }
                if let Some(b) = find_binding(el, "width") {
                    w = w.width(eval_length(b, env));
                }
                let mut taken: Vec<Vec<usize>> = Vec::new();
                let mut row_idx = 0usize;
                for node in &el.children {
                    if let Node::Element(row) = node {
                        if row.name.text == "Row" {
                            let mut col_idx = 0usize;
                            for cell_node in &row.children {
                                while taken.get(row_idx).is_some_and(|t| t.contains(&col_idx)) {
                                    col_idx += 1;
                                }
                                let (rows_span, cols_span, cell_widget) = match cell_node {
                                    Node::Element(cell_el) => {
                                        let cols = find_binding(cell_el, "colspan")
                                            .map(|b| env.eval(&b.value).as_int().max(1) as usize)
                                            .unwrap_or(1);
                                        let rows = find_binding(cell_el, "rowspan")
                                            .map(|b| env.eval(&b.value).as_int().max(1) as usize)
                                            .unwrap_or(1);
                                        let mut stripped = cell_el.clone();
                                        stripped.bindings.retain(|b| {
                                            b.name.text != "colspan" && b.name.text != "rowspan"
                                        });
                                        let built =
                                            self.build_element(&stripped, env, slot_children);
                                        (rows, cols, built)
                                    }
                                    other => (
                                        1,
                                        1,
                                        wrap_nodes(self.build_nodes(
                                            std::slice::from_ref(other),
                                            env,
                                            slot_children,
                                        )),
                                    ),
                                };
                                for later in row_idx + 1..row_idx + rows_span {
                                    if taken.len() <= later {
                                        taken.resize(later + 1, Vec::new());
                                    }
                                    taken[later].extend(col_idx..col_idx + cols_span);
                                }
                                w = w.cell_spanning(
                                    row_idx,
                                    col_idx,
                                    rows_span,
                                    cols_span,
                                    cell_widget,
                                );
                                col_idx += cols_span;
                            }
                            row_idx += 1;
                        }
                    }
                }
                (w.into_node(), false, false)
            }
            // Fallback for containers/widgets with children or Rust-only data sources:
            _ => {
                let children = self.build_nodes(&el.children, env, slot_children);
                if children.is_empty() {
                    (Badge::new(format!("<{name}>")).into_node(), false, false)
                } else {
                    (wrap_nodes(children), false, false)
                }
            }
        }
    }

    pub(crate) fn add_flex_children(
        &self,
        nodes: &[Node],
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
        fb: FlexBox,
    ) -> FlexBox {
        self.add_flex_children_with_cfg(nodes, env, slot_children, fb, ForContainerCfg::default())
    }

    fn add_flex_children_with_cfg(
        &self,
        nodes: &[Node],
        env: &EvalEnv,
        slot_children: &mut Option<Vec<Box<dyn LiposNode>>>,
        mut fb: FlexBox,
        for_cfg: ForContainerCfg,
    ) -> FlexBox {
        for node in nodes {
            match node {
                Node::Element(child_el) => {
                    if child_el.name.text == "PopupWindow" {
                        continue;
                    }
                    let built = self.build_element(child_el, env, slot_children);
                    if has_flex_child_props(child_el) {
                        fb = fb.item(wrap_flex_item(built, child_el, env));
                    } else {
                        fb = fb.child(built);
                    }
                }
                Node::If(cond_node) => {
                    let flex_el = match cond_node.then.as_slice() {
                        [Node::Element(el)] if has_flex_child_props(el) => Some(el),
                        _ => None,
                    };
                    let built_nodes = self.build_nodes_with_for_cfg(
                        std::slice::from_ref(node),
                        env,
                        slot_children,
                        for_cfg,
                    );
                    for built in built_nodes {
                        if let Some(el) = flex_el {
                            fb = fb.item(wrap_flex_item(built, el, env));
                        } else {
                            fb = fb.child(built);
                        }
                    }
                }
                other => {
                    let built_nodes = self.build_nodes_with_for_cfg(
                        std::slice::from_ref(other),
                        env,
                        slot_children,
                        for_cfg,
                    );
                    fb = fb.with_children(built_nodes);
                }
            }
        }
        fb
    }

    fn load_asset_bytes(&self, expr: &Expr, env: &EvalEnv) -> Option<Vec<u8>> {
        let root = self.root?;
        let dir = self.comp_dir.unwrap_or(root);
        let rel = env.eval(expr).as_str();
        let path = crate::resolve_inside_root(root, dir, &rel)?;
        let canon = crate::canonical_inside_root(root, &path)?;
        std::fs::read(canon).ok()
    }
}

fn build_tree_node(item: &Element, env: &EvalEnv) -> TreeNode {
    let label = find_binding(item, "label")
        .map(|b| env.eval(&b.value).as_str())
        .unwrap_or_default();
    let mut tn = TreeNode::new(label);
    if let Some(b) = find_binding(item, "icon") {
        if let Some(ic) = parse_line_icon(&env.eval(&b.value).as_str()) {
            tn = tn.icon(ic);
        }
    }
    if let Some(b) = find_binding(item, "expanded") {
        tn = tn.expanded(env.eval(&b.value).as_bool());
    }
    for child in &item.children {
        if let Node::Element(sub) = child {
            if sub.name.text == "TreeItem" {
                tn = tn.child(build_tree_node(sub, env));
            }
        }
    }
    tn
}

fn build_menu(el: &Element, env: &EvalEnv) -> Menu {
    let title = find_binding(el, "title")
        .map(|b| env.eval(&b.value).as_str())
        .unwrap_or_default();
    let mut m = Menu::new(title);
    for child in &el.children {
        if let Node::Element(item) = child {
            match item.name.text.as_str() {
                "MenuItem" => {
                    let item_title = find_binding(item, "title")
                        .map(|b| env.eval(&b.value).as_str())
                        .unwrap_or_default();
                    let mut mi = MenuItem::new(item_title);
                    if let Some(b) = find_binding(item, "shortcut") {
                        mi = mi.shortcut(env.eval(&b.value).as_str());
                    }
                    if let Some(b) = find_binding(item, "enabled") {
                        let en = env.derived(&b.value, PreviewValue::as_bool);
                        mi = mi.enabled(&en);
                    }
                    if let Some(b) = find_binding(item, "checked") {
                        let ch = env.derived(&b.value, PreviewValue::as_bool);
                        mi = mi.checked(&ch);
                    }
                    if let Some(h) = find_handler(item, "activated") {
                        let env_c = env.clone();
                        let h_c = h.clone();
                        mi = mi.on_activated(move || {
                            run_handler(&env_c, &h_c, &[]);
                        });
                    }
                    m = m.item(mi);
                }
                "MenuSeparator" => {
                    m = m.separator();
                }
                "Menu" => {
                    m = m.submenu(build_menu(item, env));
                }
                _ => {}
            }
        }
    }
    m
}

fn key_event_to_value(ev: &KeyEvent) -> PreviewValue {
    let mut map = BTreeMap::new();
    map.insert(String::from("text"), PreviewValue::Str(ev.text.clone()));
    map.insert(String::from("key"), PreviewValue::Str(ev.key.clone()));
    map.insert(String::from("shift"), PreviewValue::Bool(ev.shift));
    map.insert(String::from("ctrl"), PreviewValue::Bool(ev.ctrl));
    map.insert(String::from("alt"), PreviewValue::Bool(ev.alt));
    map.insert(String::from("logo"), PreviewValue::Bool(ev.logo));
    PreviewValue::Struct(String::from("KeyEvent"), map)
}

fn resolve_target_signal(expr: &Expr, env: &EvalEnv) -> Option<Signal<PreviewValue>> {
    match &expr.kind {
        ExprKind::Name(n) | ExprKind::SelfProp(n) => env.get_signal(n),
        ExprKind::Member(a, b) => env.get_signal(&format!("{}.{}", a.text, b.text)),
        _ => None,
    }
}

fn is_focusable_widget(name: &str) -> bool {
    matches!(
        name,
        "TextEdit"
            | "KeyArea"
            | "Button"
            | "StandardButton"
            | "ToggleButton"
            | "SegmentedControl"
            | "Tag"
            | "Checkbox"
            | "Slider"
            | "RangeSlider"
            | "SpinBox"
            | "NumberInput"
            | "Rating"
            | "OtpInput"
            | "ColorPicker"
            | "Calendar"
            | "Switch"
            | "RadioGroup"
            | "ComboBox"
            | "DatePicker"
            | "TimePicker"
            | "TableView"
            | "TabWidget"
            | "Collapsible"
            | "Accordion"
            | "TreeView"
            | "Breadcrumb"
            | "Pagination"
            | "Sidebar"
            | "Carousel"
            | "CommandPalette"
    )
}

fn predeclare_members(nodes: &[Node], env: &EvalEnv, components: &HashMap<String, Component>) {
    for node in nodes {
        match node {
            Node::Element(el) => {
                if let Some(id) = &el.id {
                    if el.name.text == "PopupWindow" {
                        env.popup_handles
                            .borrow_mut()
                            .entry(id.text.clone())
                            .or_default();
                    } else if let Some(comp) = components.get(&el.name.text) {
                        for prop in &comp.properties {
                            if prop.public {
                                let key = format!("{}.{}", id.text, prop.name.text);
                                if env.get_signal(&key).is_none() {
                                    let def = PreviewValue::default_for_type_with(
                                        &prop.ty.text,
                                        &env.types,
                                    );
                                    env.define_signal(key, def);
                                }
                            }
                        }
                    } else {
                        for (member, default_val) in default_members_for(&el.name.text) {
                            let key = format!("{}.{member}", id.text);
                            if env.get_signal(&key).is_none() {
                                env.define_signal(key, default_val);
                            }
                        }
                        if is_focusable_widget(&el.name.text) {
                            env.focus_handles
                                .borrow_mut()
                                .entry(id.text.clone())
                                .or_default();
                        }
                    }
                }
                predeclare_members(&el.children, env, components);
            }
            Node::If(i) => {
                predeclare_members(&i.then, env, components);
                if let Some(o) = &i.otherwise {
                    predeclare_members(o, env, components);
                }
            }
            Node::For(f) => predeclare_members(&f.body, env, components),
            Node::Slot(_) => {}
        }
    }
}

fn default_members_for(widget: &str) -> Vec<(&'static str, PreviewValue)> {
    match widget {
        "TextEdit" | "OtpInput" => vec![("text", PreviewValue::Str(String::new()))],
        "CommandPalette" => vec![("query", PreviewValue::Str(String::new()))],
        "Slider" | "NumberInput" => vec![("value", PreviewValue::Float(0.0))],
        "Splitter" => vec![("ratio", PreviewValue::Float(0.5))],
        "RangeSlider" => vec![
            ("low", PreviewValue::Float(0.0)),
            ("high", PreviewValue::Float(1.0)),
        ],
        "Checkbox" | "Switch" | "ToggleButton" => vec![("checked", PreviewValue::Bool(false))],
        "Collapsible" | "Drawer" | "Modal" => vec![("open", PreviewValue::Bool(false))],
        "TabWidget" | "Carousel" => vec![("current", PreviewValue::Int(0))],
        "Accordion" => vec![("current", PreviewValue::Int(-1))],
        "SpinBox" | "Rating" => vec![("value", PreviewValue::Int(0))],
        "RadioGroup" | "TreeView" | "ListView" => vec![("selected", PreviewValue::Int(-1))],
        "SegmentedControl" => vec![("selected", PreviewValue::Int(0))],
        "Sidebar" => vec![
            ("selected", PreviewValue::Int(0)),
            ("collapsed", PreviewValue::Bool(false)),
        ],
        "TableView" => vec![("current_row", PreviewValue::Int(-1))],
        "Dropdown" | "ComboBox" => vec![("selected", PreviewValue::Str(String::new()))],
        "Pagination" => vec![("page", PreviewValue::Int(1))],
        "DatePicker" | "Calendar" => vec![("value", PreviewValue::default_for_type("Date"))],
        "TimePicker" => vec![("value", PreviewValue::default_for_type("Time"))],
        "ColorPicker" => vec![("value", PreviewValue::Color(Color::BLACK))],
        "TouchArea" => vec![("has_hover", PreviewValue::Bool(false))],
        _ => Vec::new(),
    }
}

pub(crate) fn wrap_nodes(mut nodes: Vec<Box<dyn LiposNode>>) -> Box<dyn LiposNode> {
    match nodes.len() {
        0 => Space::new(0.0, 0.0).into_node(),
        1 => nodes.pop().unwrap(),
        _ => FlexBox::column().hug().with_children(nodes).into_node(),
    }
}

pub(crate) fn find_binding<'a>(el: &'a Element, name: &str) -> Option<&'a Binding> {
    el.bindings.iter().find(|b| b.name.text == name)
}

fn find_handler<'a>(el: &'a Element, name: &str) -> Option<&'a Handler> {
    el.handlers.iter().find(|h| h.name.text == name)
}

fn run_handler(env: &EvalEnv, handler: &Handler, args: &[PreviewValue]) -> PreviewValue {
    let mut locals = Vec::new();
    if let Some(params) = &handler.params {
        for (p, v) in params.iter().zip(args.iter()) {
            locals.push((p.text.clone(), v.clone()));
        }
    }
    let sub = env.with_locals(locals);
    sub.exec_stmts(&handler.body)
        .unwrap_or(PreviewValue::Int(0))
}

fn bind_str(el: &Element, prop: &str, env: &EvalEnv) -> Signal<String> {
    match find_binding(el, prop) {
        Some(b) => env.derived(&b.value, PreviewValue::as_str),
        None => Signal::new(String::new()),
    }
}

fn bind_prop<T: Clone + PartialEq + 'static>(
    el: &Element,
    prop: &str,
    env: &EvalEnv,
    default_val: T,
    to_t: impl Fn(&PreviewValue) -> T + Copy + 'static,
    from_t: impl Fn(&T) -> PreviewValue + Copy + 'static,
) -> Signal<T> {
    let explicit = find_binding(el, prop);
    let id_sig = el
        .id
        .as_ref()
        .and_then(|id| env.get_signal(&format!("{}.{prop}", id.text)));

    let widget_sig = match explicit {
        Some(b) if b.two_way => env.bind_two_way(&b.value, to_t, from_t),
        Some(b) => env.derived(&b.value, to_t),
        None => {
            if let Some(ref pre) = id_sig {
                Signal::new(to_t(&pre.get()))
            } else {
                Signal::new(default_val)
            }
        }
    };

    if let Some(id_sig) = id_sig {
        if explicit.is_some() {
            let init = from_t(&widget_sig.get());
            if *id_sig.get() != init {
                id_sig.set(init);
            }
        }
        link_typed_two_way(&id_sig, &widget_sig, &env.handles, to_t, from_t);
    }

    widget_sig
}

fn bind_str_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<String> {
    bind_prop(el, prop, env, String::new(), PreviewValue::as_str, |s| {
        PreviewValue::Str(s.clone())
    })
}

fn bind_bool_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<bool> {
    bind_prop(el, prop, env, false, PreviewValue::as_bool, |v| {
        PreviewValue::Bool(*v)
    })
}

fn bind_int_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<i32> {
    bind_int_prop_default(el, prop, env, 0)
}

fn bind_int_prop_default(el: &Element, prop: &str, env: &EvalEnv, default_val: i32) -> Signal<i32> {
    bind_prop(el, prop, env, default_val, PreviewValue::as_int, |v| {
        PreviewValue::Int(*v)
    })
}

fn bind_float_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<f32> {
    bind_float_prop_default(el, prop, env, 0.0)
}

fn bind_float_prop_default(
    el: &Element,
    prop: &str,
    env: &EvalEnv,
    default_val: f32,
) -> Signal<f32> {
    bind_prop(el, prop, env, default_val, PreviewValue::as_float, |v| {
        PreviewValue::Float(*v)
    })
}

fn bind_date_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<lipos::date::Date> {
    bind_prop(
        el,
        prop,
        env,
        PreviewValue::default_for_type("Date").as_date(),
        PreviewValue::as_date,
        |v| PreviewValue::Date(*v),
    )
}

fn bind_time_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<lipos::date::Time> {
    bind_prop(
        el,
        prop,
        env,
        PreviewValue::default_for_type("Time").as_time(),
        PreviewValue::as_time,
        |v| PreviewValue::Time(*v),
    )
}

fn bind_color_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<Color> {
    bind_prop(el, prop, env, Color::BLACK, PreviewValue::as_color, |v| {
        PreviewValue::Color(*v)
    })
}

fn bind_index_prop(el: &Element, prop: &str, env: &EvalEnv) -> Signal<Option<usize>> {
    let idx_i32 = bind_int_prop_default(el, prop, env, -1);
    let to_opt = |v: i32| (v >= 0).then_some(v as usize);
    let from_opt = |o: Option<usize>| o.map_or(-1, |i| i as i32);
    let opt_sig = Signal::new(to_opt(*idx_i32.get()));
    let syncing = Rc::new(Cell::new(false));
    let mut handles = env.handles.borrow_mut();
    {
        let i_sig = idx_i32.clone();
        let o_sig = opt_sig.clone();
        let s = Rc::clone(&syncing);
        handles.push(idx_i32.subscribe(move || {
            if s.get() {
                return;
            }
            let next = to_opt(*i_sig.get());
            if *o_sig.get() != next {
                s.set(true);
                o_sig.set(next);
                s.set(false);
            }
        }));
    }
    {
        let i_sig = idx_i32.clone();
        let o_sig = opt_sig.clone();
        let s = Rc::clone(&syncing);
        handles.push(opt_sig.subscribe(move || {
            if s.get() {
                return;
            }
            let next = from_opt(*o_sig.get());
            if *i_sig.get() != next {
                s.set(true);
                i_sig.set(next);
                s.set(false);
            }
        }));
    }
    opt_sig
}

fn eval_length(b: &Binding, env: &EvalEnv) -> Length {
    match &b.value.kind {
        ExprKind::Name(s) if s == "fill" => Length::Fill,
        ExprKind::Name(s) if s == "shrink" => Length::Shrink,
        _ => Length::Fixed(env.eval(&b.value).as_float().max(0.0)),
    }
}

fn is_deco_only(name: &str) -> bool {
    matches!(
        name,
        "background"
            | "border_radius"
            | "border_width"
            | "border_color"
            | "opacity"
            | "clip"
            | "drop_shadow_color"
            | "drop_shadow_blur"
            | "drop_shadow_offset_x"
            | "drop_shadow_offset_y"
            | "enabled"
            | "focusable"
            | "padding"
            | "tooltip"
    )
}

fn apply_decoration(
    node: Box<dyn LiposNode>,
    el: &Element,
    env: &EvalEnv,
    skip_padding_bg: bool,
) -> Box<dyn LiposNode> {
    let has_any = el.bindings.iter().any(|b| {
        if skip_padding_bg && matches!(b.name.text.as_str(), "padding" | "background") {
            return false;
        }
        is_deco_only(&b.name.text)
    });
    if !has_any {
        return node;
    }
    let mut deco = Decoration::new(node);
    if !skip_padding_bg {
        if let Some(b) = find_binding(el, "background") {
            let p = env.derived(&b.value, PreviewValue::as_paint);
            deco = deco.background(&p);
        }
        if let Some(b) = find_binding(el, "padding") {
            deco = deco.padding(env.eval(&b.value).as_float());
        }
    }
    if let Some(b) = find_binding(el, "border_radius") {
        let v = env.derived(&b.value, PreviewValue::as_float);
        deco = deco.border_radius(&v);
    }
    if let Some(b) = find_binding(el, "border_width") {
        let v = env.derived(&b.value, PreviewValue::as_float);
        deco = deco.border_width(&v);
    }
    if let Some(b) = find_binding(el, "border_color") {
        let v = env.derived(&b.value, PreviewValue::as_color);
        deco = deco.border_color(&v);
    }
    if let Some(b) = find_binding(el, "opacity") {
        let v = env.derived(&b.value, PreviewValue::as_float);
        deco = deco.opacity(&v);
    }
    if let Some(b) = find_binding(el, "clip") {
        let v = env.derived(&b.value, PreviewValue::as_bool);
        deco = deco.clip(&v);
    }
    if let Some(b) = find_binding(el, "enabled") {
        let v = env.derived(&b.value, PreviewValue::as_bool);
        deco = deco.enabled(&v);
    }
    if let Some(b) = find_binding(el, "focusable") {
        let v = env.derived(&b.value, PreviewValue::as_bool);
        deco = deco.focusable(&v);
    }
    if let Some(b) = find_binding(el, "drop_shadow_color") {
        let v = env.derived(&b.value, PreviewValue::as_color);
        deco = deco.drop_shadow_color(&v);
    }
    if let Some(b) = find_binding(el, "drop_shadow_blur") {
        let v = env.derived(&b.value, PreviewValue::as_float);
        deco = deco.drop_shadow_blur(&v);
    }
    if let Some(b) = find_binding(el, "drop_shadow_offset_x") {
        let v = env.derived(&b.value, PreviewValue::as_float);
        deco = deco.drop_shadow_offset_x(&v);
    }
    if let Some(b) = find_binding(el, "drop_shadow_offset_y") {
        let v = env.derived(&b.value, PreviewValue::as_float);
        deco = deco.drop_shadow_offset_y(&v);
    }
    if let Some(b) = find_binding(el, "tooltip") {
        let v = env.derived(&b.value, PreviewValue::as_str);
        return deco.tooltip(&v).into_node();
    }
    deco.into_node()
}

pub(crate) fn parse_align_items(s: &str) -> AlignItems {
    match s {
        "center" => AlignItems::Center,
        "end" => AlignItems::End,
        "stretch" => AlignItems::Stretch,
        _ => AlignItems::Start,
    }
}

fn parse_align_content(s: &str) -> AlignContent {
    match s {
        "end" => AlignContent::End,
        "center" => AlignContent::Center,
        "stretch" => AlignContent::Stretch,
        "space_between" => AlignContent::SpaceBetween,
        "space_around" => AlignContent::SpaceAround,
        _ => AlignContent::Start,
    }
}

fn parse_justify(s: &str) -> Justify {
    match s {
        "center" => Justify::Center,
        "end" => Justify::End,
        "space_between" => Justify::SpaceBetween,
        "space_around" => Justify::SpaceAround,
        "space_evenly" => Justify::SpaceEvenly,
        _ => Justify::Start,
    }
}

fn parse_font_weight(s: &str) -> FontWeight {
    match s {
        "semibold" => FontWeight::SemiBold,
        "bold" => FontWeight::Bold,
        _ => FontWeight::Normal,
    }
}

fn parse_badge_kind(s: &str) -> BadgeKind {
    match s {
        "accent" => BadgeKind::Accent,
        "info" => BadgeKind::Info,
        "success" => BadgeKind::Success,
        "warning" => BadgeKind::Warning,
        "error" => BadgeKind::Error,
        _ => BadgeKind::Neutral,
    }
}

fn parse_date_labels(s: &str) -> DateLabels {
    if s == "vietnamese" {
        DateLabels::vietnamese()
    } else {
        DateLabels::english()
    }
}

fn parse_safe_edges(s: &str) -> SafeEdges {
    match s {
        "none" => SafeEdges::NONE,
        "top" => SafeEdges::TOP,
        "right" => SafeEdges::RIGHT,
        "bottom" => SafeEdges::BOTTOM,
        "left" => SafeEdges::LEFT,
        "horizontal" => SafeEdges::HORIZONTAL,
        "vertical" => SafeEdges::VERTICAL,
        _ => SafeEdges::ALL,
    }
}

fn parse_input_type(s: &str) -> TextInputKind {
    match s {
        "multiline" => TextInputKind::Multiline,
        "email" => TextInputKind::Email,
        "number" => TextInputKind::Number,
        "decimal" => TextInputKind::Decimal,
        "phone" => TextInputKind::Phone,
        "password" => TextInputKind::Password,
        "url" => TextInputKind::Url,
        "search" => TextInputKind::Search,
        _ => TextInputKind::Text,
    }
}

fn parse_return_key(s: &str) -> ReturnKeyAction {
    match s {
        "done" => ReturnKeyAction::Done,
        "go" => ReturnKeyAction::Go,
        "next" => ReturnKeyAction::Next,
        "search" => ReturnKeyAction::Search,
        "send" => ReturnKeyAction::Send,
        _ => ReturnKeyAction::Default,
    }
}

fn parse_std_button(s: &str) -> StandardButtonKind {
    match s {
        "cancel" => StandardButtonKind::Cancel,
        "apply" => StandardButtonKind::Apply,
        "close" => StandardButtonKind::Close,
        "reset" => StandardButtonKind::Reset,
        "help" => StandardButtonKind::Help,
        "yes" => StandardButtonKind::Yes,
        "no" => StandardButtonKind::No,
        "abort" => StandardButtonKind::Abort,
        "retry" => StandardButtonKind::Retry,
        "ignore" => StandardButtonKind::Ignore,
        _ => StandardButtonKind::Ok,
    }
}

fn parse_line_icon(s: &str) -> Option<LineIcon> {
    Some(match s {
        "application" => LineIcon::Application,
        "appearance" => LineIcon::Appearance,
        "blocks" => LineIcon::Blocks,
        "code" => LineIcon::Code,
        "counter" => LineIcon::Counter,
        "dashboard" => LineIcon::Dashboard,
        "document" => LineIcon::Document,
        "folder" => LineIcon::Folder,
        "globe" => LineIcon::Globe,
        "image" => LineIcon::Image,
        "pulse" => LineIcon::Pulse,
        "search" => LineIcon::Search,
        "terminal" => LineIcon::Terminal,
        _ => return None,
    })
}
