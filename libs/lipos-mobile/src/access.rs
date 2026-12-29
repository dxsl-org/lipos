// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared AccessKit conversion and consumer tree (`accesskit_consumer`) for
//! iOS VoiceOver (`accesskit_ios`) and Android TalkBack (`AccessibilityNodeProvider`).

use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo,
    TreeUpdate,
};
use accesskit_consumer::{Tree, TreeChangeHandler};
use lipos::access::{AccessAction, AccessNode, AccessRole, AccessUpdate};
use lipos::App;

/// Convert an AccessKit [`ActionRequest`] into a Lipos [`AccessAction`].
pub fn to_accesskit_action(request: &ActionRequest) -> Option<AccessAction> {
    Some(match (request.action, &request.data) {
        (Action::Click, _) => AccessAction::Click,
        (Action::Focus, _) => AccessAction::Focus,
        (Action::ScrollIntoView, _) => AccessAction::ScrollIntoView,
        (Action::SetValue, Some(ActionData::Value(text))) => {
            AccessAction::SetValue(text.to_string())
        }
        _ => return None,
    })
}

/// Convert a Lipos [`AccessUpdate`] into an AccessKit [`TreeUpdate`].
/// `full` must be `true` for the first update after activation.
pub fn to_tree_update(update: AccessUpdate, full: bool) -> TreeUpdate {
    let nodes = update
        .nodes
        .into_iter()
        .map(|entry| {
            let mut node = convert_node(&entry.node);
            node.set_children(entry.children.into_iter().map(NodeId).collect::<Vec<_>>());
            (NodeId(entry.id), node)
        })
        .collect();
    let tree = full.then(|| {
        let mut tree = TreeInfo::new(NodeId(update.root));
        tree.toolkit_name = Some(String::from("Lipos"));
        tree.toolkit_version = Some(String::from(env!("CARGO_PKG_VERSION")));
        tree
    });
    TreeUpdate {
        nodes,
        tree,
        tree_id: TreeId::ROOT,
        focus: NodeId(update.focus),
    }
}

fn convert_node(n: &AccessNode) -> Node {
    let mut node = Node::new(convert_role(n));
    if node.role() == Role::Label {
        node.set_value(n.label.as_str());
    } else if !n.label.is_empty() {
        node.set_label(n.label.as_str());
    }
    if let Some(value) = n.value.as_deref().filter(|_| !n.protected) {
        node.set_value(value);
    }
    if !n.description.is_empty() {
        node.set_description(n.description.as_str());
    }
    if !n.placeholder.is_empty() {
        node.set_placeholder(n.placeholder.as_str());
    }
    if n.level > 0 {
        node.set_level(usize::from(n.level));
    }
    if let Some(checked) = n.checked {
        node.set_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        });
    }
    if let Some(expanded) = n.expanded {
        node.set_expanded(expanded);
    }
    if let Some(selected) = n.selected {
        node.set_selected(selected);
    }
    if n.disabled {
        node.set_disabled();
    }
    if n.modal {
        node.set_modal();
    }
    if n.read_only {
        node.set_read_only();
    }
    let b = n.bounds;
    node.set_bounds(Rect {
        x0: f64::from(b.x),
        y0: f64::from(b.y),
        x1: f64::from(b.x + b.w),
        y1: f64::from(b.y + b.h),
    });
    node.add_action(Action::ScrollIntoView);
    if n.focusable {
        node.add_action(Action::Focus);
    }
    if n.clickable && !n.disabled {
        node.add_action(Action::Click);
    }
    if n.editable {
        node.add_action(Action::SetValue);
    }
    node
}

fn convert_role(n: &AccessNode) -> Role {
    match n.role {
        Some(AccessRole::Window) => Role::Window,
        Some(AccessRole::Group) => Role::Group,
        Some(AccessRole::Button) => Role::Button,
        Some(AccessRole::CheckBox) => Role::CheckBox,
        Some(AccessRole::Switch) => Role::Switch,
        Some(AccessRole::TextInput) if n.protected => Role::PasswordInput,
        Some(AccessRole::TextInput) if n.multiline => Role::MultilineTextInput,
        Some(AccessRole::TextInput) => Role::TextInput,
        Some(AccessRole::Label) => Role::Label,
        Some(AccessRole::Paragraph | AccessRole::Table) => Role::Paragraph,
        Some(AccessRole::Heading) => Role::Heading,
        Some(AccessRole::Code) => Role::Code,
        Some(AccessRole::List) => Role::List,
        Some(AccessRole::ListItem) => Role::ListItem,
        Some(AccessRole::Menu) => Role::Menu,
        Some(AccessRole::MenuItem) if n.checked.is_some() => Role::MenuItemCheckBox,
        Some(AccessRole::MenuItem) => Role::MenuItem,
        Some(AccessRole::Dialog) => Role::Dialog,
        Some(AccessRole::Image) => Role::Image,
        _ => Role::GenericContainer,
    }
}

/// Snapshot of a single accessibility node returned to mobile OS bridges
/// (such as Android's `AccessibilityNodeProvider`).
#[derive(Clone, Debug, PartialEq)]
pub struct NodeSnapshot {
    /// Stable node identifier.
    pub id: u64,
    /// AccessKit semantic role.
    pub role: Role,
    /// Spoken label or text value.
    pub text: String,
    /// Bounding box in physical pixels `(x0, y0, x1, y1)`.
    pub bounds: (f64, f64, f64, f64),
    /// Child node identifiers in reading order.
    pub children: Vec<u64>,
    /// Whether this node is clickable.
    pub clickable: bool,
    /// Whether this node is focusable.
    pub focusable: bool,
    /// Whether this node is currently focused.
    pub focused: bool,
    /// Whether this node is enabled.
    pub enabled: bool,
    /// Checked/toggled state if applicable.
    pub checked: Option<bool>,
}

impl NodeSnapshot {
    /// Android UI widget class name corresponding to [`Self::role`], used by
    /// `AccessibilityNodeInfo.setClassName` for TalkBack announcements.
    pub fn android_class_name(&self) -> &'static str {
        match self.role {
            Role::Button => "android.widget.Button",
            Role::CheckBox => "android.widget.CheckBox",
            Role::Switch => "android.widget.Switch",
            Role::TextInput | Role::MultilineTextInput | Role::PasswordInput => {
                "android.widget.EditText"
            }
            Role::Image => "android.widget.ImageView",
            Role::List => "android.widget.ListView",
            _ => "android.view.View",
        }
    }
}

struct NoopChanges;
impl TreeChangeHandler for NoopChanges {
    fn node_added(&mut self, _: &accesskit_consumer::NodeRef<'_>) {}
    fn node_updated(
        &mut self,
        _: &accesskit_consumer::NodeRef<'_>,
        _: &accesskit_consumer::NodeRef<'_>,
    ) {
    }
    fn focus_moved(
        &mut self,
        _: Option<&accesskit_consumer::NodeRef<'_>>,
        _: Option<&accesskit_consumer::NodeRef<'_>>,
    ) {
    }
    fn node_removed(&mut self, _: &accesskit_consumer::NodeRef<'_>) {}
}

/// Maintains an `accesskit_consumer::Tree` synchronized with a [`lipos::App`]
/// for pull-based mobile accessibility bridges (Android `AccessibilityNodeProvider`).
#[derive(Default)]
pub struct ConsumerTree {
    tree: Option<Tree>,
}

impl ConsumerTree {
    /// Whether accessibility is currently active and tracking a tree.
    pub fn is_active(&self) -> bool {
        self.tree.is_some()
    }

    /// Activate accessibility and populate the initial full tree from `app`.
    pub fn activate(&mut self, app: &mut App) {
        let initial = to_tree_update(app.access_tree(), true);
        self.tree = Some(Tree::new(initial, true));
    }

    /// Deactivate accessibility and drop the consumer tree.
    pub fn deactivate(&mut self, app: &mut App) {
        app.access_deactivate();
        self.tree = None;
    }

    /// Apply any incremental update produced by `app` after a frame.
    /// Returns `true` when the accessibility tree changed.
    pub fn sync_after_frame(&mut self, app: &mut App) -> bool {
        let Some(tree) = self.tree.as_mut() else {
            return false;
        };
        if let Some(update) = app.access_update() {
            tree.update_and_process_changes(to_tree_update(update, false), &mut NoopChanges);
            true
        } else {
            false
        }
    }

    /// Root node ID when active.
    pub fn root_id(&self) -> Option<u64> {
        let state = self.tree.as_ref()?.state();
        Some(local_node_id(state.root().id()))
    }

    /// Snapshot the entire reachable accessibility tree as `(root_id, nodes)`
    /// for lock-free/non-blocking UI-thread queries (e.g. Android TalkBack).
    pub fn snapshot_all(&self) -> Option<(u64, Vec<NodeSnapshot>)> {
        let root_id = self.root_id()?;
        let mut nodes = Vec::new();
        let mut stack = vec![root_id];
        let mut seen = std::collections::BTreeSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(snap) = self.query_node(Some(id)) {
                for &child in snap.children.iter().rev() {
                    if !seen.contains(&child) {
                        stack.push(child);
                    }
                }
                nodes.push(snap);
            }
        }
        Some((root_id, nodes))
    }

    /// Query a node snapshot by ID (or root when `id == None`).
    pub fn query_node(&self, id: Option<u64>) -> Option<NodeSnapshot> {
        let state = self.tree.as_ref()?.state();
        let node = match id {
            Some(raw) => state.node_by_tree_local_id(NodeId(raw), TreeId::ROOT)?,
            None => state.root(),
        };
        let bounds = node
            .bounding_box()
            .map_or((0.0, 0.0, 0.0, 0.0), |r| (r.x0, r.y0, r.x1, r.y1));
        let text = node.label().or_else(|| node.value()).unwrap_or_default();
        let children = node.children().map(|c| local_node_id(c.id())).collect();
        let checked = node.toggled().map(|t| t == Toggled::True);
        Some(NodeSnapshot {
            id: local_node_id(node.id()),
            role: node.role(),
            text,
            bounds,
            children,
            clickable: node.supports_action(Action::Click, &accesskit_consumer::common_filter),
            focusable: node.supports_action(Action::Focus, &accesskit_consumer::common_filter),
            focused: node.is_focused(),
            enabled: !node.is_disabled(),
            checked,
        })
    }

    /// Dispatch an AccessKit action onto `app`.
    pub fn perform_action(&self, app: &mut App, request: &ActionRequest) -> bool {
        let Some(act) = to_accesskit_action(request) else {
            return false;
        };
        app.access_action(request.target_node.0, act)
    }
}

fn local_node_id(id: accesskit_consumer::FullNodeId) -> u64 {
    (u128::from(id) >> 64) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::prelude::*;
    use lipos::render::{BufferTarget, TargetRenderer};

    #[test]
    fn snapshot_all_walks_active_tree_and_maps_android_classes() {
        let target = BufferTarget::new(320, 200);
        let mut app = App::new(
            lipos::column![
                Text::new("Title"),
                Button::new("Send"),
                Checkbox::new(false).label("Remember"),
            ]
            .into_node(),
            Box::new(TargetRenderer::new(target)),
        );
        app.tick_with_dt(&[], 0);

        let mut tree = ConsumerTree::default();
        assert!(!tree.is_active());
        assert!(tree.snapshot_all().is_none());

        tree.activate(&mut app);
        assert!(tree.is_active());
        let (root_id, nodes) = tree.snapshot_all().expect("active snapshot");
        assert!(nodes.iter().any(|n| n.id == root_id));
        assert!(nodes
            .iter()
            .any(|n| n.text == "Send" && n.android_class_name() == "android.widget.Button"));
        assert!(nodes
            .iter()
            .any(|n| n.text == "Remember" && n.android_class_name() == "android.widget.CheckBox"));

        tree.deactivate(&mut app);
        assert!(!tree.is_active());
    }
}
