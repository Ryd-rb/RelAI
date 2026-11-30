use fluxr_app_host::App;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Project {
    _temp: tempfile::TempDir,
    app: App,
    root: PathBuf,
    id: Value,
}

impl Project {
    fn open() -> anyhow::Result<Self> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("project");
        fs::create_dir(&root)?;
        fs::write(
            root.join("SPEC.md"),
            "# Price calculation\nUse quote_price for the settlement amount.\n",
        )?;
        fs::write(
            root.join("pricing.rs"),
            "pub fn quote_price(amount: i64) -> i64 { amount + 1 }\n",
        )?;
        fs::write(root.join(".private.md"), "hidden_fixture_sentinel")?;
        let mut app = App::open(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../app"),
            &temp.path().join("state"),
        )?;
        let id = app.invoke("open_project", json!({"root":root}))?["id"].clone();
        Ok(Self {
            _temp: temp,
            app,
            root,
            id,
        })
    }

    fn call(&mut self, export: &str, mut input: Value) -> anyhow::Result<Value> {
        input["project"] = self.id.clone();
        self.app.invoke(export, input)
    }

    fn graph(&mut self, input: Value) -> anyhow::Result<Value> {
        self.call("knowledge_graph", input)
    }

    fn next(&mut self) -> anyhow::Result<Value> {
        for _ in 0..24 {
            let job = self.app.invoke("poll", Value::Null)?;
            if job.is_null() {
                continue;
            }
            if job["local"] == "seal" {
                self.app.invoke("seal", job)?;
            } else {
                return Ok(job);
            }
        }
        anyhow::bail!("Expected a queued delivery")
    }

    fn deliver(&mut self, job: &Value, response: Value) -> anyhow::Result<Value> {
        self.app.invoke(
            "receive",
            json!({"job":job["job"],"attempt":job["attempt"],
            "response":{"message":{"params":{"item":{"text":response.to_string()}}}}}),
        )
    }

    fn submit(&mut self, key: &str, text: &str) -> anyhow::Result<Value> {
        self.call("submit", json!({"key":key,"text":text}))
    }
}

fn lookup(graph: &Value, label: &str) -> Value {
    graph["scene"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["label"] == label)
        .unwrap_or_else(|| panic!("Missing {label}"))
        .clone()
}

fn turn_input(job: &Value) -> Value {
    let steps = job["transport"]["steps"].as_array().unwrap();
    let turn = steps
        .iter()
        .find(|step| step["send"]["method"] == "turn/start")
        .unwrap();
    serde_json::from_str(turn["send"]["params"]["input"][0]["text"].as_str().unwrap()).unwrap()
}

fn intake(prompt: &str, action: Value, next: &str) -> Value {
    json!({"version":1,"actions":[action],"next":next,"dispositions":[
      {"start":0,"end":prompt.len(),"attachment":null,"disposition":"Handle the request."}]})
}

#[test]
fn specification_to_code_links_are_editable_and_source_revisions_are_pinned() -> anyhow::Result<()>
{
    let mut p = Project::open()?;
    p.graph(json!({"op":"refresh"}))?;
    let graph = p.graph(json!({"op":"browse","query":"quote_price"}))?;
    let code = lookup(&graph, "quote_price");
    let spec = lookup(&graph, "Price calculation");
    assert_eq!(code["kind"], "code");
    assert_eq!(spec["kind"], "specification");
    assert!(graph["scene"]["edges"].as_array().unwrap().iter().any(|e| {
        e["from"] == code["id"]
            && e["to"] == spec["id"]
            && e["kind"] == "implements"
            && e["origin"] == "inferred"
    }));
    assert!(
        p.graph(json!({"op":"browse","query":"hidden_fixture_sentinel"}))?["choices"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let verified = p.graph(json!({"op":"review","node":code["id"],"revision":1}))?;
    assert_eq!(verified["trust"], 20);
    assert_eq!(verified["human_reviews"], 1);
    let unchanged =
        p.graph(json!({"op":"amend","node":code["id"],"revision":1,"body":"Stale attempt"}));
    assert!(
        unchanged
            .unwrap_err()
            .to_string()
            .contains("revision changed")
    );
    let edited = p.graph(
        json!({"op":"amend","node":code["id"],"revision":verified["revision"],
                               "body":"Verified quote_price implementation."}),
    )?;
    assert_eq!(edited["trust"], 35);
    assert_eq!(edited["human_amended"], true);
    let link = p.graph(
        json!({"op":"link","node":code["id"],"revision":edited["revision"],
        "target":spec["id"],"kind":"depends"}),
    )?;
    let with_link =
        p.graph(json!({"op":"browse","selected":code["id"],"query":"unmatched text"}))?;
    assert_eq!(with_link["selected"]["id"], code["id"]);
    assert!(
        with_link["incident"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| { e["to"] == spec["id"] && e["kind"] == "depends" && e["origin"] == "human" })
    );
    p.graph(
        json!({"op":"unlink","node":code["id"],"revision":link["revision"],
                   "target":spec["id"],"kind":"implements"}),
    )?;
    let without = p.graph(json!({"op":"browse","selected":code["id"],"query":"quote_price"}))?;
    assert!(
        !without["incident"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "implements")
    );
    fs::write(
        p.root.join("pricing.rs"),
        "pub fn quote_price(amount: i64) -> i64 { amount + 2 }\n",
    )?;
    p.graph(json!({"op":"refresh"}))?;
    let fresh = p.graph(json!({"op":"browse","selected":code["id"],"query":"quote_price"}))?;
    assert!(fresh["selected"].is_null());
    let latest = lookup(&fresh, "quote_price");
    assert_ne!(latest["id"], code["id"]);
    let latest = p.graph(json!({"op":"browse","selected":latest["id"]}))?;
    assert_eq!(latest["selected"]["trust"], 10);
    assert_eq!(latest["selected"]["current_human_verified"], false);
    Ok(())
}

#[test]
fn agent_amendments_are_request_scoped_idempotent_and_recalled_on_continuation()
-> anyhow::Result<()> {
    let mut p = Project::open()?;
    let prompt = "Verify quote_price settlement";
    p.submit("verify", prompt)?;
    let first = p.next()?;
    let input = turn_input(&first);
    let evidence = &input["knowledge_context"];
    let code = evidence["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["label"] == "quote_price")
        .unwrap()
        .clone();
    assert_eq!(code["path"], "pricing.rs");
    assert!(
        evidence["edges"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "implements")
    );
    let tool = json!({"type":"RUN_TOOL","summary":"Correct pricing evidence.","tool":"knowledge.amend",
        "arguments_json":json!({"node":code["id"],"revision":code["revision"],
            "body":"quote_price adds one unit to the submitted amount.",
            "evidence":"pricing.rs at the sealed digest"}).to_string()});
    p.deliver(&first, intake(prompt, tool, "wait_for"))?;
    let db = rusqlite::Connection::open(p._temp.path().join("state/state.sqlite3"))?;
    let checkpoint: String = db.query_row(
        "SELECT nodes FROM ontology_checkpoints WHERE job=?1",
        [first["job"].as_str().unwrap()],
        |row| row.get(0),
    )?;
    assert!(checkpoint.contains(code["id"].as_str().unwrap()));
    let local = p.next()?;
    assert_eq!(local["local"], "chat_knowledge_amend");
    let amendment = p
        .app
        .invoke("chat_knowledge_amend", local["arguments"].clone())?;
    assert_eq!(amendment["trust"], 12);
    assert_eq!(amendment["human_amended"], false);
    assert_eq!(
        p.app
            .invoke("chat_knowledge_amend", local["arguments"].clone())?,
        amendment
    );
    p.app.invoke(
        "tool_done",
        json!({"job":local["job"],"state":local["state"],"result":amendment}),
    )?;
    let continuation = p.next()?;
    let context = turn_input(&continuation)["knowledge_context"].clone();
    assert_eq!(context["checkpoint"], "message");
    assert!(context["nodes"].as_array().unwrap().iter().any(|n| {
        n["id"] == code["id"]
            && n["trust"] == 12
            && n["actor"] == "agent"
            && n["evidence"] == "pricing.rs at the sealed digest"
    }));
    let result = json!({"type":"RESULT","summary":"Verified pricing finding.","result_kind":"final",
        "findings":"quote_price completes the settlement check.","evidence":[],"outcome":null});
    p.deliver(
        &continuation,
        json!({"version":1,"actions":[result],"next":"complete_when"}),
    )?;
    let remaining: usize =
        db.query_row("SELECT count(*) FROM ontology_checkpoints", [], |row| {
            row.get(0)
        })?;
    assert_eq!(remaining, 0);
    let improvement = p.next()?;
    let recall = turn_input(&improvement)["knowledge_context"].clone();
    assert!(
        recall["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["kind"] == "observation")
    );
    Ok(())
}

#[test]
fn subagents_receive_project_knowledge_in_their_sealed_assignment() -> anyhow::Result<()> {
    let mut p = Project::open()?;
    let prompt = "Investigate the settlement code";
    p.submit("inspect", prompt)?;
    let first = p.next()?;
    let task = json!({"type":"TASK","summary":"Inspect quote_price.","role":"investigator",
        "assignment":"Find quote_price and confirm it follows the specification.",
        "deliverable":"Pricing report","criterion":"Cite quote_price","constraints":[],"targets":[],
        "attachments":[],"prerequisites":[],"sources":[],"skills":[]});
    p.deliver(&first, intake(prompt, task, "wait_for"))?;
    let worker = p.next()?;
    let input = turn_input(&worker);
    assert_eq!(input["role"], "investigator");
    assert!(
        input["knowledge_context"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["label"] == "quote_price")
    );
    Ok(())
}

#[test]
fn an_observation_needs_current_human_verification_for_cross_request_recall() -> anyhow::Result<()>
{
    let mut p = Project::open()?;
    let prompt = "Document observatory_marker";
    p.submit("first", prompt)?;
    let first = p.next()?;
    let final_result = |summary: &str, body: &str| {
        json!({
            "type":"RESULT","summary":summary,"result_kind":"final",
            "findings":body,"evidence":[],"outcome":null
        })
    };
    p.deliver(
        &first,
        intake(
            prompt,
            final_result("Observatory finding.", "observatory_marker is visible."),
            "complete_when",
        ),
    )?;
    let graph = p.graph(json!({"op":"browse","query":"observatory_marker"}))?;
    let observation = lookup(&graph, "Observatory finding.");
    let code = lookup(
        &p.graph(json!({"op":"browse","query":"quote_price"}))?,
        "quote_price",
    );
    let linked = p.graph(json!({"op":"link","node":observation["id"],"revision":1,
                               "target":code["id"],"kind":"relates"}))?;
    assert_eq!(linked["human_amended"], false);
    let recalled = |job: &Value| {
        turn_input(job)["knowledge_context"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|n| n["id"] == observation["id"])
    };
    p.submit("second", prompt)?;
    let second = p.next()?;
    assert!(
        !recalled(&second),
        "A link edit cannot approve the whole observation"
    );
    p.deliver(
        &second,
        intake(
            prompt,
            final_result("Follow-up.", "No additional evidence."),
            "complete_when",
        ),
    )?;

    let verified =
        p.graph(json!({"op":"review","node":observation["id"],"revision":linked["revision"]}))?;
    p.submit("third", prompt)?;
    let third = p.next()?;
    assert!(
        recalled(&third),
        "The current human-reviewed observation is available for recall"
    );
    let correction = json!({"type":"RUN_TOOL","summary":"Correct the finding.","tool":"knowledge.amend",
                            "arguments_json":json!({"node":observation["id"],"revision":verified["revision"],
                                "body":"observatory_marker requires a fresh measurement.",
                                "evidence":"Current project inspection."}).to_string()});
    p.deliver(&third, intake(prompt, correction, "wait_for"))?;
    let tool = p.next()?;
    let receipt = p
        .app
        .invoke("chat_knowledge_amend", tool["arguments"].clone())?;
    p.app.invoke(
        "tool_done",
        json!({"job":tool["job"],"state":tool["state"],"result":receipt}),
    )?;
    let continuation = p.next()?;
    assert!(
        !recalled(&continuation),
        "An agent correction supersedes the earlier approval"
    );
    let item = p.graph(json!({"op":"browse","selected":observation["id"]}))?;
    assert_eq!(item["selected"]["human_reviews"], 1);
    assert_eq!(item["selected"]["current_human_verified"], false);
    Ok(())
}
