//! Node graph validator and compiler lowering `RawGraph` into `RawStory`.
//!
//! # Graph Semantics
//! - Editor-only metadata (`x`, `y`, `comment`) is ignored during compilation and hashing.
//! - Direct `next` and `option` edges must form a DAG; loops must use explicit `jump`,
//!   `jump_if`, `switch`, or `call` nodes targeting a named label.
//! - `next` edges represent linear fallthrough; multiple `next` edges merging into the same
//!   node are rejected (`GRAPH_MERGE_REQUIRES_JUMP`) in favor of an explicit `jump` to a label.
//! - Lowering uses deterministic BFS over `next`-chains starting at `entry_label`, producing
//!   a canonical node order independent of JSON array order or editor coordinates, so a graph
//!   and its equivalent linear story compile to the exact same `vn-story::Program::content_hash`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::diagnostic::{code, Diagnostic, Diagnostics};
use crate::schema::{
    RawGraph, RawGraphEdge, RawInstruction, RawMenuOption, RawPortKind, RawStory, RawStoryNode,
};

/// Validates `graph` and lowers it into an equivalent [`RawStory`].
pub(crate) fn lower_graph_to_story(
    graph: &RawGraph,
    entry_label: &str,
    diags: &mut Diagnostics,
) -> RawStory {
    let file = &graph.file;

    // 1. Index nodes and reject duplicate node IDs.
    let mut node_map: BTreeMap<String, RawStoryNode> = BTreeMap::new();
    for node in &graph.nodes {
        if node_map.contains_key(&node.id) {
            diags.push(Diagnostic::error(
                code::GRAPH_DUPLICATE_NODE,
                file,
                node.loc.pos.line,
                node.loc.pos.column,
                &node.loc.path,
                format!("duplicate graph node ID `{}`", node.id),
            ));
        } else {
            node_map.insert(node.id.clone(), node.clone());
        }
    }

    // Map label -> target node ID, and node ID -> sorted label names.
    let mut label_to_node: BTreeMap<String, String> = BTreeMap::new();
    let mut node_to_labels: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for lbl in &graph.labels {
        label_to_node
            .entry(lbl.name.clone())
            .or_insert_with(|| lbl.target.clone());
        node_to_labels
            .entry(lbl.target.clone())
            .or_default()
            .insert(lbl.name.clone());
    }

    // 2. Validate edges (dangling endpoints, port kinds, duplicate next, merge check).
    let mut next_edge: BTreeMap<String, String> = BTreeMap::new();
    let mut incoming_next: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut option_edges: BTreeMap<String, Vec<&RawGraphEdge>> = BTreeMap::new();

    for edge in &graph.edges {
        let Some(from_node) = node_map.get(&edge.from) else {
            diags.push(Diagnostic::error(
                code::GRAPH_DANGLING_EDGE,
                file,
                edge.loc.pos.line,
                edge.loc.pos.column,
                &edge.loc.path,
                format!("graph edge `from` references unknown node `{}`", edge.from),
            ));
            continue;
        };
        if !node_map.contains_key(&edge.to) {
            diags.push(Diagnostic::error(
                code::GRAPH_DANGLING_EDGE,
                file,
                edge.loc.pos.line,
                edge.loc.pos.column,
                &edge.loc.path,
                format!("graph edge `to` references unknown node `{}`", edge.to),
            ));
            continue;
        }

        match (&from_node.instruction, edge.from_port) {
            (RawInstruction::Menu { .. }, RawPortKind::Option) => {
                if edge.label_key.is_none() {
                    diags.push(Diagnostic::error(
                        code::SCHEMA_MISSING_FIELD,
                        file,
                        edge.loc.pos.line,
                        edge.loc.pos.column,
                        &edge.loc.path,
                        "menu `option` edge requires `label_key`",
                    ));
                }
                option_edges
                    .entry(edge.from.clone())
                    .or_default()
                    .push(edge);
            }
            (RawInstruction::Menu { .. }, RawPortKind::Next) => {
                diags.push(Diagnostic::error(
                    code::GRAPH_INVALID_PORT,
                    file,
                    edge.loc.pos.line,
                    edge.loc.pos.column,
                    &edge.loc.path,
                    format!(
                        "menu node `{}` cannot have an outgoing `next` edge; use `option` edges",
                        edge.from
                    ),
                ));
            }
            (RawInstruction::End | RawInstruction::Return | RawInstruction::Jump { .. }, _) => {
                diags.push(Diagnostic::error(
                    code::GRAPH_INVALID_PORT,
                    file,
                    edge.loc.pos.line,
                    edge.loc.pos.column,
                    &edge.loc.path,
                    format!(
                        "terminal/jump node `{}` cannot have outgoing graph edges",
                        edge.from
                    ),
                ));
            }
            (
                RawInstruction::Switch {
                    default: Some(_), ..
                },
                _,
            ) => {
                diags.push(Diagnostic::error(
                    code::GRAPH_INVALID_PORT,
                    file,
                    edge.loc.pos.line,
                    edge.loc.pos.column,
                    &edge.loc.path,
                    format!(
                        "switch node `{}` with a `default` target cannot have outgoing graph edges",
                        edge.from
                    ),
                ));
            }
            (_, RawPortKind::Option) => {
                diags.push(Diagnostic::error(
                    code::GRAPH_INVALID_PORT,
                    file,
                    edge.loc.pos.line,
                    edge.loc.pos.column,
                    &edge.loc.path,
                    format!(
                        "non-menu node `{}` cannot have an outgoing `option` edge",
                        edge.from
                    ),
                ));
            }
            (_, RawPortKind::Next) => {
                if next_edge.contains_key(&edge.from) {
                    diags.push(Diagnostic::error(
                        code::GRAPH_MISSING_OR_DUPLICATE_EDGE,
                        file,
                        edge.loc.pos.line,
                        edge.loc.pos.column,
                        &edge.loc.path,
                        format!("node `{}` has multiple outgoing `next` edges", edge.from),
                    ));
                } else {
                    next_edge.insert(edge.from.clone(), edge.to.clone());
                    incoming_next
                        .entry(edge.to.clone())
                        .or_default()
                        .push(edge.from.clone());
                }
            }
        }
    }

    // Reject `next` merges (two nodes falling through to the same node).
    for (target, preds) in &incoming_next {
        if preds.len() > 1 {
            if let Some(n) = node_map.get(target) {
                diags.push(Diagnostic::error(
                    code::GRAPH_MERGE_REQUIRES_JUMP,
                    file,
                    n.loc.pos.line,
                    n.loc.pos.column,
                    &n.loc.path,
                    format!(
                        "node `{target}` has {} incoming `next` edges ({preds:?}); use an explicit `jump` node to merge",
                        preds.len()
                    ),
                ));
            }
        }
    }

    // Check every Menu node has at least one option edge.
    for (id, node) in &node_map {
        if matches!(node.instruction, RawInstruction::Menu { .. })
            && option_edges.get(id).is_none_or(Vec::is_empty)
        {
            diags.push(Diagnostic::error(
                code::GRAPH_MISSING_OR_DUPLICATE_EDGE,
                file,
                node.loc.pos.line,
                node.loc.pos.column,
                &node.loc.path,
                format!("menu node `{id}` must have at least one outgoing `option` edge"),
            ));
        }
    }

    // 3. Cycle detection over direct `next` and `option` edges (3-color DFS).
    detect_edge_cycles(file, &node_map, &next_edge, &option_edges, diags);

    // 4. Deterministic BFS linearization over `next` chains starting from `entry_label`.
    let mut chain_heads: BTreeSet<String> = BTreeSet::new();
    for id in node_map.keys() {
        if !incoming_next.contains_key(id) {
            chain_heads.insert(id.clone());
        }
    }

    let mut ordered_ids: Vec<String> = Vec::with_capacity(node_map.len());
    let mut emitted: BTreeSet<String> = BTreeSet::new();
    let mut queued: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();

    if let Some(entry_node) = label_to_node.get(entry_label) {
        if node_map.contains_key(entry_node) && queued.insert(entry_node.clone()) {
            queue.push_back(entry_node.clone());
        }
    }

    let drain_queue = |queue: &mut VecDeque<String>,
                       queued: &mut BTreeSet<String>,
                       emitted: &mut BTreeSet<String>,
                       ordered_ids: &mut Vec<String>| {
        while let Some(start) = queue.pop_front() {
            let mut cur = Some(start);
            let mut deferred_targets: Vec<String> = Vec::new();
            while let Some(nid) = cur {
                if !emitted.insert(nid.clone()) {
                    break;
                }
                ordered_ids.push(nid.clone());
                if let Some(node) = node_map.get(&nid) {
                    match &node.instruction {
                        RawInstruction::Menu { .. } => {
                            if let Some(edges) = option_edges.get(&nid) {
                                for e in edges {
                                    deferred_targets.push(e.to.clone());
                                }
                            }
                        }
                        RawInstruction::Jump { target, .. }
                        | RawInstruction::JumpIf { target, .. }
                        | RawInstruction::Call { target, .. } => {
                            if let Some(tn) = label_to_node.get(target) {
                                deferred_targets.push(tn.clone());
                            }
                        }
                        RawInstruction::Switch { cases, default, .. } => {
                            for c in cases {
                                if let Some(tn) = label_to_node.get(&c.target) {
                                    deferred_targets.push(tn.clone());
                                }
                            }
                            if let Some((def_lbl, _)) = default {
                                if let Some(tn) = label_to_node.get(def_lbl) {
                                    deferred_targets.push(tn.clone());
                                }
                            }
                        }
                        _ => {}
                    }
                }
                cur = next_edge.get(&nid).cloned();
            }
            for t in deferred_targets {
                if node_map.contains_key(&t) && queued.insert(t.clone()) {
                    queue.push_back(t);
                }
            }
        }
    };

    drain_queue(&mut queue, &mut queued, &mut emitted, &mut ordered_ids);

    // Emit any remaining unreachable chains in deterministic sorted node-ID order.
    for head in &chain_heads {
        if !emitted.contains(head) && queued.insert(head.clone()) {
            queue.push_back(head.clone());
            drain_queue(&mut queue, &mut queued, &mut emitted, &mut ordered_ids);
        }
    }
    // Safety fallback for any nodes stuck in a cycle (already diagnosed above).
    for id in node_map.keys() {
        if emitted.insert(id.clone()) {
            ordered_ids.push(id.clone());
        }
    }

    // 5. Build lowered `RawStoryNode` list, populating Menu options from option edges.
    let mut lowered_nodes = Vec::with_capacity(ordered_ids.len());
    for (idx, nid) in ordered_ids.iter().enumerate() {
        let mut node = node_map[nid].clone();
        if let RawInstruction::Menu { text, .. } = node.instruction {
            let next_in_list = ordered_ids.get(idx + 1).map(String::as_str);
            let mut opts = Vec::new();
            if let Some(edges) = option_edges.get(nid) {
                for e in edges {
                    let Some((label_key, label_loc)) = e.label_key.clone() else {
                        continue;
                    };
                    let target = if let Some((tl, tloc)) = &e.target_label {
                        Some((tl.clone(), tloc.clone()))
                    } else if let Some(lbls) = node_to_labels.get(&e.to) {
                        lbls.iter().next().map(|l| (l.clone(), e.loc.clone()))
                    } else if next_in_list == Some(e.to.as_str()) {
                        None
                    } else {
                        diags.push(Diagnostic::error(
                            code::GRAPH_MISSING_OR_DUPLICATE_EDGE,
                            file,
                            e.loc.pos.line,
                            e.loc.pos.column,
                            &e.loc.path,
                            format!(
                                "menu option edge from `{nid}` to `{}` targets a non-adjacent node without a label in `labels`",
                                e.to
                            ),
                        ));
                        None
                    };
                    opts.push(RawMenuOption {
                        label_key,
                        label_loc,
                        condition: e.condition.clone(),
                        effects: e.effects.clone(),
                        target,
                    });
                }
            }
            node.instruction = RawInstruction::Menu {
                text,
                options: opts,
            };
        }
        lowered_nodes.push(node);
    }

    RawStory {
        file: graph.file.clone(),
        labels: graph.labels.clone(),
        nodes: lowered_nodes,
    }
}

fn detect_edge_cycles(
    file: &str,
    node_map: &BTreeMap<String, RawStoryNode>,
    next_edge: &BTreeMap<String, String>,
    option_edges: &BTreeMap<String, Vec<&RawGraphEdge>>,
    diags: &mut Diagnostics,
) {
    // 0 = unvisited, 1 = visiting, 2 = visited
    let mut color: BTreeMap<&str, u8> = BTreeMap::new();
    let mut reported: BTreeSet<&str> = BTreeSet::new();

    for start in node_map.keys() {
        if color.get(start.as_str()).copied().unwrap_or(0) != 0 {
            continue;
        }
        let mut stack: Vec<(&str, usize)> = vec![(start.as_str(), 0)];
        color.insert(start.as_str(), 1);

        while let Some((cur, edge_idx)) = stack.pop() {
            let mut neighbors: Vec<&str> = Vec::new();
            if let Some(nxt) = next_edge.get(cur) {
                neighbors.push(nxt.as_str());
            }
            if let Some(opts) = option_edges.get(cur) {
                for e in opts {
                    neighbors.push(e.to.as_str());
                }
            }

            if edge_idx < neighbors.len() {
                stack.push((cur, edge_idx + 1));
                let nbr = neighbors[edge_idx];
                match color.get(nbr).copied().unwrap_or(0) {
                    0 => {
                        color.insert(nbr, 1);
                        stack.push((nbr, 0));
                    }
                    1 if reported.insert(nbr) => {
                        if let Some(n) = node_map.get(nbr) {
                            diags.push(Diagnostic::error(
                                code::GRAPH_CYCLE,
                                file,
                                n.loc.pos.line,
                                n.loc.pos.column,
                                &n.loc.path,
                                format!(
                                    "graph edge cycle detected involving node `{nbr}`; loops must use explicit `jump`/`jump_if`/`switch`/`call` nodes"
                                ),
                            ));
                        }
                    }
                    _ => {}
                }
            } else {
                color.insert(cur, 2);
            }
        }
    }
}
