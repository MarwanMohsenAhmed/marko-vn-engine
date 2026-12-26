//! Story graph model (`GraphDoc`) supporting lossless `story.json` / `graph.json`
//! loading, auto-layout, live edge/cycle validation, and deterministic `graph.json` export.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use vn_tools::json::{parse_json_str, write_json_str, JsonNumber, JsonValue, SpannedJson};

use crate::workspace::EditorError;

/// Output port category for a Blueprint story edge.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphPort {
    /// Linear `next` fallthrough port.
    Next,
    /// Dynamic `Menu` option port (`index` into `options`).
    Option(usize),
    /// Named branch/label jump target (`jump`, `jump_if`, `switch`, `call`).
    Branch(String),
}

/// Directed edge between two [`GraphNode`]s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphEdge {
    /// Source node ID.
    pub from: String,
    /// Source port kind.
    pub from_port: GraphPort,
    /// Destination node ID.
    pub to: String,
    /// Optional human-readable label (e.g. choice key or condition).
    pub label: String,
    /// Optional raw JSON-encoded edge fields (`condition`, `effects`, `target_label`)
    /// preserved for lossless `story.json` -> `graph.json` export.
    pub raw_fields: BTreeMap<String, String>,
}

/// Single visual node representing one `vn-story` instruction plus editor layout metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphNode {
    /// Stable authoring-time node ID.
    pub id: String,
    /// Instruction kind (`"say"`, `"menu"`, `"cue"`, `"host"`, `"jump"`, `"jump_if"`,
    /// `"switch"`, `"call"`, `"return"`, `"set"`, `"let"`, `"add_var"`, `"screen"`,
    /// `"start_minigame"`, `"end"`, etc.).
    pub kind: String,
    /// Short primary label for the node header/body (e.g. text key, asset, target, effect).
    pub primary: String,
    /// Optional secondary metadata (e.g. speaker key or cue channel).
    pub secondary: String,
    /// Optional localization key referenced by this node (for inline preview).
    pub text_key: Option<String>,
    /// Option label keys for `menu` nodes (matching dynamic output pins).
    pub option_keys: Vec<String>,
    /// Editor canvas horizontal position.
    pub x: f32,
    /// Editor canvas vertical position.
    pub y: f32,
    /// Editor-only comment annotation.
    pub comment: String,
    /// Original instruction fields serialized as JSON values for lossless `graph.json` export.
    pub raw_fields: BTreeMap<String, String>,
}

/// Label anchor definition (simple target or parameterized subroutine).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphLabel {
    /// Label name (e.g. `"vs_d1_open"`).
    pub name: String,
    /// Target node ID.
    pub target: String,
    /// Optional parameter names for `call` subroutines.
    pub params: Vec<String>,
}

/// Editable graph representation of a project's `story.json` or `graph.json`.
#[derive(Debug, Clone, Default)]
pub struct GraphDoc {
    /// Named labels mapping to target node IDs.
    pub labels: Vec<GraphLabel>,
    /// Ordered nodes on the graph canvas.
    pub nodes: Vec<GraphNode>,
    /// Directed edges connecting nodes.
    pub edges: Vec<GraphEdge>,
    /// Graph validation issues detected locally for instant UI highlighting.
    pub warnings: Vec<String>,
    /// Reasons recorded when menu options failed target resolution during parsing.
    unresolved_menu_targets: BTreeMap<(String, usize), String>,
}

impl GraphDoc {
    /// Parses a `story.json` or `graph.json` source into a laid-out [`GraphDoc`].
    pub fn from_source_json(
        file_name: &str,
        raw_json: &str,
        entry_label: &str,
    ) -> Result<Self, EditorError> {
        let parsed = parse_json_str(file_name, raw_json)
            .map_err(|d| EditorError::Parse(format!("{}:{}: {}", d.line, d.column, d.message)))?;
        let Some(root) = parsed.as_object() else {
            return Err(EditorError::Parse(format!(
                "{file_name} root must be a JSON object"
            )));
        };

        // 1. Parse labels (object form in story.json OR array form in graph.json).
        let mut labels = Vec::new();
        let mut label_to_node: BTreeMap<String, String> = BTreeMap::new();
        if let Some(lbl_entry) = root.get("labels") {
            match &lbl_entry.value.value {
                JsonValue::Object(map) => {
                    for (name, val) in map {
                        match &val.value.value {
                            JsonValue::Str(target) => {
                                label_to_node.insert(name.clone(), target.clone());
                                labels.push(GraphLabel {
                                    name: name.clone(),
                                    target: target.clone(),
                                    params: Vec::new(),
                                });
                            }
                            JsonValue::Object(obj) => {
                                let target = obj_str(obj, "target").unwrap_or_default();
                                let params = obj
                                    .get("params")
                                    .and_then(|p| p.value.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                label_to_node.insert(name.clone(), target.clone());
                                labels.push(GraphLabel {
                                    name: name.clone(),
                                    target,
                                    params,
                                });
                            }
                            _ => {}
                        }
                    }
                }
                JsonValue::Array(arr) => {
                    for item in arr {
                        if let Some(obj) = item.as_object() {
                            let name = obj_str(obj, "name").unwrap_or_default();
                            let target = obj_str(obj, "target").unwrap_or_default();
                            let params = obj
                                .get("params")
                                .and_then(|p| p.value.as_array())
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                        .collect()
                                })
                                .unwrap_or_default();
                            label_to_node.insert(name.clone(), target.clone());
                            labels.push(GraphLabel {
                                name,
                                target,
                                params,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        // 2. Parse nodes.
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let mut unresolved_menu_targets: BTreeMap<(String, usize), String> = BTreeMap::new();
        let mut node_has_coords = false;

        let raw_nodes = root
            .get("nodes")
            .and_then(|e| e.value.as_array())
            .unwrap_or(&[]);

        for (idx, item) in raw_nodes.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let id = obj_str(obj, "id").unwrap_or_else(|| format!("node_{idx}"));
            let kind = obj_str(obj, "kind").unwrap_or_else(|| "unknown".to_string());
            let is_cue = kind == "cue";
            // Editor canvas coordinates are namespaced as `editor_x`/`editor_y`.
            // Legacy bare `x`/`y` are treated as canvas coords only on non-cue nodes;
            // on `cue` nodes (`cue:show`), bare `x`/`y` are gameplay stage coordinates
            // and must stay in `raw_fields` untouched and never suppress `auto_layout`.
            let x =
                obj_f32(obj, "editor_x").or_else(|| if is_cue { None } else { obj_f32(obj, "x") });
            let y =
                obj_f32(obj, "editor_y").or_else(|| if is_cue { None } else { obj_f32(obj, "y") });
            if x.is_some() || y.is_some() {
                node_has_coords = true;
            }
            let comment = obj_str(obj, "comment").unwrap_or_default();

            let (primary, secondary, text_key, option_keys) = extract_node_display(&kind, obj);
            let mut raw_fields = BTreeMap::new();
            for (k, entry) in obj {
                let is_editor_field = matches!(
                    k.as_str(),
                    "id" | "kind" | "editor_x" | "editor_y" | "comment"
                ) || (!is_cue && matches!(k.as_str(), "x" | "y"));
                if is_editor_field || (kind == "menu" && k == "options") {
                    continue;
                }
                raw_fields.insert(k.clone(), encode_json_value(&entry.value.value));
            }
            nodes.push(GraphNode {
                id: id.clone(),
                kind: kind.clone(),
                primary,
                secondary,
                text_key,
                option_keys,
                x: x.unwrap_or(0.0),
                y: y.unwrap_or(0.0),
                comment,
                raw_fields,
            });

            // Implicit linear edges when parsing `story.json` (no explicit `edges` array).
            if root.get("edges").is_none() {
                let next_node = raw_nodes
                    .get(idx + 1)
                    .and_then(SpannedJson::as_object)
                    .and_then(|o| obj_str(o, "id"));

                match kind.as_str() {
                    "menu" => {
                        if let Some(opts) = obj.get("options").and_then(|o| o.value.as_array()) {
                            for (oi, opt) in opts.iter().enumerate() {
                                if let Some(opt_obj) = opt.as_object() {
                                    let label = obj_str(opt_obj, "label_key").unwrap_or_default();
                                    let mut edge_raw = BTreeMap::new();
                                    let target_lbl_opt = obj_str(opt_obj, "target");
                                    let resolved_to = if let Some(ref target_lbl) = target_lbl_opt {
                                        edge_raw.insert(
                                            "target_label".to_string(),
                                            encode_json_str(target_lbl),
                                        );
                                        label_to_node.get(target_lbl).cloned()
                                    } else {
                                        next_node.clone()
                                    };
                                    if let Some(to) = resolved_to {
                                        if let Some(c) = opt_obj.get("condition") {
                                            edge_raw.insert(
                                                "condition".to_string(),
                                                encode_json_value(&c.value.value),
                                            );
                                        }
                                        if let Some(ef) = opt_obj.get("effects") {
                                            edge_raw.insert(
                                                "effects".to_string(),
                                                encode_json_value(&ef.value.value),
                                            );
                                        }
                                        edges.push(GraphEdge {
                                            from: id.clone(),
                                            from_port: GraphPort::Option(oi),
                                            to,
                                            label,
                                            raw_fields: edge_raw,
                                        });
                                    } else {
                                        let reason = match target_lbl_opt {
                                            Some(lbl) => format!("unresolved target label '{lbl}'"),
                                            None => "no fallthrough next node".to_string(),
                                        };
                                        unresolved_menu_targets.insert((id.clone(), oi), reason);
                                    }
                                }
                            }
                        }
                    }
                    "jump" => {
                        if let Some(target_lbl) = obj_str(obj, "target") {
                            if let Some(to) = label_to_node.get(&target_lbl) {
                                edges.push(GraphEdge {
                                    from: id.clone(),
                                    from_port: GraphPort::Branch(target_lbl),
                                    to: to.clone(),
                                    label: "jump".to_string(),
                                    raw_fields: BTreeMap::new(),
                                });
                            }
                        }
                    }
                    "jump_if" => {
                        if let Some(target_lbl) = obj_str(obj, "target") {
                            if let Some(to) = label_to_node.get(&target_lbl) {
                                edges.push(GraphEdge {
                                    from: id.clone(),
                                    from_port: GraphPort::Branch("true".to_string()),
                                    to: to.clone(),
                                    label: "true".to_string(),
                                    raw_fields: BTreeMap::new(),
                                });
                            }
                        }
                        if let Some(to) = next_node {
                            edges.push(GraphEdge {
                                from: id.clone(),
                                from_port: GraphPort::Next,
                                to,
                                label: "false".to_string(),
                                raw_fields: BTreeMap::new(),
                            });
                        }
                    }
                    "call" => {
                        if let Some(target_lbl) = obj_str(obj, "target") {
                            if let Some(to) = label_to_node.get(&target_lbl) {
                                edges.push(GraphEdge {
                                    from: id.clone(),
                                    from_port: GraphPort::Branch("call".to_string()),
                                    to: to.clone(),
                                    label: target_lbl,
                                    raw_fields: BTreeMap::new(),
                                });
                            }
                        }
                        if let Some(to) = next_node {
                            edges.push(GraphEdge {
                                from: id.clone(),
                                from_port: GraphPort::Next,
                                to,
                                label: String::new(),
                                raw_fields: BTreeMap::new(),
                            });
                        }
                    }
                    "switch" => {
                        if let Some(cases) = obj.get("cases").and_then(|c| c.value.as_array()) {
                            for case in cases {
                                if let Some(co) = case.as_object() {
                                    if let Some(target_lbl) = obj_str(co, "target") {
                                        if let Some(to) = label_to_node.get(&target_lbl) {
                                            edges.push(GraphEdge {
                                                from: id.clone(),
                                                from_port: GraphPort::Branch(target_lbl.clone()),
                                                to: to.clone(),
                                                label: "case".to_string(),
                                                raw_fields: BTreeMap::new(),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(def_lbl) = obj_str(obj, "default") {
                            if let Some(to) = label_to_node.get(&def_lbl) {
                                edges.push(GraphEdge {
                                    from: id.clone(),
                                    from_port: GraphPort::Branch("default".to_string()),
                                    to: to.clone(),
                                    label: "default".to_string(),
                                    raw_fields: BTreeMap::new(),
                                });
                            }
                        }
                    }
                    "end" | "return" => {}
                    _ => {
                        if let Some(to) = next_node {
                            edges.push(GraphEdge {
                                from: id.clone(),
                                from_port: GraphPort::Next,
                                to,
                                label: String::new(),
                                raw_fields: BTreeMap::new(),
                            });
                        }
                    }
                }
            }
        }

        // 3. Explicit `edges` array in `graph.json`.
        if let Some(raw_edges) = root.get("edges").and_then(|e| e.value.as_array()) {
            let mut option_counts: BTreeMap<String, usize> = BTreeMap::new();
            for edge in raw_edges {
                if let Some(eo) = edge.as_object() {
                    let from = obj_str(eo, "from").unwrap_or_default();
                    let to = obj_str(eo, "to").unwrap_or_default();
                    let port_str = obj_str(eo, "from_port").unwrap_or_else(|| "next".to_string());
                    let label = obj_str(eo, "label_key").unwrap_or_default();
                    let port = if port_str == "option" {
                        let counter = option_counts.entry(from.clone()).or_insert(0);
                        let idx = *counter;
                        *counter += 1;
                        if let Some(node) = nodes.iter_mut().find(|n| n.id == from) {
                            node.option_keys.push(label.clone());
                        }
                        GraphPort::Option(idx)
                    } else if port_str == "next" {
                        GraphPort::Next
                    } else {
                        GraphPort::Branch(port_str)
                    };
                    let mut edge_raw = BTreeMap::new();
                    for field in ["condition", "effects", "target_label", "comment"] {
                        if let Some(entry) = eo.get(field) {
                            edge_raw
                                .insert(field.to_string(), encode_json_value(&entry.value.value));
                        }
                    }
                    edges.push(GraphEdge {
                        from,
                        from_port: port,
                        to,
                        label,
                        raw_fields: edge_raw,
                    });
                }
            }
        }

        let mut doc = Self {
            labels,
            nodes,
            edges,
            warnings: Vec::new(),
            unresolved_menu_targets,
        };
        if !node_has_coords {
            doc.auto_layout(entry_label);
        }
        doc.validate_local();
        Ok(doc)
    }

    /// Computes a clean deterministic left-to-right BFS layout over the graph.
    pub fn auto_layout(&mut self, entry_label: &str) {
        let id_to_idx: BTreeMap<String, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.clone(), i))
            .collect();

        let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for e in &self.edges {
            adj.entry(e.from.as_str()).or_default().push(e.to.as_str());
        }

        let mut depth: BTreeMap<String, usize> = BTreeMap::new();
        let mut queue = VecDeque::new();

        // Seed BFS with entry label first, then any remaining labels, then orphan nodes.
        if let Some(entry) = self.labels.iter().find(|l| l.name == entry_label) {
            if id_to_idx.contains_key(&entry.target) {
                depth.insert(entry.target.clone(), 0);
                queue.push_back(entry.target.clone());
            }
        }
        for lbl in &self.labels {
            if id_to_idx.contains_key(&lbl.target) && !depth.contains_key(&lbl.target) {
                let d = if lbl.name == entry_label { 0 } else { 1 };
                depth.insert(lbl.target.clone(), d);
                queue.push_back(lbl.target.clone());
            }
        }
        while let Some(nid) = queue.pop_front() {
            let next_d = depth.get(&nid).copied().unwrap_or(0) + 1;
            if let Some(targets) = adj.get(nid.as_str()) {
                for &to in targets {
                    if !depth.contains_key(to) {
                        depth.insert(to.to_string(), next_d);
                        queue.push_back(to.to_string());
                    }
                }
            }
        }
        let mut fallback_col = depth.values().copied().max().unwrap_or(0) + 1;
        for node in &self.nodes {
            if !depth.contains_key(&node.id) {
                depth.insert(node.id.clone(), fallback_col);
                fallback_col += 1;
            }
        }

        let mut col_rows: BTreeMap<usize, usize> = BTreeMap::new();
        let col_w = 290.0_f32;
        let row_h = 155.0_f32;
        for node in &mut self.nodes {
            let col = depth.get(&node.id).copied().unwrap_or(0);
            let row = col_rows.entry(col).or_insert(0);
            node.x = (col as f32) * col_w;
            node.y = (*row as f32) * row_h;
            *row += 1;
        }
    }

    /// Runs fast local graph checks (dangling edges, duplicate node IDs, multiple `next` merges).
    pub fn validate_local(&mut self) {
        self.warnings.clear();
        let mut seen = BTreeSet::new();
        for n in &self.nodes {
            if !seen.insert(n.id.as_str()) {
                self.warnings
                    .push(format!("[GRAPH_DUPLICATE_NODE] duplicate node '{}'", n.id));
            }
        }
        let mut incoming_next: BTreeMap<&str, usize> = BTreeMap::new();
        for e in &self.edges {
            if !seen.contains(e.from.as_str()) || !seen.contains(e.to.as_str()) {
                self.warnings
                    .push(format!("[GRAPH_DANGLING_EDGE] '{}' -> '{}'", e.from, e.to));
            }
            if e.from_port == GraphPort::Next {
                *incoming_next.entry(e.to.as_str()).or_insert(0) += 1;
            }
        }
        for (nid, count) in incoming_next {
            if count > 1 {
                self.warnings.push(format!(
                    "[GRAPH_MERGE_REQUIRES_JUMP] node '{nid}' has {count} incoming 'next' edges"
                ));
            }
        }
        for n in &self.nodes {
            if n.kind != "menu" {
                continue;
            }
            for (oi, label_key) in n.option_keys.iter().enumerate() {
                let connected = self
                    .edges
                    .iter()
                    .any(|e| e.from == n.id && e.from_port == GraphPort::Option(oi));
                if !connected {
                    if let Some(reason) = self.unresolved_menu_targets.get(&(n.id.clone(), oi)) {
                        self.warnings.push(format!(
                            "[GRAPH_UNRESOLVED_MENU_OPTION] menu node '{}' option {oi} ('{label_key}') has {reason} and will be omitted on export",
                            n.id
                        ));
                    } else {
                        self.warnings.push(format!(
                            "[GRAPH_UNRESOLVED_MENU_OPTION] menu node '{}' option {oi} ('{label_key}') has no connected target and will be omitted on export",
                            n.id
                        ));
                    }
                }
            }
        }
    }

    /// Returns the labels targeting `node_id`.
    #[must_use]
    pub fn labels_for(&self, node_id: &str) -> Vec<&GraphLabel> {
        self.labels.iter().filter(|l| l.target == node_id).collect()
    }

    /// Updates a node's canvas coordinates.
    pub fn set_node_pos(&mut self, node_id: &str, x: f32, y: f32) {
        if let Some(n) = self.nodes.iter_mut().find(|n| n.id == node_id) {
            n.x = x;
            n.y = y;
        }
    }

    /// Updates a node's editor-only comment annotation.
    pub fn set_node_comment(&mut self, node_id: &str, comment: String) {
        if let Some(n) = self.nodes.iter_mut().find(|n| n.id == node_id) {
            n.comment = comment;
        }
    }

    /// Adds a new node with a unique generated ID if `id` already exists.
    pub fn add_node(&mut self, node: GraphNode) -> String {
        let mut id = node.id.clone();
        let mut suffix = 1usize;
        while self.nodes.iter().any(|n| n.id == id) {
            id = format!("{}_{suffix}", node.id);
            suffix += 1;
        }
        let mut created = node;
        created.id = id.clone();
        self.nodes.push(created);
        self.validate_local();
        id
    }

    /// Deletes a node and all edges/labels referencing it.
    pub fn delete_node(&mut self, node_id: &str) -> bool {
        let before = self.nodes.len();
        self.nodes.retain(|n| n.id != node_id);
        if self.nodes.len() == before {
            return false;
        }
        self.edges.retain(|e| e.from != node_id && e.to != node_id);
        self.labels.retain(|l| l.target != node_id);
        self.unresolved_menu_targets
            .retain(|(nid, _), _| nid != node_id);
        self.validate_local();
        true
    }

    /// Connects `(from, from_port) -> to`, replacing any existing edge on the same output port.
    pub fn connect_edge(&mut self, from: &str, from_port: GraphPort, to: &str, label: String) {
        if let GraphPort::Option(idx) = from_port {
            self.unresolved_menu_targets
                .remove(&(from.to_string(), idx));
            if let Some(node) = self.nodes.iter_mut().find(|n| n.id == from) {
                if idx >= node.option_keys.len() {
                    node.option_keys.resize(idx + 1, String::new());
                }
                node.option_keys[idx] = label.clone();
            }
        }
        self.edges
            .retain(|e| !(e.from == from && e.from_port == from_port));
        self.edges.push(GraphEdge {
            from: from.to_string(),
            from_port,
            to: to.to_string(),
            label,
            raw_fields: BTreeMap::new(),
        });
        self.validate_local();
    }

    /// Removes the edge leaving `(from, from_port)` if present.
    pub fn disconnect_edge(&mut self, from: &str, from_port: &GraphPort) -> bool {
        let before = self.edges.len();
        self.edges
            .retain(|e| !(e.from == from && &e.from_port == from_port));
        let changed = self.edges.len() != before;
        if changed {
            self.validate_local();
        }
        changed
    }

    /// Serializes the graph as deterministic `vn-tools`-compilable `graph.json`
    /// (`labels` object sorted by name, `nodes` preserving instruction fields +
    /// `editor_x`/`editor_y`/`comment`, and deterministically ordered `next`/`option` `edges`
    /// with `to_port: "in"`).
    #[must_use]
    pub fn to_graph_json(&self) -> String {
        let mut sorted_labels: Vec<&GraphLabel> = self.labels.iter().collect();
        sorted_labels.sort_by(|a, b| a.name.cmp(&b.name));

        let mut out = String::from("{\n  \"labels\": {\n");
        for (i, l) in sorted_labels.iter().enumerate() {
            out.push_str("    ");
            write_json_str(&mut out, &l.name);
            out.push_str(": ");
            if l.params.is_empty() {
                write_json_str(&mut out, &l.target);
            } else {
                out.push_str("{\"target\": ");
                write_json_str(&mut out, &l.target);
                out.push_str(", \"params\": [");
                for (pi, p) in l.params.iter().enumerate() {
                    if pi > 0 {
                        out.push_str(", ");
                    }
                    write_json_str(&mut out, p);
                }
                out.push_str("]}");
            }
            if i + 1 < sorted_labels.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  },\n  \"nodes\": [\n");
        let node_order: BTreeMap<&str, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        for (i, n) in self.nodes.iter().enumerate() {
            out.push_str("    {\"id\": ");
            write_json_str(&mut out, &n.id);
            out.push_str(", \"kind\": ");
            write_json_str(&mut out, &n.kind);
            if n.raw_fields.is_empty() {
                if n.kind == "say" || n.kind == "menu" {
                    if let Some(tk) = n.text_key.as_deref().filter(|s| !s.is_empty()) {
                        out.push_str(", \"text\": ");
                        write_json_str(&mut out, tk);
                    }
                    if n.kind == "say" && !n.secondary.is_empty() {
                        out.push_str(", \"speaker\": ");
                        write_json_str(&mut out, &n.secondary);
                    }
                }
            } else {
                for (k, encoded_val) in &n.raw_fields {
                    out.push_str(", ");
                    write_json_str(&mut out, k);
                    out.push_str(": ");
                    out.push_str(encoded_val);
                }
            }
            out.push_str(&format!(
                ", \"editor_x\": {}, \"editor_y\": {}",
                finite_f32(n.x),
                finite_f32(n.y)
            ));
            if !n.comment.is_empty() {
                out.push_str(", \"comment\": ");
                write_json_str(&mut out, &n.comment);
            }
            out.push('}');
            if i + 1 < self.nodes.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ],\n  \"edges\": [\n");
        let mut export_edges: Vec<&GraphEdge> = self
            .edges
            .iter()
            .filter(|e| matches!(e.from_port, GraphPort::Next | GraphPort::Option(_)))
            .collect();
        export_edges.sort_by(|a, b| {
            let oa = node_order
                .get(a.from.as_str())
                .copied()
                .unwrap_or(usize::MAX);
            let ob = node_order
                .get(b.from.as_str())
                .copied()
                .unwrap_or(usize::MAX);
            let pa = match a.from_port {
                GraphPort::Next => (0usize, 0usize),
                GraphPort::Option(idx) => (1usize, idx),
                GraphPort::Branch(_) => (2usize, 0usize),
            };
            let pb = match b.from_port {
                GraphPort::Next => (0usize, 0usize),
                GraphPort::Option(idx) => (1usize, idx),
                GraphPort::Branch(_) => (2usize, 0usize),
            };
            (oa, a.from.as_str(), pa, a.to.as_str()).cmp(&(ob, b.from.as_str(), pb, b.to.as_str()))
        });
        for (i, e) in export_edges.iter().enumerate() {
            out.push_str("    {\"from\": ");
            write_json_str(&mut out, &e.from);
            out.push_str(", \"from_port\": ");
            match &e.from_port {
                GraphPort::Next => out.push_str("\"next\""),
                GraphPort::Option(_) => out.push_str("\"option\""),
                GraphPort::Branch(_) => unreachable!(),
            }
            out.push_str(", \"to\": ");
            write_json_str(&mut out, &e.to);
            out.push_str(", \"to_port\": \"in\"");
            if matches!(e.from_port, GraphPort::Option(_)) && !e.label.is_empty() {
                out.push_str(", \"label_key\": ");
                write_json_str(&mut out, &e.label);
            }
            for (k, encoded_val) in &e.raw_fields {
                out.push_str(", ");
                write_json_str(&mut out, k);
                out.push_str(": ");
                out.push_str(encoded_val);
            }
            out.push('}');
            if i + 1 < export_edges.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]\n}\n");
        out
    }

    /// Serializes the graph as deterministic `vn-tools`-compilable linear `story.json`,
    /// preserving `labels`, `menu` `options` (including `condition`, `effects`, `target`),
    /// all instruction fields, and editor `editor_x`/`editor_y`/`comment` metadata.
    #[must_use]
    pub fn to_story_json(&self) -> String {
        // 1. Linearize nodes along `Next` chains while preserving original order for
        //    already-linear stories and honoring any rewired `Next` edges.
        let mut next_edge: BTreeMap<&str, &str> = BTreeMap::new();
        let mut incoming_next: BTreeSet<&str> = BTreeSet::new();
        for e in &self.edges {
            if e.from_port == GraphPort::Next && !next_edge.contains_key(e.from.as_str()) {
                next_edge.insert(e.from.as_str(), e.to.as_str());
                incoming_next.insert(e.to.as_str());
            }
        }
        let id_to_node: BTreeMap<&str, &GraphNode> =
            self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut ordered_nodes: Vec<&GraphNode> = Vec::with_capacity(self.nodes.len());
        let mut emitted: BTreeSet<&str> = BTreeSet::new();

        for node in &self.nodes {
            if incoming_next.contains(node.id.as_str()) || emitted.contains(node.id.as_str()) {
                continue;
            }
            let mut cur = Some(node.id.as_str());
            while let Some(nid) = cur {
                if !emitted.insert(nid) {
                    break;
                }
                if let Some(n) = id_to_node.get(nid) {
                    ordered_nodes.push(n);
                }
                cur = next_edge.get(nid).copied();
            }
        }
        for node in &self.nodes {
            if emitted.insert(node.id.as_str()) {
                ordered_nodes.push(node);
            }
        }

        // 2. Collect labels in a deterministic BTreeMap and index node -> label.
        let mut labels_map: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
        for l in &self.labels {
            labels_map.insert(l.name.clone(), (l.target.clone(), l.params.clone()));
        }
        let mut node_to_label: BTreeMap<String, String> = BTreeMap::new();
        for (name, (target, _)) in &labels_map {
            node_to_label
                .entry(target.clone())
                .or_insert_with(|| name.clone());
        }

        // 3. Reconstruct `menu` options in deterministic `Option(idx)` order and
        //    synthesize a target label if an option was rewired to an unlabeled node.
        type MenuOptionExport<'a> = (usize, &'a GraphEdge, Option<String>);
        let mut menu_options: BTreeMap<&str, Vec<MenuOptionExport<'_>>> = BTreeMap::new();
        for (pos, node) in ordered_nodes.iter().enumerate() {
            if node.kind != "menu" {
                continue;
            }
            let next_id = ordered_nodes.get(pos + 1).map(|n| n.id.as_str());
            let mut opts: Vec<(usize, &GraphEdge)> = self
                .edges
                .iter()
                .filter_map(|e| match e.from_port {
                    GraphPort::Option(idx) if e.from == node.id => Some((idx, e)),
                    _ => None,
                })
                .collect();
            opts.sort_by_key(|(idx, _)| *idx);

            let mut resolved = Vec::with_capacity(opts.len());
            for (idx, edge) in opts {
                let raw_target_lbl = edge
                    .raw_fields
                    .get("target_label")
                    .and_then(|raw| parse_json_str("target_label", raw).ok())
                    .and_then(|j| j.as_str().map(ToOwned::to_owned));

                let target_lbl = if let Some(lbl) = raw_target_lbl {
                    if labels_map.get(&lbl).is_some_and(|(t, _)| t == &edge.to) {
                        Some(lbl)
                    } else if let Some(existing) = node_to_label.get(&edge.to) {
                        Some(existing.clone())
                    } else {
                        let synth = synthesize_label(&edge.to, &mut labels_map, &mut node_to_label);
                        Some(synth)
                    }
                } else if next_id == Some(edge.to.as_str()) {
                    None
                } else if let Some(existing) = node_to_label.get(&edge.to) {
                    Some(existing.clone())
                } else {
                    let synth = synthesize_label(&edge.to, &mut labels_map, &mut node_to_label);
                    Some(synth)
                };

                resolved.push((idx, edge, target_lbl));
            }
            menu_options.insert(node.id.as_str(), resolved);
        }

        // 4. Emit deterministic story.json.
        let mut out = String::from("{\n  \"labels\": {\n");
        let label_len = labels_map.len();
        for (i, (name, (target, params))) in labels_map.iter().enumerate() {
            out.push_str("    ");
            write_json_str(&mut out, name);
            out.push_str(": ");
            if params.is_empty() {
                write_json_str(&mut out, target);
            } else {
                out.push_str("{\"target\": ");
                write_json_str(&mut out, target);
                out.push_str(", \"params\": [");
                for (pi, p) in params.iter().enumerate() {
                    if pi > 0 {
                        out.push_str(", ");
                    }
                    write_json_str(&mut out, p);
                }
                out.push_str("]}");
            }
            if i + 1 < label_len {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  },\n  \"nodes\": [\n");
        for (i, n) in ordered_nodes.iter().enumerate() {
            out.push_str("    {\"id\": ");
            write_json_str(&mut out, &n.id);
            out.push_str(", \"kind\": ");
            write_json_str(&mut out, &n.kind);
            if n.raw_fields.is_empty() {
                if n.kind == "say" || n.kind == "menu" {
                    if let Some(tk) = n.text_key.as_deref().filter(|s| !s.is_empty()) {
                        out.push_str(", \"text\": ");
                        write_json_str(&mut out, tk);
                    }
                    if n.kind == "say" && !n.secondary.is_empty() {
                        out.push_str(", \"speaker\": ");
                        write_json_str(&mut out, &n.secondary);
                    }
                }
            } else {
                for (k, encoded_val) in &n.raw_fields {
                    out.push_str(", ");
                    write_json_str(&mut out, k);
                    out.push_str(": ");
                    out.push_str(encoded_val);
                }
            }
            if n.kind == "menu" {
                out.push_str(", \"options\": [");
                if let Some(opts) = menu_options.get(n.id.as_str()) {
                    for (oi, (_, edge, target_lbl)) in opts.iter().enumerate() {
                        if oi > 0 {
                            out.push_str(", ");
                        }
                        out.push_str("{\"label_key\": ");
                        write_json_str(&mut out, &edge.label);
                        if let Some(cond) = edge.raw_fields.get("condition") {
                            out.push_str(", \"condition\": ");
                            out.push_str(cond);
                        }
                        if let Some(effs) = edge.raw_fields.get("effects") {
                            out.push_str(", \"effects\": ");
                            out.push_str(effs);
                        }
                        if let Some(tgt) = target_lbl {
                            out.push_str(", \"target\": ");
                            write_json_str(&mut out, tgt);
                        }
                        out.push('}');
                    }
                }
                out.push(']');
            }
            out.push_str(&format!(
                ", \"editor_x\": {}, \"editor_y\": {}",
                finite_f32(n.x),
                finite_f32(n.y)
            ));
            if !n.comment.is_empty() {
                out.push_str(", \"comment\": ");
                write_json_str(&mut out, &n.comment);
            }
            out.push('}');
            if i + 1 < ordered_nodes.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]\n}\n");
        out
    }

    /// Serializes layout metadata (`x`, `y`, `comment`) as deterministic JSON sorted by node ID.
    #[must_use]
    pub fn export_layout_json(&self) -> String {
        let mut sorted: Vec<&GraphNode> = self.nodes.iter().collect();
        sorted.sort_by(|a, b| a.id.cmp(&b.id));
        let mut out = String::from("{\n  \"nodes\": {\n");
        let len = sorted.len();
        for (i, n) in sorted.iter().enumerate() {
            out.push_str("    ");
            write_json_str(&mut out, &n.id);
            out.push_str(&format!(
                ": {{\"x\": {}, \"y\": {}",
                finite_f32(n.x),
                finite_f32(n.y)
            ));
            if !n.comment.is_empty() {
                out.push_str(", \"comment\": ");
                write_json_str(&mut out, &n.comment);
            }
            out.push('}');
            if i + 1 < len {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  }\n}\n");
        out
    }
}

fn encode_json_str(s: &str) -> String {
    let mut out = String::new();
    write_json_str(&mut out, s);
    out
}

fn encode_json_value(val: &JsonValue) -> String {
    let mut out = String::new();
    write_json_value(&mut out, val);
    out
}

fn write_json_value(out: &mut String, val: &JsonValue) {
    match val {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Number(JsonNumber::Int(i)) => out.push_str(&i.to_string()),
        JsonValue::Number(JsonNumber::UInt(u)) => out.push_str(&u.to_string()),
        JsonValue::Number(JsonNumber::Float(f)) => {
            if f.is_finite() {
                out.push_str(&format!("{f}"));
            } else {
                out.push('0');
            }
        }
        JsonValue::Str(s) => write_json_str(out, s),
        JsonValue::Array(arr) => {
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_json_value(out, &item.value);
            }
            out.push(']');
        }
        JsonValue::Object(map) => {
            out.push('{');
            for (i, (k, entry)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_json_str(out, k);
                out.push_str(": ");
                write_json_value(out, &entry.value.value);
            }
            out.push('}');
        }
    }
}

fn obj_str(obj: &BTreeMap<String, vn_tools::json::SpannedEntry>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|e| e.value.as_str())
        .map(ToOwned::to_owned)
}

fn obj_f32(obj: &BTreeMap<String, vn_tools::json::SpannedEntry>, key: &str) -> Option<f32> {
    obj.get(key).and_then(|e| match e.value.value {
        JsonValue::Number(JsonNumber::Int(i)) => Some(i as f32),
        JsonValue::Number(JsonNumber::UInt(u)) => Some(u as f32),
        JsonValue::Number(JsonNumber::Float(f)) if f.is_finite() => Some(f as f32),
        _ => None,
    })
}

fn extract_node_display(
    kind: &str,
    obj: &BTreeMap<String, vn_tools::json::SpannedEntry>,
) -> (String, String, Option<String>, Vec<String>) {
    match kind {
        "say" => {
            let text = obj_str(obj, "text").unwrap_or_default();
            let speaker = obj_str(obj, "speaker").unwrap_or_default();
            (text.clone(), speaker, Some(text), Vec::new())
        }
        "menu" => {
            let text = obj_str(obj, "text").unwrap_or_default();
            let opts = obj
                .get("options")
                .and_then(|o| o.value.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_object())
                        .map(|o| obj_str(o, "label_key").unwrap_or_default())
                        .collect()
                })
                .unwrap_or_default();
            (text.clone(), "choice".to_string(), Some(text), opts)
        }
        "cue" => (
            obj_str(obj, "asset")
                .or_else(|| obj_str(obj, "cue"))
                .unwrap_or_default(),
            obj_str(obj, "cue_kind").unwrap_or_default(),
            None,
            Vec::new(),
        ),
        "host" => (
            obj_str(obj, "effect").unwrap_or_default(),
            "host".to_string(),
            None,
            Vec::new(),
        ),
        "jump" | "jump_if" | "call" => (
            obj_str(obj, "target").unwrap_or_default(),
            obj_str(obj, "condition").unwrap_or_default(),
            None,
            Vec::new(),
        ),
        "set" | "let" | "add_var" => (
            format!(
                "{} = {}",
                obj_str(obj, "name").unwrap_or_default(),
                obj_str(obj, "expr").unwrap_or_default()
            ),
            kind.to_string(),
            None,
            Vec::new(),
        ),
        "switch" => (
            obj_str(obj, "expr").unwrap_or_default(),
            "switch".to_string(),
            None,
            Vec::new(),
        ),
        "screen" => (
            obj_str(obj, "screen").unwrap_or_default(),
            "screen".to_string(),
            None,
            Vec::new(),
        ),
        "start_minigame" => (
            obj_str(obj, "id").unwrap_or_default(),
            "minigame".to_string(),
            None,
            Vec::new(),
        ),
        _ => (String::new(), kind.to_string(), None, Vec::new()),
    }
}

fn finite_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn synthesize_label(
    target_node: &str,
    labels_map: &mut BTreeMap<String, (String, Vec<String>)>,
    node_to_label: &mut BTreeMap<String, String>,
) -> String {
    let base = format!("__graph_target_{target_node}");
    let mut candidate = base.clone();
    let mut suffix = 1usize;
    while labels_map.contains_key(&candidate) {
        candidate = format!("{base}_{suffix}");
        suffix += 1;
    }
    labels_map.insert(candidate.clone(), (target_node.to_string(), Vec::new()));
    node_to_label.insert(target_node.to_string(), candidate.clone());
    candidate
}
