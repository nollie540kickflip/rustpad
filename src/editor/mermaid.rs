use std::collections::HashMap;

/// Parsed Mermaid diagram AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MermaidDiagram {
    Flowchart(FlowchartDiagram),
    Sequence(SequenceDiagram),
    Unsupported { kind: String },
}

/// Flow direction for `flowchart` / `graph` diagrams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowDirection {
    TopDown,
    BottomTop,
    LeftRight,
    RightLeft,
}

/// Visual shape of a flowchart node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeShape {
    Rect,
    Rounded,
    Stadium,
    Diamond,
    Circle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowNode {
    pub id: String,
    pub label: String,
    pub shape: NodeShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeStyle {
    SolidArrow,
    DottedArrow,
    ThickArrow,
    SolidLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowEdge {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub style: EdgeStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowSubgraph {
    pub title: String,
    pub node_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowchartDiagram {
    pub direction: FlowDirection,
    pub nodes: Vec<FlowNode>,
    pub edges: Vec<FlowEdge>,
    pub subgraphs: Vec<FlowSubgraph>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Participant {
    pub id: String,
    pub label: String,
    pub is_actor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqArrow {
    SolidArrow,
    DashedArrow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeqMessage {
    pub from: String,
    pub to: String,
    pub label: String,
    pub arrow: SeqArrow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceDiagram {
    pub participants: Vec<Participant>,
    pub messages: Vec<SeqMessage>,
}

/// Parses a Mermaid source block into a `MermaidDiagram`.
pub fn parse_mermaid(source: &str) -> MermaidDiagram {
    let lines: Vec<&str> = source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).trim())
        .filter(|l| !l.is_empty() && !l.starts_with("%%"))
        .collect();

    let Some(&header) = lines.first() else {
        return MermaidDiagram::Unsupported {
            kind: "empty".to_owned(),
        };
    };

    let mut header_tokens = header.split_whitespace();
    let kind = header_tokens.next().unwrap_or("");

    match kind {
        "flowchart" | "graph" => {
            let dir = match header_tokens.next().unwrap_or("TD") {
                "LR" => FlowDirection::LeftRight,
                "RL" => FlowDirection::RightLeft,
                "BT" => FlowDirection::BottomTop,
                _ => FlowDirection::TopDown,
            };
            MermaidDiagram::Flowchart(parse_flowchart(dir, &lines[1..]))
        }
        "sequenceDiagram" => MermaidDiagram::Sequence(parse_sequence(&lines[1..])),
        other => MermaidDiagram::Unsupported {
            kind: other.to_owned(),
        },
    }
}

fn parse_flowchart(direction: FlowDirection, lines: &[&str]) -> FlowchartDiagram {
    let mut nodes: Vec<FlowNode> = Vec::new();
    let mut node_index: HashMap<String, usize> = HashMap::new();
    let mut edges: Vec<FlowEdge> = Vec::new();
    let mut subgraphs: Vec<FlowSubgraph> = Vec::new();
    let mut active_subgraphs: Vec<usize> = Vec::new();

    for &raw_line in lines {
        let line = raw_line.trim_end_matches(';').trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }

        // Skip styling / metadata directives
        if line.starts_with("classDef ")
            || line.starts_with("style ")
            || line.starts_with("class ")
            || line.starts_with("linkStyle ")
            || line.starts_with("click ")
            || line.starts_with("direction ")
        {
            continue;
        }

        if let Some(rest) = line.strip_prefix("subgraph ") {
            let title = parse_subgraph_title(rest.trim());
            let idx = subgraphs.len();
            subgraphs.push(FlowSubgraph {
                title,
                node_ids: Vec::new(),
            });
            active_subgraphs.push(idx);
            continue;
        }

        if line == "end" {
            active_subgraphs.pop();
            continue;
        }

        // Split chained statements like `A --> B --> C`
        let tokens = split_flow_statement(line);
        if tokens.is_empty() {
            continue;
        }

        let mut prev_id: Option<String> = None;
        let mut pending_edge: Option<(EdgeStyle, Option<String>)> = None;

        for token in tokens {
            match token {
                FlowToken::Node(raw_node) => {
                    let parsed = parse_node_spec(&raw_node);
                    if parsed.id.is_empty() {
                        continue;
                    }
                    let id = upsert_node(&mut nodes, &mut node_index, parsed);
                    for &sg_idx in &active_subgraphs {
                        if let Some(sg) = subgraphs.get_mut(sg_idx) {
                            if !sg.node_ids.iter().any(|existing| existing == &id) {
                                sg.node_ids.push(id.clone());
                            }
                        }
                    }

                    if let (Some(from_id), Some((style, label))) =
                        (prev_id.as_ref(), pending_edge.take())
                    {
                        edges.push(FlowEdge {
                            from: from_id.clone(),
                            to: id.clone(),
                            label,
                            style,
                        });
                    }
                    prev_id = Some(id);
                }
                FlowToken::Edge(style, label) => {
                    pending_edge = Some((style, label));
                }
            }
        }
    }

    FlowchartDiagram {
        direction,
        nodes,
        edges,
        subgraphs,
    }
}

fn parse_subgraph_title(raw: &str) -> String {
    // Handles `subgraph id["Title"]` or `subgraph "Title"` or `subgraph Title`
    if let Some(open) = raw.find('[') {
        if let Some(close) = raw.rfind(']') {
            if close > open {
                return unquote_and_unescape(&raw[open + 1..close]);
            }
        }
    }
    unquote_and_unescape(raw)
}

fn upsert_node(
    nodes: &mut Vec<FlowNode>,
    node_index: &mut HashMap<String, usize>,
    parsed: FlowNode,
) -> String {
    if let Some(&idx) = node_index.get(&parsed.id) {
        // Upgrade bare ID placeholder if a full label/shape definition appears later.
        let existing = &mut nodes[idx];
        if existing.label == existing.id && parsed.label != parsed.id {
            existing.label = parsed.label;
            existing.shape = parsed.shape;
        } else if existing.shape == NodeShape::Rect && parsed.shape != NodeShape::Rect {
            existing.shape = parsed.shape;
        }
        return existing.id.clone();
    }

    let id = parsed.id.clone();
    node_index.insert(id.clone(), nodes.len());
    nodes.push(parsed);
    id
}

enum FlowToken {
    Node(String),
    Edge(EdgeStyle, Option<String>),
}

/// Tokenizes a flowchart line into alternating Node specs and Edge connectors,
/// respecting quoted strings and bracketed node definitions.
fn split_flow_statement(line: &str) -> Vec<FlowToken> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut pos = 0usize;
    let mut in_quotes = false;
    let mut bracket_depth: usize = 0;

    while pos < line.len() {
        let rest = &line[pos..];

        if in_quotes {
            if let Some(ch) = rest.chars().next() {
                current.push(ch);
                pos += ch.len_utf8();
                if ch == '"' {
                    in_quotes = false;
                }
            }
            continue;
        }

        if bracket_depth == 0 {
            if let Some((style, label, consumed)) = try_parse_edge_connector(rest) {
                let node_str = current.trim().to_owned();
                if !node_str.is_empty() {
                    tokens.push(FlowToken::Node(node_str));
                }
                current.clear();
                tokens.push(FlowToken::Edge(style, label));
                pos += consumed;
                continue;
            }
        }

        if let Some(ch) = rest.chars().next() {
            match ch {
                '"' => in_quotes = true,
                '[' | '(' | '{' => bracket_depth += 1,
                ']' | ')' | '}' => bracket_depth = bracket_depth.saturating_sub(1),
                _ => {}
            }
            current.push(ch);
            pos += ch.len_utf8();
        } else {
            break;
        }
    }

    let tail = current.trim().to_owned();
    if !tail.is_empty() {
        tokens.push(FlowToken::Node(tail));
    }

    tokens
}

fn try_parse_edge_connector(rest: &str) -> Option<(EdgeStyle, Option<String>, usize)> {
    // Form 1: `-- "label" -->` or `-- label -->`
    if let Some(after_dash) = rest.strip_prefix("-- ") {
        if let Some(arrow_pos) = after_dash.find("-->") {
            let raw_label = after_dash[..arrow_pos].trim();
            if !raw_label.is_empty() {
                let label = unquote_and_unescape(raw_label);
                let consumed = 3 + arrow_pos + 3;
                return Some((EdgeStyle::SolidArrow, Some(label), consumed));
            }
        }
    }

    // Form 2: `-.->`, `==>`, `-->`, `---` optionally followed by `|label|`
    let (style, base_len) = if rest.starts_with("-.->") {
        (EdgeStyle::DottedArrow, 4)
    } else if rest.starts_with("==>") {
        (EdgeStyle::ThickArrow, 3)
    } else if rest.starts_with("-->") {
        (EdgeStyle::SolidArrow, 3)
    } else if rest.starts_with("---") {
        (EdgeStyle::SolidLine, 3)
    } else {
        return None;
    };

    let after = &rest[base_len..];
    let ws_len = after.len() - after.trim_start().len();
    let after_ws = &after[ws_len..];

    if let Some(after_pipe) = after_ws.strip_prefix('|') {
        if let Some(close_pipe) = after_pipe.find('|') {
            let label = unquote_and_unescape(after_pipe[..close_pipe].trim());
            let consumed = base_len + ws_len + 1 + close_pipe + 1;
            return Some((style, Some(label), consumed));
        }
    }

    Some((style, None, base_len))
}

fn parse_node_spec(raw: &str) -> FlowNode {
    let trimmed = raw.trim();
    // Strip optional `:::className` suffix
    let trimmed = trimmed.split(":::").next().unwrap_or(trimmed).trim();

    let delim_pos = trimmed.find(['[', '(', '{']);
    let Some(pos) = delim_pos else {
        return FlowNode {
            id: trimmed.to_owned(),
            label: trimmed.to_owned(),
            shape: NodeShape::Rect,
        };
    };

    let id = trimmed[..pos].trim().to_owned();
    let spec = trimmed[pos..].trim();

    let (shape, inner) = if let Some(s) = spec.strip_prefix("([").and_then(|s| s.strip_suffix("])"))
    {
        (NodeShape::Stadium, s)
    } else if let Some(s) = spec.strip_prefix("((").and_then(|s| s.strip_suffix("))")) {
        (NodeShape::Circle, s)
    } else if let Some(s) = spec.strip_prefix("[(").and_then(|s| s.strip_suffix(")]")) {
        (NodeShape::Rounded, s)
    } else if let Some(s) = spec.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        (NodeShape::Rect, s)
    } else if let Some(s) = spec.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        (NodeShape::Rounded, s)
    } else if let Some(s) = spec.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        (NodeShape::Diamond, s)
    } else {
        (NodeShape::Rect, spec)
    };

    let label = unquote_and_unescape(inner.trim());
    FlowNode {
        label: if label.is_empty() { id.clone() } else { label },
        id,
        shape,
    }
}

fn unquote_and_unescape(raw: &str) -> String {
    let t = raw.trim();
    let unwrapped = t
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(t);
    unwrapped.replace("\\n", "\n")
}

fn parse_sequence(lines: &[&str]) -> SequenceDiagram {
    let mut participants: Vec<Participant> = Vec::new();
    let mut participant_index: HashMap<String, usize> = HashMap::new();
    let mut messages: Vec<SeqMessage> = Vec::new();

    for &raw_line in lines {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("%%")
            || line.starts_with("activate ")
            || line.starts_with("deactivate ")
            || line.starts_with("Note ")
            || line.starts_with("note ")
            || line == "end"
            || line.starts_with("alt ")
            || line.starts_with("else")
            || line.starts_with("opt ")
            || line.starts_with("loop ")
        {
            continue;
        }

        if let Some(rest) = line.strip_prefix("participant ") {
            register_participant(&mut participants, &mut participant_index, rest.trim(), false);
            continue;
        }
        if let Some(rest) = line.strip_prefix("actor ") {
            register_participant(&mut participants, &mut participant_index, rest.trim(), true);
            continue;
        }

        if let Some((from, to, arrow, label)) = parse_sequence_message(line) {
            ensure_participant(&mut participants, &mut participant_index, &from);
            ensure_participant(&mut participants, &mut participant_index, &to);
            messages.push(SeqMessage {
                from,
                to,
                label,
                arrow,
            });
        }
    }

    SequenceDiagram {
        participants,
        messages,
    }
}

fn register_participant(
    participants: &mut Vec<Participant>,
    index: &mut HashMap<String, usize>,
    spec: &str,
    is_actor: bool,
) {
    let (id, label) = if let Some((left, right)) = spec.split_once(" as ") {
        (left.trim().to_owned(), unquote_and_unescape(right.trim()))
    } else {
        let id = spec.trim().to_owned();
        (id.clone(), id)
    };
    if id.is_empty() {
        return;
    }

    if let Some(&idx) = index.get(&id) {
        participants[idx].label = label;
        participants[idx].is_actor = is_actor;
    } else {
        index.insert(id.clone(), participants.len());
        participants.push(Participant {
            id,
            label,
            is_actor,
        });
    }
}

fn ensure_participant(
    participants: &mut Vec<Participant>,
    index: &mut HashMap<String, usize>,
    id: &str,
) {
    if !index.contains_key(id) {
        index.insert(id.to_owned(), participants.len());
        participants.push(Participant {
            id: id.to_owned(),
            label: id.to_owned(),
            is_actor: false,
        });
    }
}

fn parse_sequence_message(line: &str) -> Option<(String, String, SeqArrow, String)> {
    let (arrow_str, arrow_kind) = if line.contains("-->>") {
        ("-->>", SeqArrow::DashedArrow)
    } else if line.contains("->>") {
        ("->>", SeqArrow::SolidArrow)
    } else if line.contains("-->") {
        ("-->", SeqArrow::DashedArrow)
    } else if line.contains("->") {
        ("->", SeqArrow::SolidArrow)
    } else {
        return None;
    };

    let (left, right) = line.split_once(arrow_str)?;
    let from = left.trim().to_owned();
    let (to_part, label_part) = match right.split_once(':') {
        Some((to, lbl)) => (to.trim(), lbl.trim()),
        None => (right.trim(), ""),
    };
    // Strip optional +/- activation shorthand attached to target
    let to = to_part.trim_start_matches(['+', '-']).trim().to_owned();
    if from.is_empty() || to.is_empty() {
        return None;
    }

    Some((from, to, arrow_kind, unquote_and_unescape(label_part)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mermaid_should_parse_flowchart_nodes_shapes_and_edges() {
        let src = r#"
flowchart TD
    %% comment
    Main["src/main.rs\n(起動)"] --> App(EditorApp)
    App -- "分岐" --> Check{条件?}
    Check -->|Yes| Done([完了])
    Check -.-> Retry((再試行))
"#;
        match parse_mermaid(src) {
            MermaidDiagram::Flowchart(fc) => {
                assert_eq!(fc.direction, FlowDirection::TopDown);
                assert_eq!(fc.nodes.len(), 5);
                assert_eq!(fc.nodes[0].label, "src/main.rs\n(起動)");
                assert_eq!(fc.nodes[1].shape, NodeShape::Rounded);
                assert_eq!(fc.nodes[2].shape, NodeShape::Diamond);
                assert_eq!(fc.nodes[3].shape, NodeShape::Stadium);
                assert_eq!(fc.nodes[4].shape, NodeShape::Circle);

                assert_eq!(fc.edges.len(), 4);
                assert_eq!(fc.edges[1].label.as_deref(), Some("分岐"));
                assert_eq!(fc.edges[2].label.as_deref(), Some("Yes"));
                assert_eq!(fc.edges[3].style, EdgeStyle::DottedArrow);
            }
            other => panic!("expected flowchart, got {:?}", other),
        }
    }

    #[test]
    fn parse_mermaid_should_parse_chained_edges_and_subgraphs() {
        let src = r#"
graph LR
    subgraph Core["コア層"]
        A[入力] --> B[処理] --> C[出力]
    end
"#;
        match parse_mermaid(src) {
            MermaidDiagram::Flowchart(fc) => {
                assert_eq!(fc.direction, FlowDirection::LeftRight);
                assert_eq!(fc.nodes.len(), 3);
                assert_eq!(fc.edges.len(), 2);
                assert_eq!(fc.subgraphs.len(), 1);
                assert_eq!(fc.subgraphs[0].title, "コア層");
                assert_eq!(fc.subgraphs[0].node_ids, vec!["A", "B", "C"]);
            }
            other => panic!("expected flowchart, got {:?}", other),
        }
    }

    #[test]
    fn parse_mermaid_should_parse_sequence_diagram() {
        let src = r#"
sequenceDiagram
    actor U as ユーザー
    participant E as Rustpad
    U->>E: ファイルを開く
    E->>E: パース実行
    E-->>U: プレビュー表示
"#;
        match parse_mermaid(src) {
            MermaidDiagram::Sequence(seq) => {
                assert_eq!(seq.participants.len(), 2);
                assert!(seq.participants[0].is_actor);
                assert_eq!(seq.participants[0].label, "ユーザー");
                assert_eq!(seq.messages.len(), 3);
                assert_eq!(seq.messages[0].arrow, SeqArrow::SolidArrow);
                assert_eq!(seq.messages[1].from, "E");
                assert_eq!(seq.messages[1].to, "E");
                assert_eq!(seq.messages[2].arrow, SeqArrow::DashedArrow);
            }
            other => panic!("expected sequence diagram, got {:?}", other),
        }
    }

    #[test]
    fn parse_mermaid_should_return_unsupported_for_unknown_kind() {
        let diag = parse_mermaid("pie\n  \"A\" : 40\n  \"B\" : 60");
        assert_eq!(
            diag,
            MermaidDiagram::Unsupported {
                kind: "pie".to_owned()
            }
        );
    }
}
