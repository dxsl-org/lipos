// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reactive expression evaluator and statement runner for `lipos-preview`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use lipos::prelude::{FocusHandle, PopupHandle};
use lipos::render::{Color, Paint};
use lipos::signal::SubscriptionHandle;
use lipos::Signal;
use lipos_compiler::preview_ast::{
    AssignOp, BinOp, Component, Expr, ExprKind, FnBody, Function, Stmt, StrPart, TypeDecl,
    TypeKind, UnaryOp,
};

use crate::value::PreviewValue;

/// Maximum nested function/method call depth before short-circuiting to avoid stack overflow.
pub(crate) const MAX_CALL_DEPTH: usize = 64;

/// Callback closure type bridged between parent and child components.
pub(crate) type PreviewCallback = Rc<dyn Fn(&[PreviewValue]) -> PreviewValue>;

/// Child `pub fn` method closure bridged into parent `EvalEnv` (receives args and caller depth).
pub(crate) type PreviewMethod = Rc<dyn Fn(&[PreviewValue], usize) -> PreviewValue>;

/// Map of callback names to closures.
pub(crate) type CallbackMap = HashMap<String, PreviewCallback>;

/// Shared evaluation environment for one instantiated `.lipos` component.
#[derive(Clone)]
pub(crate) struct EvalEnv {
    /// Component properties and named element members (`"count"`, `"input.text"`, ...).
    pub(crate) signals: Rc<RefCell<HashMap<String, Signal<PreviewValue>>>>,
    /// Pure & action functions declared on this component.
    pub(crate) functions: Rc<HashMap<String, Function>>,
    /// Declared struct & enum types visible to this project.
    pub(crate) types: Rc<HashMap<String, TypeDecl>>,
    /// Parent callbacks hooked up by the caller of this component.
    pub(crate) callbacks: Rc<RefCell<CallbackMap>>,
    /// Named child component `pub fn` methods (`"child_id.method"`).
    pub(crate) methods: Rc<RefCell<HashMap<String, PreviewMethod>>>,
    /// Focus handles for named focusable elements (`"input"`).
    pub(crate) focus_handles: Rc<RefCell<HashMap<String, FocusHandle>>>,
    /// Popup handles for named `PopupWindow` elements (`"menu"`).
    pub(crate) popup_handles: Rc<RefCell<HashMap<String, PopupHandle>>>,
    /// Non-reactive lexical bindings (`for` loop variables, handler/function params).
    pub(crate) locals: HashMap<String, PreviewValue>,
    /// Keep reactive derived subscriptions alive for the lifetime of the component tree.
    pub(crate) handles: Rc<RefCell<Vec<SubscriptionHandle>>>,
    /// Current recursion depth for function/method calls.
    pub(crate) call_depth: usize,
}

impl EvalEnv {
    pub(crate) fn new(comp: &Component, types: &HashMap<String, TypeDecl>) -> Self {
        let mut functions = HashMap::new();
        for f in &comp.functions {
            functions.insert(f.name.text.clone(), f.clone());
        }
        Self {
            signals: Rc::new(RefCell::new(HashMap::new())),
            functions: Rc::new(functions),
            types: Rc::new(types.clone()),
            callbacks: Rc::new(RefCell::new(HashMap::new())),
            methods: Rc::new(RefCell::new(HashMap::new())),
            focus_handles: Rc::new(RefCell::new(HashMap::new())),
            popup_handles: Rc::new(RefCell::new(HashMap::new())),
            locals: HashMap::new(),
            handles: Rc::new(RefCell::new(Vec::new())),
            call_depth: 0,
        }
    }

    pub(crate) fn with_locals(
        &self,
        extra: impl IntoIterator<Item = (String, PreviewValue)>,
    ) -> Self {
        let mut next = self.clone();
        next.locals.extend(extra);
        next
    }

    /// Construct a fresh lexical scope with ONLY `locals` (no caller loop/handler locals)
    /// and the specified `call_depth`.
    pub(crate) fn with_clean_locals(
        &self,
        locals: impl IntoIterator<Item = (String, PreviewValue)>,
        call_depth: usize,
    ) -> Self {
        let mut next = self.clone();
        next.locals = locals.into_iter().collect();
        next.call_depth = call_depth;
        next
    }

    /// Clone this environment with an isolated `handles` list so dynamic subtrees
    /// (such as `for` rows, `ListView` rows, `HoverCard`, or `PopupWindow`) own
    /// their subscriptions and drop them when rebuilt.
    pub(crate) fn with_fresh_handles(&self) -> Self {
        let mut next = self.clone();
        next.handles = Rc::new(RefCell::new(Vec::new()));
        next
    }

    pub(crate) fn define_signal(
        &self,
        name: impl Into<String>,
        val: PreviewValue,
    ) -> Signal<PreviewValue> {
        let sig = Signal::new(val);
        self.signals.borrow_mut().insert(name.into(), sig.clone());
        sig
    }

    pub(crate) fn get_signal(&self, name: &str) -> Option<Signal<PreviewValue>> {
        self.signals.borrow().get(name).cloned()
    }

    /// Invoke a function declared on this component at a specific recursion depth.
    pub(crate) fn call_function_at_depth(
        &self,
        name: &str,
        vals: &[PreviewValue],
        depth: usize,
    ) -> PreviewValue {
        if depth >= MAX_CALL_DEPTH {
            return PreviewValue::Int(0);
        }
        let Some(func) = self.functions.get(name).cloned() else {
            return PreviewValue::Int(0);
        };
        let locals: Vec<(String, PreviewValue)> = func
            .params
            .iter()
            .enumerate()
            .map(|(i, param)| {
                let val = vals.get(i).cloned().unwrap_or_else(|| {
                    PreviewValue::default_for_type_with(&param.ty.text, &self.types)
                });
                (param.name.text.clone(), val)
            })
            .collect();
        let sub_env = self.with_clean_locals(locals, depth);
        match &func.body {
            FnBody::Pure { expr, .. } => sub_env.eval(expr),
            FnBody::Action(stmts) => sub_env.exec_stmts(stmts).unwrap_or(PreviewValue::Int(0)),
        }
    }

    /// Evaluate `expr` once against current signal values.
    pub(crate) fn eval(&self, expr: &Expr) -> PreviewValue {
        match &expr.kind {
            ExprKind::Int(v) => PreviewValue::Int(*v as i32),
            ExprKind::Float(v) | ExprKind::Px(v) => PreviewValue::Float(*v as f32),
            ExprKind::Color([r, g, b, a]) => PreviewValue::Color(Color::rgba(*r, *g, *b, *a)),
            ExprKind::Bool(b) => PreviewValue::Bool(*b),
            ExprKind::Str(parts) => {
                let mut s = String::new();
                for p in parts {
                    match p {
                        StrPart::Lit(lit) => s.push_str(lit),
                        StrPart::Expr(e) => s.push_str(&self.eval(e).as_str()),
                    }
                }
                PreviewValue::Str(s)
            }
            ExprKind::Name(name) => {
                if let Some(v) = self.locals.get(name) {
                    return v.clone();
                }
                if let Some(sig) = self.get_signal(name) {
                    return sig.get().clone();
                }
                // Bare enum/keyword name (e.g. `primary`, `center`, `fill`).
                PreviewValue::Str(name.clone())
            }
            ExprKind::SelfProp(name) => self
                .get_signal(name)
                .map(|s| s.get().clone())
                .unwrap_or_else(|| PreviewValue::Str(name.clone())),
            ExprKind::Path(segs) => PreviewValue::Str(segs.join("::")),
            ExprKind::Member(obj, member) => {
                let key = format!("{}.{}", obj.text, member.text);
                if let Some(sig) = self.get_signal(&key) {
                    return sig.get().clone();
                }
                if let Some(base) = self
                    .locals
                    .get(&obj.text)
                    .cloned()
                    .or_else(|| self.get_signal(&obj.text).map(|s| s.get().clone()))
                {
                    return access_field(&base, &member.text);
                }
                // Enum variant `Status.Online`
                PreviewValue::Enum(obj.text.clone(), member.text.clone())
            }
            ExprKind::Field(base, field) => {
                let val = self.eval(base);
                access_field(&val, &field.text)
            }
            ExprKind::Index(base, idx) => {
                let list = self.eval(base);
                let i = self.eval(idx).as_int();
                if let PreviewValue::List(xs) = list {
                    if i >= 0 && (i as usize) < xs.len() {
                        return xs[i as usize].clone();
                    }
                }
                PreviewValue::Int(0)
            }
            ExprKind::StructLit(ty, fields) => {
                let mut map = BTreeMap::new();
                if let Some(decl) = self.types.get(&ty.text) {
                    if let TypeKind::Struct(decl_fields) = &decl.kind {
                        for f in decl_fields {
                            map.insert(
                                f.name.text.clone(),
                                PreviewValue::default_for_type_with(&f.ty.text, &self.types),
                            );
                        }
                    }
                }
                for (name, e) in fields {
                    map.insert(name.text.clone(), self.eval(e));
                }
                if ty.text == "Date" {
                    let y = map.get("year").map_or(2026, PreviewValue::as_int);
                    let m = map.get("month").map_or(1, PreviewValue::as_int);
                    let d = map.get("day").map_or(1, PreviewValue::as_int);
                    return PreviewValue::Date(lipos::date::Date::new(y, m, d).unwrap_or(
                        lipos::date::Date {
                            year: 2026,
                            month: 1,
                            day: 1,
                        },
                    ));
                }
                if ty.text == "Time" {
                    let h = map.get("hour").map_or(9, PreviewValue::as_int);
                    let m = map.get("minute").map_or(0, PreviewValue::as_int);
                    return PreviewValue::Time(
                        lipos::date::Time::new(h, m)
                            .unwrap_or(lipos::date::Time { hour: 9, minute: 0 }),
                    );
                }
                PreviewValue::Struct(ty.text.clone(), map)
            }
            ExprKind::List(items) => {
                PreviewValue::List(items.iter().map(|e| self.eval(e)).collect())
            }
            ExprKind::Unary(UnaryOp::Not, inner) => PreviewValue::Bool(!self.eval(inner).as_bool()),
            ExprKind::Unary(UnaryOp::Neg, inner) => match self.eval(inner) {
                PreviewValue::Int(v) => PreviewValue::Int(v.wrapping_neg()),
                other => PreviewValue::Float(-other.as_float()),
            },
            ExprKind::Binary(lhs, BinOp::And, rhs) => {
                if !self.eval(lhs).as_bool() {
                    PreviewValue::Bool(false)
                } else {
                    PreviewValue::Bool(self.eval(rhs).as_bool())
                }
            }
            ExprKind::Binary(lhs, BinOp::Or, rhs) => {
                if self.eval(lhs).as_bool() {
                    PreviewValue::Bool(true)
                } else {
                    PreviewValue::Bool(self.eval(rhs).as_bool())
                }
            }
            ExprKind::Binary(lhs, op, rhs) => eval_binary(self.eval(lhs), *op, self.eval(rhs)),
            ExprKind::Ternary(cond, then_e, else_e) => {
                if self.eval(cond).as_bool() {
                    self.eval(then_e)
                } else {
                    self.eval(else_e)
                }
            }
            ExprKind::Call(name, args) => self.eval_call(&name.text, args),
            ExprKind::MethodCall(obj, method, args) => {
                self.eval_method_call(&obj.text, &method.text, args)
            }
            ExprKind::Rust(_) => PreviewValue::Str(String::from("<rust>")),
        }
    }

    fn eval_call(&self, name: &str, args: &[Expr]) -> PreviewValue {
        let vals: Vec<PreviewValue> = args.iter().map(|a| self.eval(a)).collect();
        match name {
            "min" if vals.len() == 2 => {
                if matches!(
                    (&vals[0], &vals[1]),
                    (PreviewValue::Int(_), PreviewValue::Int(_))
                ) {
                    PreviewValue::Int(vals[0].as_int().min(vals[1].as_int()))
                } else {
                    PreviewValue::Float(vals[0].as_float().min(vals[1].as_float()))
                }
            }
            "max" if vals.len() == 2 => {
                if matches!(
                    (&vals[0], &vals[1]),
                    (PreviewValue::Int(_), PreviewValue::Int(_))
                ) {
                    PreviewValue::Int(vals[0].as_int().max(vals[1].as_int()))
                } else {
                    PreviewValue::Float(vals[0].as_float().max(vals[1].as_float()))
                }
            }
            "abs" if vals.len() == 1 => match &vals[0] {
                PreviewValue::Int(v) => PreviewValue::Int(v.wrapping_abs()),
                other => PreviewValue::Float(other.as_float().abs()),
            },
            "clamp" if vals.len() == 3 => {
                if matches!(
                    (&vals[0], &vals[1], &vals[2]),
                    (
                        PreviewValue::Int(_),
                        PreviewValue::Int(_),
                        PreviewValue::Int(_)
                    )
                ) {
                    let a = vals[1].as_int();
                    let b = vals[2].as_int();
                    let lo = a.min(b);
                    let hi = a.max(b);
                    PreviewValue::Int(vals[0].as_int().clamp(lo, hi))
                } else {
                    let a = vals[1].as_float();
                    let b = vals[2].as_float();
                    let lo = a.min(b);
                    let hi = a.max(b);
                    let x = vals[0].as_float();
                    if lo.is_nan() || hi.is_nan() {
                        PreviewValue::Float(x)
                    } else {
                        PreviewValue::Float(x.clamp(lo, hi))
                    }
                }
            }
            "round" if vals.len() == 1 => PreviewValue::Int(vals[0].as_float().round() as i32),
            "floor" if vals.len() == 1 => PreviewValue::Int(vals[0].as_float().floor() as i32),
            "ceil" if vals.len() == 1 => PreviewValue::Int(vals[0].as_float().ceil() as i32),
            "linear_gradient" if vals.len() >= 3 => {
                let angle = vals[0].as_float();
                let colors: Vec<Color> = vals[1..].iter().map(PreviewValue::as_color).collect();
                PreviewValue::Brush(Paint::linear(angle, colors))
            }
            "radial_gradient" if vals.len() >= 5 => {
                let cx = vals[0].as_float();
                let cy = vals[1].as_float();
                let radius = vals[2].as_float();
                let colors: Vec<Color> = vals[3..].iter().map(PreviewValue::as_color).collect();
                let denom = (colors.len().saturating_sub(1)).max(1) as f32;
                let stops = colors
                    .into_iter()
                    .enumerate()
                    .map(|(i, color)| lipos::render::GradientStop {
                        offset: i as f32 / denom,
                        color,
                    })
                    .collect();
                PreviewValue::Brush(Paint::Radial(lipos::render::RadialGradient {
                    center: lipos::layout::Point::new(cx, cy),
                    radius,
                    stops,
                }))
            }
            "image_url" if vals.len() == 1 => PreviewValue::Str(vals[0].as_str()),
            "tr" if !vals.is_empty() => {
                if vals.len() >= 2 {
                    PreviewValue::Str(vals[1].as_str())
                } else {
                    PreviewValue::Str(vals[0].as_str())
                }
            }
            _ => {
                if self.functions.contains_key(name) {
                    return self.call_function_at_depth(name, &vals, self.call_depth + 1);
                }
                if let Some(cb) = self.callbacks.borrow().get(name).cloned() {
                    if self.call_depth >= MAX_CALL_DEPTH {
                        return PreviewValue::Int(0);
                    }
                    return cb(&vals);
                }
                PreviewValue::Int(0)
            }
        }
    }

    fn eval_method_call(&self, obj: &str, method: &str, args: &[Expr]) -> PreviewValue {
        if self.call_depth >= MAX_CALL_DEPTH {
            return PreviewValue::Int(0);
        }
        let vals: Vec<PreviewValue> = args.iter().map(|a| self.eval(a)).collect();
        if method == "focus" && vals.is_empty() {
            if let Some(fh) = self.focus_handles.borrow().get(obj).cloned() {
                fh.focus();
                return PreviewValue::Int(0);
            }
        }
        if let Some(ph) = self.popup_handles.borrow().get(obj).cloned() {
            match method {
                "show" if vals.is_empty() => {
                    ph.show();
                    return PreviewValue::Int(0);
                }
                "show_at" if vals.len() == 2 => {
                    ph.show_at(vals[0].as_float(), vals[1].as_float());
                    return PreviewValue::Int(0);
                }
                "close" if vals.is_empty() => {
                    ph.close();
                    return PreviewValue::Int(0);
                }
                _ => {}
            }
        }
        let method_key = format!("{obj}.{method}");
        if let Some(cb) = self.methods.borrow().get(&method_key).cloned() {
            return cb(&vals, self.call_depth + 1);
        }
        if let Some(sig) = self.get_signal(obj) {
            match method {
                "push" if vals.len() == 1 => {
                    let item = vals[0].clone();
                    sig.update(|v| {
                        if let PreviewValue::List(xs) = v {
                            xs.push(item);
                        }
                    });
                }
                "insert" if vals.len() == 2 => {
                    let idx = vals[0].as_int().max(0) as usize;
                    let item = vals[1].clone();
                    sig.update(|v| {
                        if let PreviewValue::List(xs) = v {
                            let at = idx.min(xs.len());
                            xs.insert(at, item);
                        }
                    });
                }
                "remove" if vals.len() == 1 => {
                    let idx = vals[0].as_int();
                    sig.update(|v| {
                        if let PreviewValue::List(xs) = v {
                            if idx >= 0 && (idx as usize) < xs.len() {
                                xs.remove(idx as usize);
                            }
                        }
                    });
                }
                "clear" => {
                    sig.update(|v| {
                        if let PreviewValue::List(xs) = v {
                            xs.clear();
                        }
                    });
                }
                _ => {}
            }
        }
        PreviewValue::Int(0)
    }

    /// Execute a block of handler/action statements, returning an optional `return` value.
    pub(crate) fn exec_stmts(&self, stmts: &[Stmt]) -> Option<PreviewValue> {
        for stmt in stmts {
            match stmt {
                Stmt::Assign { target, op, value } => {
                    let rhs = self.eval(value);
                    let Some(first) = target.path.first() else {
                        continue;
                    };
                    let key = if target.path.len() == 2 && target.index.is_none() {
                        let member_key = format!("{}.{}", first.text, target.path[1].text);
                        if self.get_signal(&member_key).is_some() {
                            member_key
                        } else {
                            first.text.clone()
                        }
                    } else {
                        first.text.clone()
                    };

                    if let Some(sig) = self.get_signal(&key) {
                        if key.contains('.') {
                            sig.update(|slot| apply_assign_op(slot, *op, &rhs));
                        } else if let Some(idx_expr) = &target.index {
                            let idx = self.eval(idx_expr).as_int();
                            let field_path: Vec<&str> = target
                                .path
                                .iter()
                                .skip(1)
                                .map(|n| n.text.as_str())
                                .collect();
                            sig.update(|slot| {
                                if let PreviewValue::List(xs) = slot {
                                    if idx >= 0 && (idx as usize) < xs.len() {
                                        update_nested(
                                            &mut xs[idx as usize],
                                            &field_path,
                                            *op,
                                            &rhs,
                                        );
                                    }
                                }
                            });
                        } else {
                            let field_path: Vec<&str> = target
                                .path
                                .iter()
                                .skip(1)
                                .map(|n| n.text.as_str())
                                .collect();
                            sig.update(|slot| update_nested(slot, &field_path, *op, &rhs));
                        }
                    }
                }
                Stmt::Call(expr) => {
                    let _ = self.eval(expr);
                }
                Stmt::Return(expr) => return Some(self.eval(expr)),
                Stmt::Rust(_) => {}
                Stmt::If {
                    cond,
                    then,
                    otherwise,
                } => {
                    let branch = if self.eval(cond).as_bool() {
                        then
                    } else {
                        otherwise
                    };
                    if let Some(ret) = self.exec_stmts(branch) {
                        return Some(ret);
                    }
                }
            }
        }
        None
    }

    /// Create a typed reactive `Signal<T>` tracking every signal read by `expr`.
    pub(crate) fn derived<T: Clone + PartialEq + 'static>(
        &self,
        expr: &Expr,
        convert: impl Fn(&PreviewValue) -> T + 'static,
    ) -> Signal<T> {
        let initial = convert(&self.eval(expr));
        let out = Signal::new(initial);
        let mut deps = HashSet::new();
        collect_deps(expr, self, &mut deps);
        if !deps.is_empty() {
            let env = self.clone();
            let expr_owned = expr.clone();
            let conv = Rc::new(convert);
            let mut handles = self.handles.borrow_mut();
            for dep in deps {
                if let Some(sig) = self.get_signal(&dep) {
                    let out_c = out.clone();
                    let env_c = env.clone();
                    let expr_c = expr_owned.clone();
                    let conv_c = Rc::clone(&conv);
                    handles.push(sig.subscribe(move || {
                        let next = conv_c(&env_c.eval(&expr_c));
                        if *out_c.get() != next {
                            out_c.set(next);
                        }
                    }));
                }
            }
        }
        out
    }

    /// Bind a typed widget `Signal<T>` two-way (`@=`) to a `.lipos` `Signal<PreviewValue>`.
    pub(crate) fn bind_two_way<T: Clone + PartialEq + 'static>(
        &self,
        expr: &Expr,
        to_t: impl Fn(&PreviewValue) -> T + 'static,
        from_t: impl Fn(&T) -> PreviewValue + 'static,
    ) -> Signal<T> {
        let target_key = match &expr.kind {
            ExprKind::Name(n) | ExprKind::SelfProp(n) => Some(n.clone()),
            ExprKind::Member(a, b) => Some(format!("{}.{}", a.text, b.text)),
            _ => None,
        };
        let Some(prop_sig) = target_key.and_then(|k| self.get_signal(&k)) else {
            return self.derived(expr, to_t);
        };
        let widget_sig = Signal::new(to_t(&prop_sig.get()));
        link_typed_two_way(&prop_sig, &widget_sig, &self.handles, to_t, from_t);
        widget_sig
    }
}

/// Bidirectionally synchronize a `Signal<PreviewValue>` and a typed `Signal<T>` with
/// a re-entrancy guard.
pub(crate) fn link_typed_two_way<T: Clone + PartialEq + 'static>(
    prop_sig: &Signal<PreviewValue>,
    widget_sig: &Signal<T>,
    handles: &Rc<RefCell<Vec<SubscriptionHandle>>>,
    to_t: impl Fn(&PreviewValue) -> T + 'static,
    from_t: impl Fn(&T) -> PreviewValue + 'static,
) {
    let syncing = Rc::new(Cell::new(false));
    let mut handles = handles.borrow_mut();
    // prop -> widget
    {
        let w = widget_sig.clone();
        let p = prop_sig.clone();
        let s = Rc::clone(&syncing);
        handles.push(prop_sig.subscribe(move || {
            if s.get() {
                return;
            }
            let next = to_t(&p.get());
            if *w.get() != next {
                s.set(true);
                w.set(next);
                s.set(false);
            }
        }));
    }
    // widget -> prop
    {
        let w = widget_sig.clone();
        let p = prop_sig.clone();
        let s = Rc::clone(&syncing);
        handles.push(widget_sig.subscribe(move || {
            if s.get() {
                return;
            }
            let next = from_t(&w.get());
            if *p.get() != next {
                s.set(true);
                p.set(next);
                s.set(false);
            }
        }));
    }
}

/// Bidirectionally synchronize two `Signal<PreviewValue>` instances with a re-entrancy guard.
pub(crate) fn link_signals_two_way(
    a: &Signal<PreviewValue>,
    b: &Signal<PreviewValue>,
    handles: &Rc<RefCell<Vec<SubscriptionHandle>>>,
) {
    let syncing = Rc::new(Cell::new(false));
    let mut handles = handles.borrow_mut();
    {
        let a_c = a.clone();
        let b_c = b.clone();
        let s = Rc::clone(&syncing);
        handles.push(a.subscribe(move || {
            if s.get() {
                return;
            }
            let val = a_c.get().clone();
            if *b_c.get() != val {
                s.set(true);
                b_c.set(val);
                s.set(false);
            }
        }));
    }
    {
        let a_c = a.clone();
        let b_c = b.clone();
        let s = Rc::clone(&syncing);
        handles.push(b.subscribe(move || {
            if s.get() {
                return;
            }
            let val = b_c.get().clone();
            if *a_c.get() != val {
                s.set(true);
                a_c.set(val);
                s.set(false);
            }
        }));
    }
}

pub(crate) fn access_field(val: &PreviewValue, field: &str) -> PreviewValue {
    match val {
        PreviewValue::List(xs) if field == "length" => PreviewValue::Int(xs.len() as i32),
        PreviewValue::Struct(_, map) => map.get(field).cloned().unwrap_or(PreviewValue::Int(0)),
        PreviewValue::Date(d) => match field {
            "year" => PreviewValue::Int(d.year),
            "month" => PreviewValue::Int(d.month),
            "day" => PreviewValue::Int(d.day),
            _ => PreviewValue::Int(0),
        },
        PreviewValue::Time(t) => match field {
            "hour" => PreviewValue::Int(t.hour),
            "minute" => PreviewValue::Int(t.minute),
            _ => PreviewValue::Int(0),
        },
        _ => PreviewValue::Int(0),
    }
}

fn eval_binary(l: PreviewValue, op: BinOp, r: PreviewValue) -> PreviewValue {
    let is_float = matches!(l, PreviewValue::Float(_)) || matches!(r, PreviewValue::Float(_));
    match op {
        BinOp::Add => {
            if is_float {
                PreviewValue::Float(l.as_float() + r.as_float())
            } else {
                PreviewValue::Int(l.as_int().saturating_add(r.as_int()))
            }
        }
        BinOp::Sub => {
            if is_float {
                PreviewValue::Float(l.as_float() - r.as_float())
            } else {
                PreviewValue::Int(l.as_int().saturating_sub(r.as_int()))
            }
        }
        BinOp::Mul => {
            if is_float {
                PreviewValue::Float(l.as_float() * r.as_float())
            } else {
                PreviewValue::Int(l.as_int().saturating_mul(r.as_int()))
            }
        }
        BinOp::Div => {
            if is_float {
                let d = r.as_float();
                PreviewValue::Float(if d == 0.0 { 0.0 } else { l.as_float() / d })
            } else {
                PreviewValue::Int(l.as_int().checked_div(r.as_int()).unwrap_or(0))
            }
        }
        BinOp::Rem => {
            if is_float {
                let d = r.as_float();
                PreviewValue::Float(if d == 0.0 { 0.0 } else { l.as_float() % d })
            } else {
                PreviewValue::Int(l.as_int().checked_rem(r.as_int()).unwrap_or(0))
            }
        }
        BinOp::Eq => PreviewValue::Bool(values_equal(&l, &r)),
        BinOp::Ne => PreviewValue::Bool(!values_equal(&l, &r)),
        BinOp::Lt => match (&l, &r) {
            (PreviewValue::Int(a), PreviewValue::Int(b)) => PreviewValue::Bool(a < b),
            _ => PreviewValue::Bool(l.as_float() < r.as_float()),
        },
        BinOp::Le => match (&l, &r) {
            (PreviewValue::Int(a), PreviewValue::Int(b)) => PreviewValue::Bool(a <= b),
            _ => PreviewValue::Bool(l.as_float() <= r.as_float()),
        },
        BinOp::Gt => match (&l, &r) {
            (PreviewValue::Int(a), PreviewValue::Int(b)) => PreviewValue::Bool(a > b),
            _ => PreviewValue::Bool(l.as_float() > r.as_float()),
        },
        BinOp::Ge => match (&l, &r) {
            (PreviewValue::Int(a), PreviewValue::Int(b)) => PreviewValue::Bool(a >= b),
            _ => PreviewValue::Bool(l.as_float() >= r.as_float()),
        },
        BinOp::And => PreviewValue::Bool(l.as_bool() && r.as_bool()),
        BinOp::Or => PreviewValue::Bool(l.as_bool() || r.as_bool()),
    }
}

fn values_equal(a: &PreviewValue, b: &PreviewValue) -> bool {
    match (a, b) {
        (PreviewValue::Int(x), PreviewValue::Float(y)) => (*x as f32) == *y,
        (PreviewValue::Float(x), PreviewValue::Int(y)) => *x == (*y as f32),
        (PreviewValue::Enum(_, v), PreviewValue::Str(s))
        | (PreviewValue::Str(s), PreviewValue::Enum(_, v)) => v == s,
        _ => a == b,
    }
}

fn apply_assign_op(slot: &mut PreviewValue, op: AssignOp, rhs: &PreviewValue) {
    match op {
        AssignOp::Set => *slot = rhs.clone(),
        AssignOp::Add => *slot = eval_binary(slot.clone(), BinOp::Add, rhs.clone()),
        AssignOp::Sub => *slot = eval_binary(slot.clone(), BinOp::Sub, rhs.clone()),
    }
}

fn update_nested(slot: &mut PreviewValue, fields: &[&str], op: AssignOp, rhs: &PreviewValue) {
    if fields.is_empty() {
        apply_assign_op(slot, op, rhs);
        return;
    }
    if let PreviewValue::Struct(_, map) = slot {
        let entry = map
            .entry(fields[0].to_string())
            .or_insert_with(|| PreviewValue::Int(0));
        update_nested(entry, &fields[1..], op, rhs);
    }
}

/// Collect every signal key in `env` that `expr` depends on, guarding against recursive
/// pure functions and honoring lexical parameter shadowing.
pub(crate) fn collect_deps(expr: &Expr, env: &EvalEnv, out: &mut HashSet<String>) {
    let mut visited = HashSet::new();
    collect_deps_inner(expr, env, out, &mut visited);
}

fn collect_deps_inner(
    expr: &Expr,
    env: &EvalEnv,
    out: &mut HashSet<String>,
    visited: &mut HashSet<String>,
) {
    match &expr.kind {
        ExprKind::Name(n) => {
            if !env.locals.contains_key(n) && env.get_signal(n).is_some() {
                out.insert(n.clone());
            }
        }
        ExprKind::SelfProp(n) => {
            if env.get_signal(n).is_some() {
                out.insert(n.clone());
            }
        }
        ExprKind::Member(a, b) => {
            let key = format!("{}.{}", a.text, b.text);
            if env.get_signal(&key).is_some() {
                out.insert(key);
            } else if !env.locals.contains_key(&a.text) && env.get_signal(&a.text).is_some() {
                out.insert(a.text.clone());
            }
        }
        ExprKind::Str(parts) => {
            for p in parts {
                if let StrPart::Expr(e) = p {
                    collect_deps_inner(e, env, out, visited);
                }
            }
        }
        ExprKind::Call(name, args) => {
            for a in args {
                collect_deps_inner(a, env, out, visited);
            }
            if let Some(f) = env.functions.get(&name.text) {
                if visited.insert(name.text.clone()) {
                    if let FnBody::Pure { expr, .. } = &f.body {
                        let fn_env = env.with_clean_locals(
                            f.params
                                .iter()
                                .map(|p| (p.name.text.clone(), PreviewValue::Int(0))),
                            0,
                        );
                        collect_deps_inner(expr, &fn_env, out, visited);
                    }
                    visited.remove(&name.text);
                }
            }
        }
        ExprKind::MethodCall(obj, _, args) => {
            for a in args {
                collect_deps_inner(a, env, out, visited);
            }
            let prefix = format!("{}.", obj.text);
            for key in env.signals.borrow().keys() {
                if key.starts_with(&prefix) {
                    out.insert(key.clone());
                }
            }
        }
        ExprKind::Field(b, _) | ExprKind::Unary(_, b) => collect_deps_inner(b, env, out, visited),
        ExprKind::Index(a, b) | ExprKind::Binary(a, _, b) => {
            collect_deps_inner(a, env, out, visited);
            collect_deps_inner(b, env, out, visited);
        }
        ExprKind::Ternary(c, t, e) => {
            collect_deps_inner(c, env, out, visited);
            collect_deps_inner(t, env, out, visited);
            collect_deps_inner(e, env, out, visited);
        }
        ExprKind::List(xs) => {
            for x in xs {
                collect_deps_inner(x, env, out, visited);
            }
        }
        ExprKind::StructLit(_, fs) => {
            for (_, e) in fs {
                collect_deps_inner(e, env, out, visited);
            }
        }
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Px(_)
        | ExprKind::Color(_)
        | ExprKind::Bool(_)
        | ExprKind::Path(_)
        | ExprKind::Rust(_) => {}
    }
}
