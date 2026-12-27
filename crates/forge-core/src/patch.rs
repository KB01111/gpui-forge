//! Typed, invertible patch operations with atomic apply and undo/redo history.

use crate::model::*;
use crate::tokens::DesignTokens;
use crate::util::{merge_object, valid_var_name};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, VecDeque};
use uuid::Uuid;

/// Every mutation to a document or its token set goes through a `PatchOp`, so
/// canvas edits, Inspector edits and AI refinements all share one undo stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOp {
    InsertNode {
        parent_id: Uuid,
        node: Node,
        #[serde(default)]
        index: Option<usize>,
    },
    UpdateProps {
        node_id: Uuid,
        props: Value,
    },
    UpdateLayout {
        node_id: Uuid,
        layout: Value,
    },
    UpdateStyle {
        node_id: Uuid,
        style: Value,
    },
    ReplaceSubtree {
        node_id: Uuid,
        node: Node,
    },
    MoveNode {
        node_id: Uuid,
        new_parent_id: Uuid,
        #[serde(default)]
        index: Option<usize>,
    },
    RemoveNode {
        node_id: Uuid,
    },
    UpdateToken {
        patch: Value,
    },
    AddStateVar {
        name: String,
        var_type: StateVarType,
        #[serde(default)]
        initial: String,
    },
    RemoveStateVar {
        name: String,
    },
    UpdateNodeMeta {
        node_id: Uuid,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        visible: Option<bool>,
        #[serde(default)]
        locked: Option<bool>,
    },
    SetStateOverride {
        node_id: Uuid,
        state: UiState,
        #[serde(default)]
        value: Option<StateOverride>,
    },
    SetStateBindings {
        node_id: Uuid,
        bindings: Vec<StateBinding>,
    },
    SetEvents {
        node_id: Uuid,
        events: Vec<EventBinding>,
    },
    RenameComponent {
        name: String,
    },
}

impl PatchOp {
    pub fn op_name(&self) -> &'static str {
        match self {
            PatchOp::InsertNode { .. } => "insert_node",
            PatchOp::UpdateProps { .. } => "update_props",
            PatchOp::UpdateLayout { .. } => "update_layout",
            PatchOp::UpdateStyle { .. } => "update_style",
            PatchOp::ReplaceSubtree { .. } => "replace_subtree",
            PatchOp::MoveNode { .. } => "move_node",
            PatchOp::RemoveNode { .. } => "remove_node",
            PatchOp::UpdateToken { .. } => "update_token",
            PatchOp::AddStateVar { .. } => "add_state_var",
            PatchOp::RemoveStateVar { .. } => "remove_state_var",
            PatchOp::UpdateNodeMeta { .. } => "update_node_meta",
            PatchOp::SetStateOverride { .. } => "set_state_override",
            PatchOp::SetStateBindings { .. } => "set_state_bindings",
            PatchOp::SetEvents { .. } => "set_events",
            PatchOp::RenameComponent { .. } => "rename_component",
        }
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub struct PatchError {
    pub op: &'static str,
    pub index: Option<usize>,
    pub message: String,
}

impl PatchError {
    pub fn new(op: &'static str, message: impl Into<String>) -> Self {
        Self {
            op,
            index: None,
            message: message.into(),
        }
    }

    pub fn at(mut self, index: usize) -> Self {
        self.index = Some(index);
        self
    }
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.index {
            Some(index) => write!(f, "op #{} ({}): {}", index, self.op, self.message),
            None => write!(f, "{}: {}", self.op, self.message),
        }
    }
}

/// A committed group of patches with its exact inverse and a human summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transaction {
    #[serde(default)]
    pub summary: Option<String>,
    pub forward: Vec<PatchOp>,
    pub inverse: Vec<PatchOp>,
}

fn require_node<'a>(doc: &'a ComponentDoc, node_id: Uuid, op: &'static str) -> Result<&'a Node, PatchError> {
    doc.find_node(node_id)
        .ok_or_else(|| PatchError::new(op, format!("node {node_id} not found")))
}

fn apply_single(
    doc: &mut ComponentDoc,
    tokens: &mut DesignTokens,
    op: &PatchOp,
) -> Result<PatchOp, PatchError> {
    let name = op.op_name();
    match op {
        PatchOp::InsertNode {
            parent_id,
            node,
            index,
        } => {
            if doc.find_node(*parent_id).is_none() {
                return Err(PatchError::new(
                    name,
                    format!("parent node {parent_id} not found"),
                ));
            }
            let ids = node.collect_ids();
            let unique: BTreeSet<Uuid> = ids.iter().copied().collect();
            if unique.len() != ids.len() {
                return Err(PatchError::new(
                    name,
                    "inserted subtree contains duplicate node ids",
                ));
            }
            for id in &ids {
                if doc.find_node(*id).is_some() {
                    return Err(PatchError::new(
                        name,
                        format!("node id {id} already exists in component `{}`", doc.name),
                    ));
                }
            }
            let node_id = node.id;
            doc.root
                .insert_child(*parent_id, node.clone(), *index)
                .map_err(|_| PatchError::new(name, format!("parent node {parent_id} not found")))?;
            Ok(PatchOp::RemoveNode { node_id })
        }
        PatchOp::UpdateProps { node_id, props } => {
            let node = require_node(doc, *node_id, name)?;
            let old = serde_json::to_value(&node.props)
                .map_err(|e| PatchError::new(name, e.to_string()))?;
            let merged = merge_object(&old, props)
                .map_err(|e| PatchError::new(name, format!("invalid props patch: {e}")))?;
            let parsed: Props = serde_json::from_value(merged).map_err(|e| {
                PatchError::new(name, format!("invalid props for {}: {e}", node.kind))
            })?;
            let kind = node.kind;
            if let Some(node) = doc.find_node_mut(*node_id) {
                node.props = parsed;
            }
            let _ = kind;
            Ok(PatchOp::UpdateProps {
                node_id: *node_id,
                props: old,
            })
        }
        PatchOp::UpdateLayout { node_id, layout } => {
            let node = require_node(doc, *node_id, name)?;
            let old = serde_json::to_value(&node.layout)
                .map_err(|e| PatchError::new(name, e.to_string()))?;
            let merged = merge_object(&old, layout)
                .map_err(|e| PatchError::new(name, format!("invalid layout patch: {e}")))?;
            let parsed: Layout = serde_json::from_value(merged)
                .map_err(|e| PatchError::new(name, format!("invalid layout: {e}")))?;
            if let Some(node) = doc.find_node_mut(*node_id) {
                node.layout = parsed;
            }
            Ok(PatchOp::UpdateLayout {
                node_id: *node_id,
                layout: old,
            })
        }
        PatchOp::UpdateStyle { node_id, style } => {
            let node = require_node(doc, *node_id, name)?;
            let old = serde_json::to_value(&node.style)
                .map_err(|e| PatchError::new(name, e.to_string()))?;
            let merged = merge_object(&old, style)
                .map_err(|e| PatchError::new(name, format!("invalid style patch: {e}")))?;
            let parsed: Style = serde_json::from_value(merged)
                .map_err(|e| PatchError::new(name, format!("invalid style: {e}")))?;
            if let Some(node) = doc.find_node_mut(*node_id) {
                node.style = parsed;
            }
            Ok(PatchOp::UpdateStyle {
                node_id: *node_id,
                style: old,
            })
        }
        PatchOp::ReplaceSubtree { node_id, node } => {
            let old = require_node(doc, *node_id, name)?.clone();
            let mut replacement = node.clone();
            replacement.id = *node_id;
            let replacement_ids = replacement.collect_ids();
            let unique: BTreeSet<Uuid> = replacement_ids.iter().copied().collect();
            if unique.len() != replacement_ids.len() {
                return Err(PatchError::new(
                    name,
                    "replacement subtree contains duplicate node ids",
                ));
            }
            let old_ids: BTreeSet<Uuid> = old.collect_ids().into_iter().collect();
            let outside_ids: BTreeSet<Uuid> = doc
                .root
                .collect_ids()
                .into_iter()
                .filter(|id| !old_ids.contains(id))
                .collect();
            for id in &replacement_ids {
                if outside_ids.contains(id) {
                    return Err(PatchError::new(
                        name,
                        format!("replacement subtree reuses existing node id {id}"),
                    ));
                }
            }
            let slot = doc
                .find_node_mut(*node_id)
                .ok_or_else(|| PatchError::new(name, format!("node {node_id} not found")))?;
            *slot = replacement;
            Ok(PatchOp::ReplaceSubtree {
                node_id: *node_id,
                node: old,
            })
        }
        PatchOp::MoveNode {
            node_id,
            new_parent_id,
            index,
        } => {
            if *node_id == doc.root.id {
                return Err(PatchError::new(name, "cannot move the root node"));
            }
            let moving = require_node(doc, *node_id, name)?;
            if doc.find_node(*new_parent_id).is_none() {
                return Err(PatchError::new(
                    name,
                    format!("new parent node {new_parent_id} not found"),
                ));
            }
            if *new_parent_id == *node_id || moving.contains(*new_parent_id) {
                return Err(PatchError::new(
                    name,
                    "cannot move a node into itself or one of its descendants",
                ));
            }
            let (old_parent_id, old_index) = doc.root.parent_of(*node_id).ok_or_else(|| {
                PatchError::new(name, format!("node {node_id} has no parent"))
            })?;
            let (_, _, detached) = doc
                .root
                .remove_subtree(*node_id)
                .ok_or_else(|| PatchError::new(name, format!("node {node_id} not found")))?;
            doc.root
                .insert_child(*new_parent_id, detached, *index)
                .map_err(|_| {
                    PatchError::new(name, format!("new parent node {new_parent_id} not found"))
                })?;
            Ok(PatchOp::MoveNode {
                node_id: *node_id,
                new_parent_id: old_parent_id,
                index: Some(old_index),
            })
        }
        PatchOp::RemoveNode { node_id } => {
            if *node_id == doc.root.id {
                return Err(PatchError::new(name, "cannot remove the root node"));
            }
            require_node(doc, *node_id, name)?;
            let (parent_id, index, removed) = doc
                .root
                .remove_subtree(*node_id)
                .ok_or_else(|| PatchError::new(name, format!("node {node_id} not found")))?;
            Ok(PatchOp::InsertNode {
                parent_id,
                node: removed,
                index: Some(index),
            })
        }
        PatchOp::UpdateToken { patch } => {
            let inverse = tokens.apply_patch(patch).map_err(|e| PatchError::new(name, e))?;
            Ok(PatchOp::UpdateToken { patch: inverse })
        }
        PatchOp::AddStateVar {
            name: var_name,
            var_type,
            initial,
        } => {
            if !valid_var_name(var_name) {
                return Err(PatchError::new(
                    name,
                    format!("`{var_name}` is not a valid snake_case state variable name"),
                ));
            }
            if doc.state_vars.iter().any(|v| v.name == *var_name) {
                return Err(PatchError::new(
                    name,
                    format!("state variable `{var_name}` already exists"),
                ));
            }
            var_type
                .validate_initial(initial)
                .map_err(|e| PatchError::new(name, format!("invalid initial value: {e}")))?;
            doc.state_vars.push(StateVar {
                name: var_name.clone(),
                var_type: *var_type,
                initial: initial.clone(),
            });
            Ok(PatchOp::RemoveStateVar { name: var_name.clone() })
        }
        PatchOp::RemoveStateVar { name: var_name } => {
            let position = doc
                .state_vars
                .iter()
                .position(|v| v.name == *var_name)
                .ok_or_else(|| {
                    PatchError::new(name, format!("state variable `{var_name}` not found"))
                })?;
            let removed = doc.state_vars.remove(position);
            Ok(PatchOp::AddStateVar {
                name: removed.name,
                var_type: removed.var_type,
                initial: removed.initial,
            })
        }
        PatchOp::UpdateNodeMeta {
            node_id,
            name: new_name,
            visible,
            locked,
        } => {
            let node = require_node(doc, *node_id, name)?;
            let old_name = node.name.clone();
            let old_visible = node.visible;
            let old_locked = node.locked;
            if let Some(candidate) = new_name {
                if candidate.trim().is_empty() {
                    return Err(PatchError::new(name, "node name cannot be empty"));
                }
            }
            if let Some(node) = doc.find_node_mut(*node_id) {
                if let Some(candidate) = new_name {
                    node.name = candidate.trim().to_string();
                }
                if let Some(value) = visible {
                    node.visible = *value;
                }
                if let Some(value) = locked {
                    node.locked = *value;
                }
            }
            Ok(PatchOp::UpdateNodeMeta {
                node_id: *node_id,
                name: Some(old_name),
                visible: Some(old_visible),
                locked: Some(old_locked),
            })
        }
        PatchOp::RenameComponent { name: new_name } => {
            let trimmed = new_name.trim();
            if trimmed.is_empty() {
                return Err(PatchError::new(name, "component name cannot be empty"));
            }
            let old = doc.name.clone();
            doc.name = trimmed.to_string();
            Ok(PatchOp::RenameComponent { name: old })
        }
        PatchOp::SetStateOverride {
            node_id,
            state,
            value,
        } => {
            let node = require_node(doc, *node_id, name)?;
            let old = node.state_overrides.get(state).cloned();
            if let Some(node) = doc.find_node_mut(*node_id) {
                match value {
                    Some(over) if !over.is_empty() => {
                        node.state_overrides.insert(*state, over.clone());
                    }
                    _ => {
                        node.state_overrides.remove(state);
                    }
                }
            }
            Ok(PatchOp::SetStateOverride {
                node_id: *node_id,
                state: *state,
                value: old,
            })
        }
        PatchOp::SetStateBindings { node_id, bindings } => {
            let node = require_node(doc, *node_id, name)?;
            let old = node.state_bindings.clone();
            for binding in bindings {
                if binding.prop.trim().is_empty() {
                    return Err(PatchError::new(name, "state binding needs a prop"));
                }
                if !valid_var_name(&binding.variable) {
                    return Err(PatchError::new(
                        name,
                        format!(
                            "`{}` is not a valid snake_case state variable name",
                            binding.variable
                        ),
                    ));
                }
                binding
                    .var_type
                    .validate_initial(&binding.initial)
                    .map_err(|e| PatchError::new(name, format!("invalid initial value: {e}")))?;
            }
            if let Some(node) = doc.find_node_mut(*node_id) {
                node.state_bindings = bindings.clone();
            }
            Ok(PatchOp::SetStateBindings { node_id: *node_id, bindings: old })
        }
        PatchOp::SetEvents { node_id, events } => {
            let node = require_node(doc, *node_id, name)?;
            let old = node.events.clone();
            for event in events {
                if event.event.trim().is_empty() {
                    return Err(PatchError::new(name, "event binding needs an event name"));
                }
                if !valid_var_name(&event.handler) {
                    return Err(PatchError::new(
                        name,
                        format!(
                            "`{}` is not a valid snake_case handler name",
                            event.handler
                        ),
                    ));
                }
            }
            if let Some(node) = doc.find_node_mut(*node_id) {
                node.events = events.clone();
            }
            Ok(PatchOp::SetEvents { node_id: *node_id, events: old })
        }
    }
}

/// Apply a list of patches atomically. On failure every earlier patch in the
/// list is rolled back and the offending op index is reported.
pub fn apply_ops(
    doc: &mut ComponentDoc,
    tokens: &mut DesignTokens,
    ops: &[PatchOp],
) -> Result<Vec<PatchOp>, PatchError> {
    let mut inverses: Vec<PatchOp> = Vec::with_capacity(ops.len());
    for (index, op) in ops.iter().enumerate() {
        match apply_single(doc, tokens, op) {
            Ok(inverse) => inverses.push(inverse),
            Err(error) => {
                for inverse in inverses.iter().rev() {
                    if let Err(rollback_error) = apply_single(doc, tokens, inverse) {
                        tracing::error!(
                            "failed to roll back {inverse:?}: {rollback_error}"
                        );
                    }
                }
                return Err(error.at(index));
            }
        }
    }
    Ok(inverses)
}

/// Validate patches by applying them to a scratch copy; leaves inputs untouched.
pub fn validate_ops(
    doc: &ComponentDoc,
    tokens: &DesignTokens,
    ops: &[PatchOp],
) -> Result<(), PatchError> {
    let mut scratch_doc = doc.clone();
    let mut scratch_tokens = tokens.clone();
    apply_ops(&mut scratch_doc, &mut scratch_tokens, ops).map(|_| ())
}

/// Apply patches and store the resulting transaction in the undo history.
pub fn apply_and_record(
    doc: &mut ComponentDoc,
    tokens: &mut DesignTokens,
    history: &mut History,
    ops: Vec<PatchOp>,
    summary: Option<String>,
) -> Result<Transaction, PatchError> {
    let inverse = apply_ops(doc, tokens, &ops)?;
    let tx = Transaction {
        summary,
        forward: ops,
        inverse,
    };
    history.push(tx.clone());
    Ok(tx)
}

/// Bounded undo/redo stack of invertible transactions.
#[derive(Debug, Clone)]
pub struct History {
    undo_stack: VecDeque<Transaction>,
    redo_stack: Vec<Transaction>,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    pub fn new() -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            limit: 200,
        }
    }

    pub fn with_limit(limit: usize) -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            limit: limit.max(1),
        }
    }

    pub fn push(&mut self, tx: Transaction) {
        if tx.forward.is_empty() && tx.inverse.is_empty() {
            return;
        }
        while self.undo_stack.len() >= self.limit {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(tx);
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn undo_summary(&self) -> Option<&str> {
        self.undo_stack
            .back()
            .and_then(|tx| tx.summary.as_deref())
    }

    pub fn redo_summary(&self) -> Option<&str> {
        self.redo_stack
            .last()
            .and_then(|tx| tx.summary.as_deref())
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn undo(
        &mut self,
        doc: &mut ComponentDoc,
        tokens: &mut DesignTokens,
    ) -> Result<Option<Transaction>, PatchError> {
        let Some(tx) = self.undo_stack.pop_back() else {
            return Ok(None);
        };
        match apply_ops(doc, tokens, &tx.inverse) {
            Ok(_) => {
                self.redo_stack.push(tx.clone());
                Ok(Some(tx))
            }
            Err(error) => {
                self.undo_stack.push_back(tx);
                Err(error)
            }
        }
    }

    pub fn redo(
        &mut self,
        doc: &mut ComponentDoc,
        tokens: &mut DesignTokens,
    ) -> Result<Option<Transaction>, PatchError> {
        let Some(tx) = self.redo_stack.pop() else {
            return Ok(None);
        };
        match apply_ops(doc, tokens, &tx.forward) {
            Ok(_) => {
                self.undo_stack.push_back(tx.clone());
                Ok(Some(tx))
            }
            Err(error) => {
                self.redo_stack.push(tx);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;
    use crate::tokens::shadcn_slate;
    use serde_json::json;

    fn fixture() -> (ComponentDoc, DesignTokens) {
        let root = registry::default_node(NodeKind::VStack, "root");
        let mut card = registry::default_node(NodeKind::Card, "card");
        card.id = Uuid::from_u128(10);
        let mut button = registry::default_node(NodeKind::Button, "save_button");
        button.id = Uuid::from_u128(11);
        card.children.push(button);
        let mut root = root;
        root.id = Uuid::from_u128(1);
        root.children.push(card);
        let mut doc = ComponentDoc::new("SettingsPanel", root);
        doc.id = Uuid::from_u128(99);
        (doc, shadcn_slate())
    }

    #[test]
    fn update_ops_apply_and_invert() {
        let (mut doc, mut tokens) = fixture();
        let before = doc.clone();
        let ops = vec![
            PatchOp::UpdateProps {
                node_id: Uuid::from_u128(11),
                props: json!({"label": "Save changes", "variant": "danger"}),
            },
            PatchOp::UpdateLayout {
                node_id: Uuid::from_u128(10),
                layout: json!({"gap": "space.lg", "padding": {"top": "space.lg", "right": "space.lg", "bottom": "space.lg", "left": "space.lg"}}),
            },
            PatchOp::UpdateStyle {
                node_id: Uuid::from_u128(10),
                style: json!({"background": "bg.surface", "radius": "radius.lg"}),
            },
        ];
        let inverse = apply_ops(&mut doc, &mut tokens, &ops).unwrap();
        let button = doc.find_node(Uuid::from_u128(11)).unwrap();
        assert_eq!(button.props.label, "Save changes");
        assert_eq!(button.props.variant, "danger");
        let card = doc.find_node(Uuid::from_u128(10)).unwrap();
        assert_eq!(card.layout.gap, "space.lg");
        assert_eq!(card.style.radius.as_deref(), Some("radius.lg"));
        apply_ops(&mut doc, &mut tokens, &inverse).unwrap();
        assert_eq!(doc, before);
    }

    #[test]
    fn unknown_props_and_bad_values_fail_loudly() {
        let (mut doc, mut tokens) = fixture();
        let before = doc.clone();
        let ops = vec![
            PatchOp::UpdateProps {
                node_id: Uuid::from_u128(11),
                props: json!({"label": "Changed"}),
            },
            PatchOp::UpdateProps {
                node_id: Uuid::from_u128(11),
                props: json!({"nonexistent_prop": 1}),
            },
        ];
        let err = apply_ops(&mut doc, &mut tokens, &ops).unwrap_err();
        assert_eq!(err.op, "update_props");
        assert_eq!(err.index, Some(1));
        assert!(err.message.contains("unknown field"), "{}", err.message);
        assert_eq!(doc, before, "earlier ops must be rolled back");

        let err = apply_ops(
            &mut doc,
            &mut tokens,
            &[PatchOp::UpdateProps {
                node_id: Uuid::from_u128(11),
                props: json!({"size": "enormous"}),
            }],
        )
        .unwrap_err();
        assert!(err.message.contains("invalid props"));
        assert_eq!(doc, before);
    }

    #[test]
    fn insert_move_remove_round_trip_through_undo() {
        let (mut doc, mut tokens) = fixture();
        let mut history = History::new();
        let before = doc.clone();
        let mut badge = registry::default_node(NodeKind::Badge, "badge");
        badge.id = Uuid::from_u128(40);
        badge.props.label = "Pro".into();

        let tx = apply_and_record(
            &mut doc,
            &mut tokens,
            &mut history,
            vec![PatchOp::InsertNode {
                parent_id: Uuid::from_u128(10),
                node: badge.clone(),
                index: Some(0),
            }],
            Some("Insert badge".into()),
        )
        .unwrap();
        assert!(matches!(tx.inverse[0], PatchOp::RemoveNode { node_id } if node_id == Uuid::from_u128(40)));
        assert_eq!(doc.find_node(Uuid::from_u128(10)).unwrap().children.len(), 2);
        assert!(doc.find_node(Uuid::from_u128(40)).is_some());

        // Insert with a duplicate id must fail.
        let duplicate = registry::default_node(NodeKind::Badge, "dup").with_id(Uuid::from_u128(40));
        let err = apply_and_record(
            &mut doc,
            &mut tokens,
            &mut history,
            vec![PatchOp::InsertNode {
                parent_id: Uuid::from_u128(10),
                node: duplicate,
                index: None,
            }],
            None,
        )
        .unwrap_err();
        assert!(err.message.contains("already exists"));

        apply_and_record(
            &mut doc,
            &mut tokens,
            &mut history,
            vec![PatchOp::MoveNode {
                node_id: Uuid::from_u128(40),
                new_parent_id: Uuid::from_u128(1),
                index: Some(0),
            }],
            Some("Move badge".into()),
        )
        .unwrap();
        assert_eq!(doc.root.children[0].id, Uuid::from_u128(40));

        // Move into own descendant is rejected.
        let err = apply_and_record(
            &mut doc,
            &mut tokens,
            &mut history,
            vec![PatchOp::MoveNode {
                node_id: Uuid::from_u128(10),
                new_parent_id: Uuid::from_u128(11),
                index: None,
            }],
            None,
        )
        .unwrap_err();
        assert!(err.message.contains("descendants"));

        // Undo everything back to the original tree.
        assert!(history.undo(&mut doc, &mut tokens).unwrap().is_some());
        assert_eq!(doc.root.children[0].id, Uuid::from_u128(10));
        assert!(history.undo(&mut doc, &mut tokens).unwrap().is_some());
        assert_eq!(doc, before);
        assert!(!history.can_undo());
        assert!(history.can_redo());

        // Redo twice returns to the moved state.
        history.redo(&mut doc, &mut tokens).unwrap();
        history.redo(&mut doc, &mut tokens).unwrap();
        assert_eq!(doc.root.children[0].id, Uuid::from_u128(40));

        // Remove and undo restores order and subtree.
        let snapshot = doc.clone();
        apply_and_record(
            &mut doc,
            &mut tokens,
            &mut history,
            vec![PatchOp::RemoveNode {
                node_id: Uuid::from_u128(10),
            }],
            Some("Delete card".into()),
        )
        .unwrap();
        assert!(doc.find_node(Uuid::from_u128(10)).is_none());
        history.undo(&mut doc, &mut tokens).unwrap();
        assert_eq!(doc, snapshot);
    }

    #[test]
    fn root_cannot_be_removed_or_moved() {
        let (mut doc, mut tokens) = fixture();
        for op in [
            PatchOp::RemoveNode {
                node_id: Uuid::from_u128(1),
            },
            PatchOp::MoveNode {
                node_id: Uuid::from_u128(1),
                new_parent_id: Uuid::from_u128(10),
                index: None,
            },
        ] {
            let err = apply_ops(&mut doc, &mut tokens, &[op]).unwrap_err();
            assert!(err.message.contains("root"));
        }
    }

    #[test]
    fn replace_subtree_keeps_identity_and_validates_collisions() {
        let (mut doc, mut tokens) = fixture();
        let before = doc.clone();
        let mut replacement = registry::default_node(NodeKind::Card, "card");
        replacement.id = Uuid::new_v4(); // root id gets coerced to target id
        let mut child = registry::default_node(NodeKind::Label, "title");
        child.id = Uuid::from_u128(50);
        replacement.children.push(child);

        let inverse = apply_ops(
            &mut doc,
            &mut tokens,
            &[PatchOp::ReplaceSubtree {
                node_id: Uuid::from_u128(10),
                node: replacement,
            }],
        )
        .unwrap();
        let card = doc.find_node(Uuid::from_u128(10)).unwrap();
        assert_eq!(card.children.len(), 1);
        assert_eq!(card.children[0].id, Uuid::from_u128(50));

        // A subtree reusing an outside node id fails.
        let mut bad = registry::default_node(NodeKind::Card, "bad");
        bad.id = Uuid::from_u128(10);
        bad.children.push(
            registry::default_node(NodeKind::Label, "conflict").with_id(Uuid::from_u128(1)),
        );
        let err = apply_ops(
            &mut doc,
            &mut tokens,
            &[PatchOp::ReplaceSubtree {
                node_id: Uuid::from_u128(10),
                node: bad,
            }],
        )
        .unwrap_err();
        assert!(err.message.contains("reuses existing node id"));

        apply_ops(&mut doc, &mut tokens, &inverse).unwrap();
        assert_eq!(doc, before);
    }

    #[test]
    fn token_and_state_ops_are_invertible() {
        let (mut doc, mut tokens) = fixture();
        let before_doc = doc.clone();
        let before_tokens = tokens.clone();
        let ops = vec![
            PatchOp::AddStateVar {
                name: "is_loading".into(),
                var_type: StateVarType::Bool,
                initial: "false".into(),
            },
            PatchOp::UpdateToken {
                patch: json!({"light": {"accent.default": "#2563eb"}, "radius": {"md": 10.0}}),
            },
            PatchOp::UpdateNodeMeta {
                node_id: Uuid::from_u128(11),
                name: Some("primary_action".into()),
                visible: Some(false),
                locked: Some(true),
            },
            PatchOp::SetStateOverride {
                node_id: Uuid::from_u128(11),
                state: UiState::Hover,
                value: Some(StateOverride {
                    background: Some("accent.hover".into()),
                    ..Default::default()
                }),
            },
            PatchOp::SetEvents {
                node_id: Uuid::from_u128(11),
                events: vec![EventBinding {
                    event: "on_click".into(),
                    handler: "on_save_click".into(),
                }],
            },
            PatchOp::SetStateBindings {
                node_id: Uuid::from_u128(11),
                bindings: vec![StateBinding {
                    prop: "disabled".into(),
                    variable: "is_loading".into(),
                    var_type: StateVarType::Bool,
                    initial: "false".into(),
                }],
            },
        ];
        let inverse = apply_ops(&mut doc, &mut tokens, &ops).unwrap();
        assert_eq!(doc.state_vars.len(), 1);
        assert_eq!(tokens.light.accent_default, "#2563eb");
        assert_eq!(tokens.radius["md"], 10.0);
        let button = doc.find_node(Uuid::from_u128(11)).unwrap();
        assert_eq!(button.name, "primary_action");
        assert!(!button.visible);
        assert!(button.locked);
        assert!(button.state_overrides.contains_key(&UiState::Hover));
        assert_eq!(button.events[0].handler, "on_save_click");
        assert_eq!(button.state_bindings[0].variable, "is_loading");

        apply_ops(&mut doc, &mut tokens, &inverse).unwrap();
        assert_eq!(doc, before_doc);
        assert_eq!(tokens, before_tokens);
    }

    #[test]
    fn state_var_validation_rejects_bad_input() {
        let (mut doc, mut tokens) = fixture();
        let err = apply_ops(
            &mut doc,
            &mut tokens,
            &[PatchOp::AddStateVar {
                name: "BadName".into(),
                var_type: StateVarType::Bool,
                initial: "false".into(),
            }],
        )
        .unwrap_err();
        assert!(err.message.contains("snake_case"));
        let err = apply_ops(
            &mut doc,
            &mut tokens,
            &[PatchOp::AddStateVar {
                name: "count".into(),
                var_type: StateVarType::I32,
                initial: "many".into(),
            }],
        )
        .unwrap_err();
        assert!(err.message.contains("invalid initial value"));
        assert!(doc.state_vars.is_empty());
    }

    #[test]
    fn validate_ops_does_not_mutate() {
        let (doc, tokens) = fixture();
        let before = doc.clone();
        validate_ops(
            &doc,
            &tokens,
            &[PatchOp::UpdateProps {
                node_id: Uuid::from_u128(11),
                props: json!({"label": "Nope"}),
            }],
        )
        .unwrap();
        assert_eq!(doc, before);
        assert!(validate_ops(
            &doc,
            &tokens,
            &[PatchOp::RemoveNode {
                node_id: Uuid::from_u128(999)
            }]
        )
        .is_err());
    }

    #[test]
    fn undo_redo_preserve_redo_stack_until_new_edit() {
        let (mut doc, mut tokens) = fixture();
        let mut history = History::new();
        for label in ["One", "Two"] {
            apply_and_record(
                &mut doc,
                &mut tokens,
                &mut history,
                vec![PatchOp::UpdateProps {
                    node_id: Uuid::from_u128(11),
                    props: json!({"label": label}),
                }],
                Some(format!("Set label {label}")),
            )
            .unwrap();
        }
        history.undo(&mut doc, &mut tokens).unwrap();
        assert_eq!(doc.find_node(Uuid::from_u128(11)).unwrap().props.label, "One");
        assert_eq!(history.redo_len(), 1);
        assert_eq!(history.undo_summary(), Some("Set label One"));
        history.undo(&mut doc, &mut tokens).unwrap();
        history.redo(&mut doc, &mut tokens).unwrap();
        assert_eq!(doc.find_node(Uuid::from_u128(11)).unwrap().props.label, "One");
        assert_eq!(history.redo_len(), 1);
        // A fresh edit clears the redo branch.
        apply_and_record(
            &mut doc,
            &mut tokens,
            &mut history,
            vec![PatchOp::UpdateProps {
                node_id: Uuid::from_u128(11),
                props: json!({"label": "Fresh"}),
            }],
            None,
        )
        .unwrap();
        assert!(!history.can_redo());
    }

    #[test]
    fn patch_op_json_round_trips() {
        let ops = vec![
            PatchOp::UpdateProps {
                node_id: Uuid::from_u128(11),
                props: json!({"label": "Go"}),
            },
            PatchOp::MoveNode {
                node_id: Uuid::from_u128(11),
                new_parent_id: Uuid::from_u128(1),
                index: Some(0),
            },
            PatchOp::UpdateToken {
                patch: json!({"spacing": {"md": 14.0}}),
            },
            PatchOp::AddStateVar {
                name: "count".into(),
                var_type: StateVarType::I32,
                initial: "0".into(),
            },
        ];
        let json = serde_json::to_string(&ops).unwrap();
        assert!(json.contains("\"op\":\"update_props\""));
        assert!(json.contains("\"op\":\"move_node\""));
        let back: Vec<PatchOp> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ops);
    }
}
