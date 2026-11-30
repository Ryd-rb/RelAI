use crate::ontology;
use anyhow::{Context, Result};
use rusqlite::Connection;
use serde_json::{Value, json};

const NAVIGATION: &str = "knowledge/navigation";

fn select_event(project: &str, name: &str) -> Value {
    json!({"action":"workspace_select","scope":project,"name":name})
}

fn action(id: &str, label: &str, row: &str, args: Value) -> Value {
    json!({"id":id,"kind":"button","label":label,"row":row,"width":166,
           "event":{"action":"knowledge_action","args":args}})
}

fn page(project: &str, id: &str, label: &str, offset: u64) -> Value {
    json!({"id":id,"kind":"button","label":label,"row":NAVIGATION,"width":116,
           "event":{"action":"knowledge_page","scope":project,"offset":offset}})
}

fn label(id: &str, kind: &str, body: &str) -> Value {
    json!({"id":id,"kind":kind,"label":body})
}

fn detail(id: &str, body: &str, lines: usize) -> Value {
    json!({"id":id,"kind":"detail","value":body,"lines":lines,"role":"body"})
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

pub(crate) fn widgets(
    db: &Connection,
    project: &str,
    state: &Value,
) -> Result<(Vec<Value>, Vec<Value>)> {
    let selection = &state["workspaceSelection"][project];
    let search = &selection["knowledgeQuery"];
    let data = ontology::browse(
        db,
        project,
        &json!({"query":search,"selected":selection["knowledgeNode"],
                "offset":selection["knowledgeOffset"]}),
    )?;
    let choices = data["choices"].as_array().context("Expected graph nodes")?;
    let selected = &data["selected"];
    let mut controls = vec![
        json!({"id":"knowledge/search","kind":"input","label":"Search knowledge, code and specifications",
               "value":text(search),"event":select_event(project,"knowledgeQuery")}),
        action(
            "knowledge/refresh",
            "Refresh source index",
            NAVIGATION,
            json!({"project":project,"op":"refresh"}),
        ),
    ];
    let offset = data["offset"].as_u64().unwrap_or(0);
    if offset > 0 {
        controls.push(page(
            project,
            "knowledge/previous",
            "Previous nodes",
            offset.saturating_sub(120),
        ));
    }
    if data["has_more"] == true {
        controls.push(page(project, "knowledge/next", "Next nodes", offset + 120));
    }
    let status = &data["status"];
    let coverage = match status["files"].as_u64() {
        Some(files) => {
            let partial = if status["partial"] == true {
                " · partial coverage"
            } else {
                ""
            };
            format!("{files} source files indexed{partial}")
        }
        None => "Refresh the index to add source files.".to_owned(),
    };
    controls.push(label("knowledge/coverage", "label", &coverage));
    controls.push(
        json!({"id":format!("{project}/knowledge/scene"),"kind":"graph3d",
                          "label":"Knowledge graph","lines":18,"value":data["scene"],
                          "event":select_event(project,"knowledgeNode")}),
    );
    let mut forms = Vec::new();
    if choices.is_empty() {
        controls.push(label(
            "knowledge/empty",
            "label",
            "No matching knowledge nodes.",
        ));
    } else {
        controls.push(
            json!({"id":"knowledge/node","kind":"list","label":"Browse nodes",
                              "value":selected["id"],"choices":choices,"lines":5,
                              "event":select_event(project,"knowledgeNode")}),
        );
    }
    if let Some(id) = selected["id"].as_str() {
        inspect(
            project,
            id,
            selected,
            &data,
            choices,
            &mut controls,
            &mut forms,
        );
    }
    Ok((controls, forms))
}

fn inspect(
    project: &str,
    id: &str,
    selected: &Value,
    data: &Value,
    choices: &[Value],
    controls: &mut Vec<Value>,
    forms: &mut Vec<Value>,
) {
    controls.push(label(
        "knowledge/selection",
        "heading",
        text(&selected["label"]),
    ));
    let mut trust = format!(
        "{} · {} · Trust {} · Revision {} · Human reviews {}",
        text(&selected["kind"]),
        text(&selected["origin"]),
        selected["trust"],
        selected["revision"],
        selected["human_reviews"]
    );
    if selected["human_amended"] == true {
        trust.push_str(" · Human amendment recorded");
    }
    if selected["current_human_verified"] == true {
        trust.push_str(" · Current text verified by a human");
    }
    if let Some(actor) = selected["actor"].as_str() {
        trust.push_str(" · Last change: ");
        trust.push_str(actor);
    }
    controls.push(label("knowledge/trust", "label", &trust));
    let source = if let Some(path) = selected["path"].as_str() {
        Some(format!(
            "{path} · bytes {}–{} · SHA-256 {}",
            selected["start"],
            selected["end"],
            text(&selected["digest"])
        ))
    } else {
        selected["source_job"]
            .as_str()
            .map(|job| format!("Source turn {job}"))
    };
    if let Some(source) = source {
        controls.push(detail("knowledge/source", &source, 2));
    }
    if let Some(evidence) = selected["evidence"].as_str() {
        controls.push(detail("knowledge/amendment-source", evidence, 2));
    }
    controls.push(action(
        "knowledge/review",
        "Verify node",
        "knowledge/review-actions",
        json!({"project":project,"op":"review","node":id,"revision":selected["revision"]}),
    ));
    controls.push(
        json!({"id":"knowledge/deselect","kind":"button","label":"Clear selection",
                          "row":"knowledge/review-actions","width":150,
                          "event":select_event(project,"knowledgeNode")}),
    );
    forms.push(json!({
        "op":"knowledge_graph","label":"Save node content",
        "fixed":{"node":id,"revision":selected["revision"],"op":"amend"},
        "fields":[{"type":"textarea","name":"body","label":"Node content",
                   "initial":selected["body"],"required":true}]
    }));
    let lines = data["incident"]
        .as_array()
        .into_iter()
        .flatten()
        .take(30)
        .filter_map(|edge| {
            let (direction, neighbour) = if edge["from"] == id {
                ("To", &edge["to"])
            } else {
                ("From", &edge["from"])
            };
            let node = choices.iter().find(|c| c["value"] == *neighbour)?;
            Some(format!(
                "{direction} {} · {} · {}",
                text(&node["label"]),
                text(&edge["kind"]),
                text(&edge["origin"])
            ))
        })
        .collect::<Vec<_>>();
    if !lines.is_empty() {
        controls.push(label(
            "knowledge/relations-title",
            "heading",
            "Relationships",
        ));
        controls.push(detail(
            "knowledge/relationships",
            &lines.join("\n"),
            lines.len().min(7),
        ));
    }
    let targets: Vec<_> = choices.iter().filter(|c| c["value"] != id).collect();
    if !targets.is_empty() {
        forms.push(json!({
            "op":"knowledge_graph","label":"Save relationship",
            "fixed":{"node":id,"revision":selected["revision"]},
            "fields":[
                {"type":"select","name":"op","label":"Relationship action","choices":[
                    {"label":"Add or verify link","value":"link"},{"label":"Remove link","value":"unlink"}]},
                {"type":"select","name":"direction","label":"Direction","choices":[
                    {"label":"From this node","value":"outgoing"},{"label":"To this node","value":"incoming"}]},
                {"type":"select","name":"kind","label":"Relationship type","choices":ontology::EDGE_KINDS},
                {"type":"select","name":"target","label":"Other node","choices":targets}
            ]
        }));
    }
}
