//! Blueprint-style Story Graph editor powered by `egui-snarl 0.14.0`, rendering
//! any `story.json` / `graph.json` loaded through `vn_editor_core::GraphDoc`.

use std::collections::BTreeMap;

use egui::{Color32, Pos2, Stroke, Ui};
use egui_snarl::ui::{PinInfo, SnarlStyle, SnarlWidget};
use egui_snarl::{InPin, NodeId, OutPin, Snarl};
use vn_editor_core::{GraphDoc, GraphNode, GraphPort, PlaySession, Workspace};

/// Output pin metadata displayed inside a Story Graph node.
#[derive(Debug, Clone)]
pub struct SnarlStoryNode {
    pub id: String,
    pub kind: String,
    pub primary: String,
    pub secondary: String,
    pub text_preview: Option<String>,
    pub labels: Vec<String>,
    pub out_pins: Vec<(String, Color32)>,
    pub comment: String,
}

/// Persistent UI state for the `egui-snarl` Story Graph tab.
pub struct StoryGraphPanel {
    snarl: Snarl<SnarlStoryNode>,
    loaded_for_project: String,
    style: SnarlStyle,
    jump_request: Option<String>,
    duplicate_request: Option<String>,
    delete_request: Option<String>,
    comment_edits: Vec<(String, String)>,
    wire_events: Vec<WireEvent>,
}

enum WireEvent {
    Connect {
        from_id: String,
        out_idx: usize,
        to_id: String,
    },
    Disconnect {
        from_id: String,
        out_idx: usize,
    },
}

impl Default for StoryGraphPanel {
    fn default() -> Self {
        Self {
            snarl: Snarl::new(),
            loaded_for_project: String::new(),
            style: SnarlStyle::default(),
            jump_request: None,
            duplicate_request: None,
            delete_request: None,
            comment_edits: Vec::new(),
            wire_events: Vec::new(),
        }
    }
}

impl StoryGraphPanel {
    /// Clears cached graph nodes (call when opening a different project).
    pub fn reset(&mut self) {
        self.snarl = Snarl::new();
        self.loaded_for_project.clear();
    }

    /// Rebuilds the `egui-snarl` graph from `GraphDoc` and active locale translations.
    pub fn rebuild_from_workspace(&mut self, ws: &Workspace, active_locale: &str) {
        let mut snarl = Snarl::new();
        let mut id_map: BTreeMap<String, NodeId> = BTreeMap::new();
        let graph = ws.graph();
        let i18n = ws.i18n();
        let def_loc = ws.summary().default_locale.as_str();

        for node in &graph.nodes {
            let labels = graph
                .labels_for(&node.id)
                .into_iter()
                .map(|l| {
                    if l.params.is_empty() {
                        l.name.clone()
                    } else {
                        format!("{}({})", l.name, l.params.join(", "))
                    }
                })
                .collect();

            let text_preview = node.text_key.as_deref().and_then(|k| {
                i18n.get(k, active_locale)
                    .or_else(|| i18n.get(k, def_loc))
                    .map(|s| truncate_chars(s, 48))
            });

            let out_pins = build_out_pins(node, graph);
            let snarl_node = SnarlStoryNode {
                id: node.id.clone(),
                kind: node.kind.clone(),
                primary: node.primary.clone(),
                secondary: node.secondary.clone(),
                text_preview,
                labels,
                out_pins,
                comment: node.comment.clone(),
            };
            let nid = snarl.insert_node(Pos2::new(node.x, node.y), snarl_node);
            id_map.insert(node.id.clone(), nid);
        }

        // Wire edges cleanly matching output pin order.
        let mut out_port_index: BTreeMap<(String, GraphPort), usize> = BTreeMap::new();
        for node in &graph.nodes {
            for (i, port) in list_node_ports(node, graph).into_iter().enumerate() {
                out_port_index.insert((node.id.clone(), port), i);
            }
        }
        for edge in &graph.edges {
            if let (Some(&from_id), Some(&to_id)) = (id_map.get(&edge.from), id_map.get(&edge.to)) {
                let pin_idx = out_port_index
                    .get(&(edge.from.clone(), edge.from_port.clone()))
                    .copied()
                    .unwrap_or(0);
                let out_pin = egui_snarl::OutPinId {
                    node: from_id,
                    output: pin_idx,
                };
                let in_pin = egui_snarl::InPinId {
                    node: to_id,
                    input: 0,
                };
                let _ = snarl.connect(out_pin, in_pin);
            }
        }

        self.snarl = snarl;
        self.loaded_for_project = format!("{}@{}", ws.summary().game_id, active_locale);
    }

    /// Renders the Story Graph toolbar and `egui-snarl` Blueprint canvas.
    ///
    /// Returns `Some(node_id)` when the user clicks "Jump" on a node to jump Play Mode there.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        ws: &mut Workspace,
        play_session: Option<&PlaySession>,
        status_msg: &mut String,
    ) -> Option<String> {
        let active_locale = play_session
            .map(|p| p.active_locale().code().to_string())
            .unwrap_or_else(|| ws.summary().default_locale.clone());
        let key = format!("{}@{active_locale}", ws.summary().game_id);
        if self.loaded_for_project != key {
            self.rebuild_from_workspace(ws, &active_locale);
        }

        // Toolbar.
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ Say").clicked() {
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_say_new".to_string(),
                    kind: "say".to_string(),
                    primary: "story.new_line".to_string(),
                    secondary: String::new(),
                    text_key: Some("story.new_line".to_string()),
                    option_keys: Vec::new(),
                    x: 120.0,
                    y: 120.0,
                    comment: String::new(),
                    raw_fields: BTreeMap::new(),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added Say node '{id}'");
            }
            if ui.button("+ Menu").clicked() {
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_menu_new".to_string(),
                    kind: "menu".to_string(),
                    primary: "story.choice".to_string(),
                    secondary: "choice".to_string(),
                    text_key: Some("story.choice".to_string()),
                    option_keys: vec!["opt.a".to_string(), "opt.b".to_string()],
                    x: 180.0,
                    y: 180.0,
                    comment: String::new(),
                    raw_fields: BTreeMap::new(),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added Menu node '{id}'");
            }
            if ui.button("+ Jump").clicked() {
                let entry = ws.summary().entry_label.clone();
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_jump_new".to_string(),
                    kind: "jump".to_string(),
                    primary: entry.clone(),
                    secondary: String::new(),
                    text_key: None,
                    option_keys: Vec::new(),
                    x: 200.0,
                    y: 160.0,
                    comment: String::new(),
                    raw_fields: BTreeMap::from([("target".to_string(), json_quote(&entry))]),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added Jump node '{id}'");
            }
            if ui.button("+ JumpIf").clicked() {
                let entry = ws.summary().entry_label.clone();
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_jump_if_new".to_string(),
                    kind: "jump_if".to_string(),
                    primary: entry.clone(),
                    secondary: "true".to_string(),
                    text_key: None,
                    option_keys: Vec::new(),
                    x: 220.0,
                    y: 200.0,
                    comment: String::new(),
                    raw_fields: BTreeMap::from([
                        ("condition".to_string(), "\"true\"".to_string()),
                        ("target".to_string(), json_quote(&entry)),
                    ]),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added JumpIf node '{id}'");
            }
            if ui.button("+ Call").clicked() {
                let entry = ws.summary().entry_label.clone();
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_call_new".to_string(),
                    kind: "call".to_string(),
                    primary: entry.clone(),
                    secondary: String::new(),
                    text_key: None,
                    option_keys: Vec::new(),
                    x: 240.0,
                    y: 200.0,
                    comment: String::new(),
                    raw_fields: BTreeMap::from([("target".to_string(), json_quote(&entry))]),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added Call node '{id}'");
            }
            if ui.button("+ Switch").clicked() {
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_switch_new".to_string(),
                    kind: "switch".to_string(),
                    primary: "served_cups".to_string(),
                    secondary: "switch".to_string(),
                    text_key: None,
                    option_keys: Vec::new(),
                    x: 260.0,
                    y: 200.0,
                    comment: String::new(),
                    raw_fields: BTreeMap::from([
                        ("expr".to_string(), "\"served_cups\"".to_string()),
                        ("cases".to_string(), "[]".to_string()),
                    ]),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added Switch node '{id}'");
            }
            if ui.button("+ Rhai").clicked() {
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_rhai_new".to_string(),
                    kind: "host".to_string(),
                    primary: vn_editor_core::STD_RUN_RHAI.to_string(),
                    secondary: "rhai".to_string(),
                    text_key: None,
                    option_keys: Vec::new(),
                    x: 280.0,
                    y: 200.0,
                    comment: "Sandboxed deterministic Rhai script node".to_string(),
                    raw_fields: BTreeMap::from([
                        (
                            "effect".to_string(),
                            format!("\"{}\"", vn_editor_core::STD_RUN_RHAI),
                        ),
                        (
                            "args".to_string(),
                            "{\"code\": \"add_var(\\\"served_cups\\\", 1)\"}".to_string(),
                        ),
                    ]),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added Rhai host node '{id}'");
            }
            if ui.button("+ End").clicked() {
                let id = ws.graph_mut().add_node(GraphNode {
                    id: "n_end_new".to_string(),
                    kind: "end".to_string(),
                    primary: String::new(),
                    secondary: "end".to_string(),
                    text_key: None,
                    option_keys: Vec::new(),
                    x: 240.0,
                    y: 120.0,
                    comment: String::new(),
                    raw_fields: BTreeMap::new(),
                });
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Added End node '{id}'");
            }
            if ui.button("Auto-Layout").clicked() {
                let entry = ws.summary().entry_label.clone();
                ws.graph_mut().auto_layout(&entry);
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = "Story graph auto-laid out".to_string();
            }
            if ui.button("Refresh").clicked() {
                self.rebuild_from_workspace(ws, &active_locale);
            }
            if ui.button("Save graph.json").clicked() {
                let path = ws.root().join(".vn-editor").join("graph-export.json");
                let json = ws.graph().to_graph_json();
                match vn_tools::write_json_atomic(&path, &json) {
                    Ok(()) => *status_msg = format!("Saved graph.json to {}", path.display()),
                    Err(e) => *status_msg = format!("Save failed: {e}"),
                }
            }
            ui.separator();
            ui.label(format!(
                "{} node(s) | {} edge(s) | {} label(s)",
                ws.graph().nodes.len(),
                ws.graph().edges.len(),
                ws.graph().labels.len()
            ));
            let warn_count = ws.graph().warnings.len();
            if warn_count > 0 {
                ui.colored_label(
                    Color32::from_rgb(235, 170, 70),
                    format!("Warnings: {warn_count}"),
                );
            }
        });
        ui.separator();

        let active_node = play_session.and_then(PlaySession::active_node_name);
        self.jump_request = None;
        self.duplicate_request = None;
        self.delete_request = None;
        self.comment_edits.clear();
        self.wire_events.clear();

        let mut viewer = StorySnarlViewer {
            active_node: active_node.as_deref(),
            jump_request: &mut self.jump_request,
            duplicate_request: &mut self.duplicate_request,
            delete_request: &mut self.delete_request,
            comment_edits: &mut self.comment_edits,
            wire_events: &mut self.wire_events,
        };

        SnarlWidget::new()
            .id_salt("marko_story_graph")
            .style(self.style)
            .show(&mut self.snarl, &mut viewer, ui);

        for (id, comment) in self.comment_edits.drain(..) {
            ws.graph_mut().set_node_comment(&id, comment);
        }
        for ev in self.wire_events.drain(..) {
            match ev {
                WireEvent::Connect {
                    from_id,
                    out_idx,
                    to_id,
                } => {
                    let port = if out_idx == 0 {
                        GraphPort::Next
                    } else {
                        GraphPort::Option(out_idx)
                    };
                    ws.graph_mut()
                        .connect_edge(&from_id, port, &to_id, String::new());
                }
                WireEvent::Disconnect { from_id, out_idx } => {
                    let port = if out_idx == 0 {
                        GraphPort::Next
                    } else {
                        GraphPort::Option(out_idx)
                    };
                    ws.graph_mut().disconnect_edge(&from_id, &port);
                }
            }
        }
        if let Some(dup_id) = self.duplicate_request.take() {
            if let Some(orig) = ws.graph().nodes.iter().find(|n| n.id == dup_id).cloned() {
                let mut copy = orig;
                copy.id = format!("{dup_id}_copy");
                copy.x += 48.0;
                copy.y += 48.0;
                let new_id = ws.graph_mut().add_node(copy);
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Duplicated '{dup_id}' -> '{new_id}'");
            }
        }
        if let Some(del_id) = self.delete_request.take() {
            if ws.graph_mut().delete_node(&del_id) {
                self.rebuild_from_workspace(ws, &active_locale);
                *status_msg = format!("Deleted node '{del_id}'");
            }
        }

        self.jump_request.take()
    }
}

struct StorySnarlViewer<'a> {
    active_node: Option<&'a str>,
    jump_request: &'a mut Option<String>,
    duplicate_request: &'a mut Option<String>,
    delete_request: &'a mut Option<String>,
    comment_edits: &'a mut Vec<(String, String)>,
    wire_events: &'a mut Vec<WireEvent>,
}

impl egui_snarl::ui::SnarlViewer<SnarlStoryNode> for StorySnarlViewer<'_> {
    fn title(&mut self, node: &SnarlStoryNode) -> String {
        if node.labels.is_empty() {
            format!("[{}] {}", node.kind, node.id)
        } else {
            format!("{} -> [{}] {}", node.labels.join(", "), node.kind, node.id)
        }
    }

    fn header_frame(
        &mut self,
        mut default: egui::Frame,
        node: NodeId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<SnarlStoryNode>,
    ) -> egui::Frame {
        let data = &snarl[node];
        default.fill = kind_color(&data.kind);
        if self.active_node == Some(data.id.as_str()) {
            default.stroke = Stroke::new(2.5, Color32::from_rgb(100, 235, 130));
        }
        default
    }

    fn node_frame(
        &mut self,
        mut default: egui::Frame,
        node: NodeId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<SnarlStoryNode>,
    ) -> egui::Frame {
        if self.active_node == Some(snarl[node].id.as_str()) {
            default.stroke = Stroke::new(2.5, Color32::from_rgb(100, 235, 130));
        }
        default
    }

    fn inputs(&mut self, _node: &SnarlStoryNode) -> usize {
        1
    }

    fn show_input(
        &mut self,
        _pin: &InPin,
        ui: &mut Ui,
        _snarl: &mut Snarl<SnarlStoryNode>,
    ) -> impl egui_snarl::ui::SnarlPin + 'static {
        ui.label("In");
        PinInfo::circle().with_fill(Color32::from_rgb(225, 225, 235))
    }

    fn outputs(&mut self, node: &SnarlStoryNode) -> usize {
        node.out_pins.len()
    }

    fn show_output(
        &mut self,
        pin: &OutPin,
        ui: &mut Ui,
        snarl: &mut Snarl<SnarlStoryNode>,
    ) -> impl egui_snarl::ui::SnarlPin + 'static {
        let (label, color) = snarl[pin.id.node]
            .out_pins
            .get(pin.id.output)
            .cloned()
            .unwrap_or_else(|| ("Next".to_string(), Color32::WHITE));
        ui.label(label);
        PinInfo::circle().with_fill(color)
    }

    fn has_body(&mut self, _node: &SnarlStoryNode) -> bool {
        true
    }

    fn show_body(
        &mut self,
        node: NodeId,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        ui: &mut Ui,
        snarl: &mut Snarl<SnarlStoryNode>,
    ) {
        let data = &mut snarl[node];
        if !data.secondary.is_empty() {
            ui.monospace(&data.secondary);
        }
        if !data.primary.is_empty() {
            ui.small(&data.primary);
        }
        if let Some(preview) = &data.text_preview {
            ui.label(preview);
        }
        let resp = ui.add(
            egui::TextEdit::singleline(&mut data.comment)
                .hint_text("comment...")
                .desired_width(150.0),
        );
        if resp.changed() {
            self.comment_edits
                .push((data.id.clone(), data.comment.clone()));
        }
        ui.horizontal(|ui| {
            if ui.small_button("Jump").clicked() {
                *self.jump_request = Some(data.id.clone());
            }
            if ui.small_button("Dup").clicked() {
                *self.duplicate_request = Some(data.id.clone());
            }
            if ui.small_button("Delete").clicked() {
                *self.delete_request = Some(data.id.clone());
            }
        });
    }

    fn connect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<SnarlStoryNode>) {
        let from_id = snarl[from.id.node].id.clone();
        let to_id = snarl[to.id.node].id.clone();
        snarl.connect(from.id, to.id);
        self.wire_events.push(WireEvent::Connect {
            from_id,
            out_idx: from.id.output,
            to_id,
        });
    }

    fn disconnect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<SnarlStoryNode>) {
        let from_id = snarl[from.id.node].id.clone();
        snarl.disconnect(from.id, to.id);
        self.wire_events.push(WireEvent::Disconnect {
            from_id,
            out_idx: from.id.output,
        });
    }
}

fn kind_color(kind: &str) -> Color32 {
    match kind {
        "say" => Color32::from_rgb(38, 92, 108),
        "menu" => Color32::from_rgb(122, 86, 30),
        "cue" => Color32::from_rgb(56, 72, 118),
        "host" | "set" | "let" | "add_var" => Color32::from_rgb(92, 56, 120),
        "jump" | "jump_if" | "switch" | "call" => Color32::from_rgb(44, 78, 134),
        "end" | "return" => Color32::from_rgb(120, 44, 52),
        _ => Color32::from_rgb(66, 68, 76),
    }
}

fn list_node_ports(node: &GraphNode, graph: &GraphDoc) -> Vec<GraphPort> {
    let mut ports = Vec::new();
    for edge in &graph.edges {
        if edge.from == node.id && !ports.contains(&edge.from_port) {
            ports.push(edge.from_port.clone());
        }
    }
    if ports.is_empty() && node.kind != "end" && node.kind != "return" {
        ports.push(GraphPort::Next);
    }
    ports
}

fn build_out_pins(node: &GraphNode, graph: &GraphDoc) -> Vec<(String, Color32)> {
    let exec_col = Color32::from_rgb(230, 230, 240);
    let opt_col = Color32::from_rgb(240, 190, 75);
    let branch_col = Color32::from_rgb(90, 185, 245);

    list_node_ports(node, graph)
        .into_iter()
        .map(|port| match port {
            GraphPort::Next => ("Next".to_string(), exec_col),
            GraphPort::Option(i) => {
                let lbl = node
                    .option_keys
                    .get(i)
                    .map(|k| format!("Opt {i}: {k}"))
                    .unwrap_or_else(|| format!("Opt {i}"));
                (lbl, opt_col)
            }
            GraphPort::Branch(name) => (name, branch_col),
        })
        .collect()
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn json_quote(s: &str) -> String {
    let mut out = String::new();
    vn_tools::json::write_json_str(&mut out, s);
    out
}
