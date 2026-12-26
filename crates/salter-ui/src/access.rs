//! Describes frames to screen readers and UI Automation, through AccessKit.

use crate::flyout::Flyout;
use crate::frame::{Group, Id, Kind, Node, Part};
use accesskit::{Action, ActionData, ActionRequest, Live, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use salter_core::strings as s;

fn node_id(id: Id) -> NodeId {
    NodeId((id.0 as u64) << 32 | u64::from(id.1))
}

fn group_id(group: Group) -> NodeId {
    NodeId(1 << 48 | group as u64)
}

fn group_role(group: Group) -> (Role, &'static str) {
    match group {
        Group::Ratio => (Role::RadioGroup, s::FILTER_RATIO),
        Group::Resolution => (Role::RadioGroup, s::FILTER_RESOLUTION),
        Group::Color => (Role::RadioGroup, s::FILTER_COLOR),
        Group::Genre => (Role::RadioGroup, s::FEED_GENRE),
        Group::Sort => (Role::TabList, s::FEED_SORT),
        Group::Cards => (Role::Group, "Wallpapers"),
        Group::Tags => (Role::Group, "Tags"),
        Group::Target => (Role::RadioGroup, s::DETAIL_APPLY_TO),
        Group::Theme => (Role::RadioGroup, s::SETTINGS_THEME),
    }
}

fn describe(node: &Node, scale: f64) -> accesskit::Node {
    let role = match node.kind {
        Kind::Button | Kind::Toggle(_) => Role::Button,
        Kind::Link => Role::Link,
        Kind::Switch(_) => Role::Switch,
        Kind::Check(_) => Role::CheckBox,
        Kind::Radio(_) => Role::RadioButton,
        Kind::Tab(_) => Role::Tab,
        Kind::Edit if node.value.is_none() => Role::PasswordInput,
        Kind::Edit => Role::TextInput,
        Kind::MenuItem => Role::MenuItem,
        Kind::Heading => Role::Heading,
        Kind::Status => Role::Status,
        Kind::Progress => Role::ProgressIndicator,
        Kind::Text | Kind::Handle => Role::Label,
    };
    let mut out = accesskit::Node::new(role);
    if role == Role::Label {
        // The text of a label is its value.
        out.set_value(node.name.as_str());
    } else {
        out.set_label(node.name.as_str());
    }
    if let Some(value) = &node.value {
        out.set_value(value.as_str());
    }
    match node.kind {
        Kind::Toggle(on) | Kind::Switch(on) | Kind::Check(on) => out.set_toggled(Toggled::from(on)),
        Kind::Radio(on) => {
            out.set_toggled(Toggled::from(on));
            out.set_selected(on);
        }
        Kind::Tab(on) => out.set_selected(on),
        Kind::Status => out.set_live(Live::Polite),
        _ => {}
    }
    let r = node.rect;
    let scaled = |v: f32| f64::from(v) * scale;
    out.set_bounds(Rect::new(scaled(r.x), scaled(r.y), scaled(r.right()), scaled(r.bottom())));
    if !node.enabled {
        out.set_disabled();
    } else if node.kind.is_control() {
        out.add_action(Action::Focus);
        out.add_action(if node.kind == Kind::Edit { Action::SetValue } else { Action::Click });
    }
    if node.pane.is_some() {
        out.add_action(Action::ScrollIntoView);
    }
    out
}

impl Flyout {
    /// Describes the last frame. Bounds are in physical pixels, `scale` per logical pixel.
    pub fn access_tree(&self, scale: f64) -> TreeUpdate {
        let mut nodes: Vec<(NodeId, accesskit::Node)> = Vec::with_capacity(self.nodes().len() + 8);
        let mut children: Vec<NodeId> = Vec::new();
        let mut groups: Vec<(Group, Vec<NodeId>)> = Vec::new();
        for node in self.nodes().iter().filter(|n| n.kind != Kind::Handle) {
            let id = node_id(node.id);
            nodes.push((id, describe(node, scale)));
            match (node.group, groups.last_mut()) {
                (None, _) => children.push(id),
                (Some(group), Some(last)) if last.0 == group => last.1.push(id),
                (Some(group), _) => {
                    groups.push((group, vec![id]));
                    children.push(group_id(group));
                }
            }
        }
        for (group, members) in groups {
            let (role, label) = group_role(group);
            let mut out = accesskit::Node::new(role);
            out.set_label(label);
            out.set_children(members);
            nodes.push((group_id(group), out));
        }
        let root = node_id(Part::Root.into());
        let mut window = accesskit::Node::new(Role::Window);
        window.set_label(s::APP_NAME);
        window.set_children(children);
        nodes.push((root, window));
        let focus = self.focus().filter(|id| self.nodes().iter().any(|n| n.id == *id)).map_or(root, node_id);
        TreeUpdate { nodes, tree: Some(TreeInfo::new(root)), tree_id: TreeId::ROOT, focus }
    }

    /// Carries out what a screen reader or UI Automation asked for.
    pub fn access_action(&mut self, request: &ActionRequest) {
        let Some(id) = self.nodes().iter().find(|n| n.enabled && node_id(n.id) == request.target_node).map(|n| n.id)
        else {
            return;
        };
        match (request.action, &request.data) {
            (Action::Click, _) => {
                self.activate(Some(id));
            }
            (Action::Focus, _) => self.focus_node(id),
            (Action::ScrollIntoView, _) => self.show_node(id),
            (Action::SetValue, Some(ActionData::Value(text))) => self.set_value(id, text),
            _ => {}
        }
    }
}
