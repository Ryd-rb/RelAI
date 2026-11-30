use crate::{hex, join, linked, read, syntax, text};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::Path,
};

const SOURCE_BYTES: usize = 96 * 1024;
const FILE_LIMIT: usize = 120;
const NODE_LIMIT: usize = 3000;
const VIEW_LIMIT: usize = 120;
const EDGE_LIMIT: usize = 512;
pub(crate) const EDGE_KINDS: &[&str] = &[
    "implements",
    "references",
    "defines",
    "relates",
    "depends",
    "evidences",
];

#[derive(Clone, Debug, Serialize)]
struct Node {
    id: String,
    kind: String,
    label: String,
    body: String,
    path: Option<String>,
    digest: Option<String>,
    start: Option<i64>,
    end: Option<i64>,
    origin: String,
    request: Option<String>,
    source_job: Option<String>,
    revision: i64,
    trust: i64,
    human_reviews: i64,
    human_amended: bool,
    actor: Option<String>,
    current_human_verified: bool,
    evidence: Option<String>,
}

impl Node {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            kind: row.get(1)?,
            label: row.get(2)?,
            body: row.get(3)?,
            path: row.get(4)?,
            digest: row.get(5)?,
            start: row.get(6)?,
            end: row.get(7)?,
            origin: row.get(8)?,
            request: row.get(9)?,
            source_job: row.get(10)?,
            revision: row.get(11)?,
            trust: row.get(12)?,
            human_reviews: row.get(13)?,
            human_amended: row.get(14)?,
            actor: row.get(15)?,
            current_human_verified: row.get(16)?,
            evidence: row.get(17)?,
        })
    }
}

const EFFECTIVE_NODES: &str = "
    SELECT n.id,n.kind,n.label,coalesce(r.body,n.body) AS body,n.path,n.digest,
           n.start,n.end,n.origin,n.request,n.source_job,coalesce(r.revision,1) AS revision,
           coalesce(r.trust,n.base_trust) AS trust,coalesce(r.human_reviews,0) AS human_reviews,
           coalesce(r.human_amended,0) AS human_amended,r.actor,
           coalesce(r.current_verified,0) AS current_human_verified,r.evidence
      FROM ontology_current n
      LEFT JOIN ontology_revisions r ON r.project=n.project AND r.node=n.id
       AND r.revision=(SELECT max(v.revision) FROM ontology_revisions v
                       WHERE v.project=n.project AND v.node=n.id)
     WHERE n.project=?1";

fn node(db: &Connection, project: &str, id: &str) -> Result<Option<Node>> {
    Ok(db
        .query_row(
            &format!("{EFFECTIVE_NODES} AND n.id=?2"),
            params![project, id],
            Node::from_row,
        )
        .optional()?)
}

fn clip(text: &str, max_chars: usize) -> &str {
    let end = text
        .char_indices()
        .nth(max_chars)
        .map_or(text.len(), |(n, _)| n);
    &text[..end]
}

fn trim_path_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn source_kind(name: &str) -> Option<(&'static str, Option<&'static str>)> {
    match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "md" | "rst" | "adoc" => Some(("specification", None)),
        "txt" if name.starts_with("docs/") || name.starts_with("spec/") => {
            Some(("specification", None))
        }
        "rs" => Some(("code", Some("rust"))),
        "fluxr" => Some(("code", Some("fluxr"))),
        "py" | "ts" | "tsx" | "js" | "jsx" | "cs" | "go" | "java" | "kt" | "cpp" | "cc" | "c"
        | "h" | "hpp" | "swift" | "rb" | "sql" => Some(("code", None)),
        _ => None,
    }
}

fn candidates(root: &Path) -> (Vec<String>, bool) {
    let mut files = Vec::new();
    let mut pending = VecDeque::from([(String::new(), 0)]);
    let mut entries = 0;
    let mut partial = false;
    while let Some((relative, depth)) = pending.pop_front() {
        let listing = join(root, &relative).and_then(|path| Ok(fs::read_dir(path)?));
        let Ok(listing) = listing else {
            partial = true;
            continue;
        };
        let mut children = Vec::new();
        for entry in listing {
            entries += 1;
            if entries > 4000 {
                return (files, true);
            }
            let Ok(entry) = entry else {
                partial = true;
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.')
                || matches!(
                    name.as_str(),
                    "target"
                        | "node_modules"
                        | "vendor"
                        | "dist"
                        | "build"
                        | "bin"
                        | "obj"
                        | "__pycache__"
                )
            {
                continue;
            }
            let path = if relative.is_empty() {
                name
            } else {
                format!("{relative}/{name}")
            };
            children.push((path, entry.path()));
        }
        children.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        for (path, full) in children {
            let Ok(metadata) = fs::symlink_metadata(full) else {
                partial = true;
                continue;
            };
            if linked(&metadata) {
                continue;
            }
            if metadata.is_dir() {
                if depth < 8 {
                    pending.push_back((path, depth + 1));
                } else {
                    partial = true;
                }
            } else if metadata.is_file() && source_kind(&path).is_some() {
                if metadata.len() > SOURCE_BYTES as u64 {
                    partial = true;
                    continue;
                }
                if files.len() == FILE_LIMIT {
                    return (files, true);
                }
                files.push(path);
            }
        }
    }
    (files, partial)
}

struct Source<'a> {
    path: &'a str,
    digest: &'a str,
    body: &'a str,
    kind: &'a str,
}

impl Source<'_> {
    fn insert(
        &self,
        db: &Connection,
        project: &str,
        label: &str,
        start: usize,
        end: usize,
    ) -> Result<()> {
        let identity = json!([self.path, self.digest, self.kind, start]);
        let id = hex(&serde_json::to_vec(&identity)?);
        let body = self
            .body
            .get(start..end)
            .context("Invalid source boundaries")?;
        db.execute(
            "INSERT INTO ontology_sources(project,id,kind,label,body,path,digest,start,end,origin)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'source')
             ON CONFLICT(project,id) DO UPDATE SET active=1",
            params![
                project,
                id,
                self.kind,
                clip(label, 240),
                body,
                self.path,
                self.digest,
                start,
                end
            ],
        )?;
        Ok(())
    }

    fn index(
        &self,
        db: &Connection,
        project: &str,
        language: Option<&str>,
        limit: usize,
    ) -> Result<usize> {
        if self.kind == "specification" {
            let headings: Vec<_> = self
                .body
                .split_inclusive('\n')
                .scan(0, |offset, line| {
                    let start = *offset;
                    *offset += line.len();
                    Some((start, line))
                })
                .filter_map(|(start, line)| {
                    let heading = line.trim_start();
                    let title = heading.trim_start_matches('#');
                    (heading.len() > title.len()
                        && title.starts_with(' ')
                        && !title.trim().is_empty())
                    .then_some((start, title.trim()))
                })
                .take(33)
                .collect();
            let mut sections = Vec::new();
            if headings.first().is_none_or(|(start, _)| *start != 0) {
                sections.push((0, trim_path_name(self.path)));
            }
            sections.extend(headings);
            let count = sections.len().min(32).min(limit);
            for (index, &(start, title)) in sections.iter().take(count).enumerate() {
                let end = sections
                    .get(index + 1)
                    .map_or(self.body.len(), |(next, _)| *next);
                let body = clip(&self.body[start..end], 1440);
                self.insert(db, project, title, start, start + body.len())?;
            }
            return Ok(count);
        }
        if let Some(language) = language {
            let index = syntax::index(language, self.body)?;
            let symbols = index["symbols"]
                .as_array()
                .context("Expected source symbols")?;
            let mut offsets = BTreeSet::new();
            for entry in symbols.iter().take(48.min(limit)) {
                let Some(start) = entry["start"].as_u64().map(|n| n as usize) else {
                    continue;
                };
                let Some(body) = self.body.get(start..) else {
                    continue;
                };
                let Some(label) = entry["name"].as_str() else {
                    continue;
                };
                if offsets.insert(start) {
                    self.insert(db, project, label, start, start + clip(body, 400).len())?;
                }
            }
            if !offsets.is_empty() {
                return Ok(offsets.len());
            }
        }
        let body = clip(self.body, 720);
        self.insert(db, project, trim_path_name(self.path), 0, body.len())?;
        Ok(1)
    }
}

/// Project reads are bounded independently of captured snapshots. Index versions
/// are keyed by file digest so a review cannot silently verify changed bytes.
pub(crate) fn refresh(db: &Connection, project: &str, root: &Path, force: bool) -> Result<Value> {
    let recent = db
        .query_row(
            "SELECT files,partial FROM ontology_refreshes
             WHERE project=?1 AND refreshed>unixepoch()-30",
            [project],
            |r| Ok(json!({"files":r.get::<_,usize>(0)?,"partial":r.get::<_,bool>(1)?})),
        )
        .optional()?;
    if !force && let Some(recent) = recent {
        return Ok(recent);
    }
    if !root
        .canonicalize()
        .is_ok_and(|actual| actual == root && actual.is_dir())
    {
        db.execute(
            "UPDATE ontology_sources SET active=0 WHERE project=?1 AND origin='source' AND active=1",
            [project],
        )?;
        db.execute("DELETE FROM ontology_refreshes WHERE project=?1", [project])?;
        return Ok(json!({"files":0,"partial":true}));
    }
    let (paths, mut partial) = candidates(root);
    db.execute(
        "UPDATE ontology_sources SET active=0 WHERE project=?1 AND origin='source' AND active=1",
        [project],
    )?;
    let (mut bytes, mut indexed, mut nodes) = (0, 0, 0);
    for path in &paths {
        if nodes == NODE_LIMIT || bytes >= 4 * 1024 * 1024 {
            partial = true;
            break;
        }
        let (kind, language) = source_kind(path).context("Unsupported indexed source")?;
        let source = join(root, path).and_then(|full| {
            let canonical = full.canonicalize()?;
            ensure!(canonical.starts_with(root), "Source leaves project");
            let bytes = read(&canonical)?;
            ensure!(
                full.canonicalize()? == canonical,
                "Source moved during indexing"
            );
            Ok(bytes)
        });
        let Ok(source) = source else {
            partial = true;
            continue;
        };
        if source.len() > SOURCE_BYTES || bytes + source.len() > 4 * 1024 * 1024 {
            partial = true;
            continue;
        }
        let Ok(body) = std::str::from_utf8(&source) else {
            partial = true;
            continue;
        };
        bytes += source.len();
        if body.contains('\0') {
            partial = true;
            continue;
        }
        let digest = hex(&source);
        let source = Source {
            path,
            digest: &digest,
            body,
            kind,
        };
        nodes += source.index(db, project, language, NODE_LIMIT - nodes)?;
        indexed += 1;
    }
    db.execute(
        "INSERT INTO ontology_refreshes VALUES(?1,unixepoch(),?2,?3)
         ON CONFLICT(project) DO UPDATE SET refreshed=excluded.refreshed,
                                           files=excluded.files,partial=excluded.partial",
        params![project, indexed, partial],
    )?;
    db.execute(
        "DELETE FROM ontology_sources AS n WHERE project=?1 AND origin='source' AND active=0
         AND NOT EXISTS(SELECT 1 FROM ontology_revisions r WHERE r.project=n.project AND r.node=n.id)
         AND NOT EXISTS(SELECT 1 FROM ontology_edges e WHERE e.project=n.project AND n.id IN(e.source,e.target))",
        [project],
    )?;
    Ok(json!({"files":indexed,"partial":partial}))
}

fn fold(value: &str) -> String {
    crate::resources::fold(value)
}

fn words(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
}

fn search_terms(text: &str) -> BTreeSet<String> {
    words(clip(text, 12000))
        .filter(|w| (3..=128).contains(&w.len()))
        .map(fold)
        .filter(|w| {
            !matches!(
                w.as_str(),
                "the"
                    | "and"
                    | "for"
                    | "that"
                    | "this"
                    | "with"
                    | "from"
                    | "into"
                    | "you"
                    | "our"
                    | "can"
                    | "are"
                    | "was"
                    | "all"
                    | "has"
                    | "have"
                    | "when"
                    | "what"
                    | "which"
                    | "then"
                    | "also"
                    | "will"
                    | "not"
                    | "one"
                    | "your"
                    | "use"
                    | "next"
                    | "true"
                    | "false"
                    | "type"
                    | "result"
                    | "actions"
                    | "summary"
                    | "message"
                    | "null"
                    | "wait_for"
            )
        })
        .collect()
}

fn recall_nodes(db: &Connection, project: &str, request: &str) -> Result<Vec<Node>> {
    let sql = format!(
        "WITH nodes AS ({EFFECTIVE_NODES}) SELECT * FROM nodes
         WHERE request IS NULL OR request=?2 OR current_human_verified=1
         ORDER BY trust DESC,label,id LIMIT 5500"
    );
    let mut stmt = db.prepare(&sql)?;
    Ok(stmt
        .query_map(params![project, request], Node::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

#[derive(Clone, Debug, Serialize, Eq, Ord, PartialEq, PartialOrd)]
struct Edge {
    from: String,
    to: String,
    kind: String,
    origin: &'static str,
}

fn edge(from: &Node, to: &Node, kind: &str, origin: &'static str) -> Edge {
    Edge {
        from: from.id.clone(),
        to: to.id.clone(),
        kind: kind.to_owned(),
        origin,
    }
}

fn edges(db: &Connection, project: &str, nodes: &[&Node]) -> Result<Vec<Edge>> {
    let mut by_symbol = BTreeMap::<String, Vec<&Node>>::new();
    let mut by_id = BTreeMap::new();
    for &node in nodes {
        by_id.insert(node.id.as_str(), node);
        if node.label.len() >= 3 && words(&node.label).count() == 1 {
            by_symbol.entry(fold(&node.label)).or_default().push(node);
        }
    }
    let mut found = BTreeSet::new();
    let mut stmt = db.prepare(
        "SELECT source,target,kind,hidden FROM ontology_edges WHERE project=?1 ORDER BY source,target,kind",
    )?;
    let mut rows = stmt.query([project])?;
    let mut edited = BTreeSet::new();
    while let Some(row) = rows.next()? {
        let (from, to, kind, hidden): (String, String, String, bool) =
            (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
        if let (Some(source), Some(target)) = (by_id.get(from.as_str()), by_id.get(to.as_str())) {
            if !hidden {
                found.insert(edge(source, target, &kind, "human"));
            }
            edited.insert((from, to, kind));
        }
    }
    let mut stmt = db.prepare(
        "SELECT json_array('entry',p.entry,p.revision),
                json_array('entry',x.value->>'$.term.id',x.value->>'$.term.revision')
         FROM definition_parts p JOIN json_each(p.parts) x
         JOIN entries e ON e.id=p.entry AND e.revision=p.revision
         JOIN dictionary_links l ON l.dictionary=e.dictionary AND l.project=?1 AND l.enabled=1
         WHERE x.value->>'$.term.id' IS NOT NULL AND e.revision=(SELECT max(revision) FROM entries WHERE id=e.id)",
    )?;
    let mut rows = stmt.query([project])?;
    while let Some(row) = rows.next()? {
        let (from, to): (String, String) = (row.get(0)?, row.get(1)?);
        if let (Some(source), Some(target)) = (by_id.get(from.as_str()), by_id.get(to.as_str()))
            && from != to
            && !edited.contains(&(from, to, "defines".to_owned()))
        {
            found.insert(edge(source, target, "defines", "dictionary"));
        }
    }
    for &source in nodes {
        let mentions = search_terms(&source.body);
        for mention in mentions {
            if let Some(targets) = by_symbol.get(&mention) {
                for &target in targets.iter().take(4) {
                    if source.id == target.id {
                        continue;
                    }
                    let (from, to, kind) = match (source.kind.as_str(), target.kind.as_str()) {
                        ("specification", "code") => (target, source, "implements"),
                        ("observation", _) => (source, target, "evidences"),
                        _ => (source, target, "references"),
                    };
                    if !edited.contains(&(from.id.clone(), to.id.clone(), kind.to_owned())) {
                        found.insert(edge(from, to, kind, "inferred"));
                    }
                }
            }
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by_key(|e| e.origin == "inferred");
    found.truncate(EDGE_LIMIT);
    Ok(found)
}

fn node_summary(n: &Node) -> Value {
    json!({"id":n.id,"label":n.label,"kind":n.kind})
}

pub(crate) fn browse(db: &Connection, project: &str, arg: &Value) -> Result<Value> {
    let query = fold(clip(arg["query"].as_str().unwrap_or("").trim(), 200));
    let offset = arg["offset"].as_u64().unwrap_or(0).min(5500) as usize;
    let sql = format!(
        "WITH nodes AS ({EFFECTIVE_NODES}), matches AS (
            SELECT *,row_number() OVER (PARTITION BY kind ORDER BY trust DESC,label,id) AS position
              FROM nodes
             WHERE instr(unicode_fold(label||' '||coalesce(path,'')||' '||substr(body,1,1600)),?2)>0 OR ?2=''
         ) SELECT * FROM matches
         ORDER BY position,kind,trust DESC,label,id LIMIT ?3 OFFSET ?4"
    );
    let mut stmt = db.prepare(&sql)?;
    let mut nodes = stmt
        .query_map(
            params![project, query, VIEW_LIMIT + 1, offset],
            Node::from_row,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = nodes.len() > VIEW_LIMIT;
    nodes.truncate(VIEW_LIMIT);
    let inspected = arg["selected"]
        .as_str()
        .map(|id| node(db, project, id))
        .transpose()?
        .flatten();
    let selected = inspected.as_ref();
    let linked = if let Some(selected) = selected {
        let query = format!(
            "WITH nodes AS ({EFFECTIVE_NODES}) SELECT * FROM nodes WHERE id IN (
              SELECT target FROM ontology_edges WHERE project=?1 AND source=?2 AND hidden=0
              UNION SELECT source FROM ontology_edges WHERE project=?1 AND target=?2 AND hidden=0)
             ORDER BY kind,label,id LIMIT 60"
        );
        let mut stmt = db.prepare(&query)?;
        stmt.query_map(params![project, selected.id], Node::from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let mut visible: BTreeMap<_, _> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    if let Some(selected) = selected {
        visible.insert(&selected.id, selected);
    }
    for neighbour in &linked {
        visible.insert(&neighbour.id, neighbour);
    }
    let visible: Vec<_> = visible.values().copied().collect();
    let links = edges(db, project, &visible)?;
    let incident: Vec<_> = links
        .iter()
        .filter(|e| selected.is_some_and(|s| s.id == e.from || s.id == e.to))
        .collect();
    let choices: Vec<_> = visible
        .iter()
        .map(|n| json!({"label":format!("{} · {}", n.label, n.kind),"value":n.id}))
        .collect();
    let status = db
        .query_row(
            "SELECT files,partial FROM ontology_refreshes WHERE project=?1",
            [project],
            |r| Ok(json!({"files":r.get::<_,usize>(0)?,"partial":r.get::<_,bool>(1)?})),
        )
        .optional()?;
    Ok(json!({
        "scene":{"nodes":visible.iter().map(|n| node_summary(n)).collect::<Vec<_>>(),
                 "edges":links,"selected":selected.map(|n| &n.id)},
        "choices":choices,"selected":selected,"incident":incident,"status":status,
        "has_more":more,"offset":offset
    }))
}

pub(crate) fn recall(db: &Connection, job: &str) -> Result<Value> {
    recall_at(db, job, false)
}

fn recall_at(db: &Connection, job: &str, response_checkpoint: bool) -> Result<Value> {
    let current = db.query_row(
        "SELECT j.project,j.request,r.intent,j.input,j.kind
         FROM jobs j JOIN requests r ON r.id=j.request AND r.revision=j.revision
         WHERE j.id=?1 AND (r.state='open' OR (r.state='completed' AND j.role='workflow_improver'))",
        [job],
        |r| Ok((r.get::<_,String>(0)?, r.get::<_,String>(1)?, r.get::<_,String>(2)?,
                r.get::<_,String>(3)?, r.get::<_,String>(4)?)),
    ).optional()?;
    let Some((project, request, intent, input, kind)) = current else {
        return Ok(Value::Null);
    };
    let mut terms = search_terms(&intent);
    let frame: Value = serde_json::from_str(&input)?;
    for field in [
        "text",
        "task",
        "assignment",
        "original_assignment",
        "payload",
        "review",
        "summary",
        "result",
    ] {
        let value = &frame[field];
        if !value.is_null() {
            terms.extend(search_terms(&value.to_string()));
        }
    }
    let mut statement = db.prepare(
        "SELECT substr(json_extract(receipt,'$.actions'),1,4096)
         FROM jobs WHERE request=?1 AND (id<>?2 OR ?3) AND state='accepted' AND receipt IS NOT NULL
           AND revision=(SELECT revision FROM requests WHERE id=?1)
           AND kind<>'tool' ORDER BY rowid DESC LIMIT 3",
    )?;
    for response in statement.query_map(params![request, job, response_checkpoint], |r| {
        r.get::<_, Option<String>>(0)
    })? {
        if let Some(response) = response? {
            terms.extend(search_terms(&response));
        }
    }
    if terms.is_empty() {
        return Ok(Value::Null);
    }
    let mut checkpoints = db.prepare(
        "SELECT DISTINCT ids.value
         FROM (SELECT c.nodes FROM ontology_checkpoints c JOIN jobs j ON j.id=c.job
               WHERE c.request=?1 ORDER BY j.rowid DESC LIMIT 3) c, json_each(c.nodes) ids",
    )?;
    let prior = checkpoints
        .query_map([&request], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    let nodes = recall_nodes(db, &project, &request)?;
    let mut ranked: Vec<_> = nodes
        .iter()
        .filter_map(|n| {
            let weight = |value: &str| search_terms(value).intersection(&terms).count();
            let rank = 9 * weight(&n.label)
                + 4 * weight(n.path.as_deref().unwrap_or(""))
                + weight(clip(&n.body, 1100));
            (rank > 0).then_some((rank + usize::from(prior.contains(&n.id)), n))
        })
        .collect();
    ranked.sort_by(|(rank_a, a), (rank_b, b)| {
        rank_b
            .cmp(rank_a)
            .then_with(|| b.trust.cmp(&a.trust))
            .then(a.id.cmp(&b.id))
    });
    let selected: Vec<_> = ranked.into_iter().take(12).map(|(_, node)| node).collect();
    if selected.is_empty() {
        return Ok(Value::Null);
    }
    let mut excerpted = selected
        .iter()
        .map(|&n| {
            let mut n = n.clone();
            n.body = clip(&n.body, 700).to_owned();
            n
        })
        .collect::<Vec<_>>();
    while serde_json::to_vec(&excerpted)?.len() > 22 * 1024 {
        excerpted.pop();
    }
    let retained: Vec<_> = selected.into_iter().take(excerpted.len()).collect();
    let mut links = edges(db, &project, &retained)?;
    links.truncate(24);
    Ok(json!({"checkpoint":kind,"nodes":excerpted,"edges":links,
              "scope":"Project evidence for this turn. Verify source and inferred relationships before using them."}))
}

pub(crate) fn checkpoint(db: &Connection, job: &str) -> Result<Value> {
    let active = db
        .query_row(
            "SELECT j.request,j.session FROM jobs j JOIN requests r
           ON r.id=j.request AND r.revision=j.revision
         WHERE j.id=?1 AND j.state='accepted' AND r.state='open'",
            [job],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    if let Some((request, session)) = active {
        let context = recall_at(db, job, true)?;
        let nodes: Vec<_> = context["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|node| node["id"].as_str())
            .collect();
        db.execute(
            "INSERT INTO ontology_checkpoints VALUES(?1,?2,?3,?4)
             ON CONFLICT(request,session) DO UPDATE SET job=excluded.job,nodes=excluded.nodes",
            params![request, session, job, serde_json::to_string(&nodes)?],
        )?;
    }
    Ok(Value::Null)
}

pub(crate) fn record(db: &Connection, job: &str) -> Result<Value> {
    let mut statement = db.prepare(
        "SELECT j.project,j.request,a.id,json_extract(a.payload,'$.summary'),
                json_extract(a.payload,'$.findings')
         FROM actions a JOIN jobs j ON j.id=a.job JOIN requests r ON r.id=j.request
         WHERE j.id=?1 AND j.state='accepted' AND j.revision=r.revision
           AND j.role<>'workflow_improver' AND a.kind='RESULT'
           AND a.state IN ('evidence','closing','accepted','executed')",
    )?;
    let mut rows = statement.query([job])?;
    while let Some(row) = rows.next()? {
        let (project, request, id): (String, String, String) =
            (row.get(0)?, row.get(1)?, row.get(2)?);
        let (label, body): (Option<String>, Option<String>) = (row.get(3)?, row.get(4)?);
        if let Some(body) = body.filter(|s| !s.trim().is_empty()) {
            db.execute(
                "INSERT OR IGNORE INTO ontology_sources(project,id,kind,label,body,origin,request,source_job)
                 VALUES(?1,?2,'observation',?3,?4,'agent response',?5,?6)",
                params![project, id, clip(label.as_deref().unwrap_or("Agent finding"), 240),
                        clip(&body, 3500), request, job],
            )?;
            db.execute(
                "DELETE FROM ontology_sources AS n WHERE project=?1 AND origin='agent response'
                 AND n.id IN (SELECT id FROM ontology_sources WHERE project=?1 AND origin='agent response'
                              ORDER BY rowid DESC LIMIT -1 OFFSET 96)
                 AND NOT EXISTS(SELECT 1 FROM requests r WHERE r.id=n.request AND r.state='open')
                 AND NOT EXISTS(SELECT 1 FROM ontology_revisions v WHERE v.project=n.project AND v.node=n.id)
                 AND NOT EXISTS(SELECT 1 FROM ontology_edges e WHERE e.project=n.project AND n.id IN(e.source,e.target))",
                [&project],
            )?;
        }
    }
    Ok(Value::Null)
}

pub(crate) fn change(
    db: &Connection,
    project: &str,
    arg: &Value,
    job: Option<&str>,
) -> Result<Value> {
    let id = text(&arg["node"])?;
    if let Some(job) = job
        && let Some(receipt) = db
            .query_row(
                "SELECT revision,trust,human_reviews,human_amended
             FROM ontology_revisions WHERE project=?1 AND node=?2 AND source_job=?3",
                params![project, id, job],
                |r| {
                    Ok(
                        json!({"id":id,"revision":r.get::<_,i64>(0)?,"trust":r.get::<_,i64>(1)?,
                          "human_reviews":r.get::<_,i64>(2)?,"human_amended":r.get::<_,bool>(3)?}),
                    )
                },
            )
            .optional()?
    {
        return Ok(receipt);
    }
    let item = node(db, project, id)?.context("Select a current project knowledge node")?;
    ensure!(
        arg["revision"].as_i64() == Some(item.revision),
        "Knowledge node revision changed"
    );
    let operation = text(&arg["op"])?;
    ensure!(
        if job.is_some() {
            operation == "amend"
        } else {
            matches!(operation, "review" | "amend" | "link" | "unlink")
        },
        "Unknown knowledge graph operation"
    );
    let mut body = item.body.clone();
    if operation == "amend" {
        let replacement = text(&arg["body"])?;
        ensure!(
            !replacement.trim().is_empty() && replacement.len() <= 16384,
            "Enter up to 16 KiB of knowledge text"
        );
        ensure!(replacement != body, "The knowledge text is unchanged");
        body = replacement.to_owned();
    }
    if matches!(operation, "link" | "unlink") {
        let target = text(&arg["target"])?;
        let kind = text(&arg["kind"])?;
        ensure!(
            id != target && EDGE_KINDS.contains(&kind),
            "Select a different node and a relationship type"
        );
        let other = node(db, project, target)?.context("Relationship target is unavailable")?;
        let (source, target) = if arg["direction"] == "incoming" {
            (target, id)
        } else {
            (id, target)
        };
        if operation == "unlink" {
            ensure!(
                edges(db, project, &[&item, &other])?
                    .iter()
                    .any(|edge| edge.from == source && edge.to == target && edge.kind == kind),
                "The relationship is unavailable"
            );
        }
        let changed = db.execute(
            "INSERT INTO ontology_edges VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(project,source,target,kind) DO UPDATE SET hidden=excluded.hidden
              WHERE ontology_edges.hidden<>excluded.hidden",
            params![project, source, target, kind, operation == "unlink"],
        )?;
        ensure!(changed == 1, "The relationship is unchanged");
    }
    let human = job.is_none();
    let amendment = human && operation == "amend";
    let delta = match (human, operation) {
        (false, _) => 2,
        (true, "amend") => 15,
        (true, "review") => 10,
        (true, _) => 5,
    };
    let current_verified = match operation {
        "amend" => human,
        "review" => true,
        _ => item.current_human_verified,
    };
    let reviews = item.human_reviews + i64::from(operation == "review");
    let flagged = item.human_amended || amendment;
    let trust = item.trust + delta;
    let revision = item.revision + 1;
    let evidence = if job.is_some() {
        let evidence = text(&arg["evidence"])?;
        ensure!(
            !evidence.trim().is_empty() && evidence.len() <= 4096,
            "Provide a bounded source reference for an agent amendment"
        );
        Some(evidence)
    } else if operation == "amend" {
        None
    } else {
        item.evidence.as_deref()
    };
    db.execute(
        "INSERT INTO ontology_revisions(project,node,revision,body,trust,human_reviews,human_amended,
                                        operation,actor,source_job,current_verified,evidence)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![project,id,revision,body,trust,reviews,flagged,operation,
                if human {"human"} else {"agent"},job,current_verified,evidence],
    )?;
    Ok(
        json!({"id":id,"revision":revision,"trust":trust,"human_reviews":reviews,"human_amended":flagged}),
    )
}
