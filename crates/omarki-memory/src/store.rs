use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use omarki_core::{Braces, Style, StyleKey};
use serde::{Deserialize, Serialize};
use ulid::Ulid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FactId(pub Ulid);

impl fmt::Display for FactId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for FactId {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ulid::from_string(s.trim())
            .map(FactId)
            .map_err(|e| e.to_string())
    }
}

/// Where a fact applies. Retrieval only ever sees the chain it is asked for, so clients never leak into each other.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    Org,
    Client(String),
    Project(String),
    File(String),
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scope::Org => write!(f, "org"),
            Scope::Client(c) => write!(f, "client:{c}"),
            Scope::Project(p) => write!(f, "project:{p}"),
            Scope::File(x) => write!(f, "file:{x}"),
        }
    }
}

impl FromStr for Scope {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.split_once(':') {
            None if s == "org" => Ok(Scope::Org),
            Some(("client", c)) => Ok(Scope::Client(c.into())),
            Some(("project", p)) => Ok(Scope::Project(p.into())),
            Some(("file", f)) => Ok(Scope::File(f.into())),
            _ => Err(format!(
                "bad scope `{s}`: use org, client:<name>, project:<name> or file:<name>"
            )),
        }
    }
}

impl Serialize for Scope {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Scope {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

impl Scope {
    fn rank(&self) -> f32 {
        match self {
            Scope::Org => 0.0,
            Scope::Client(_) => 0.1,
            Scope::Project(_) => 0.2,
            Scope::File(_) => 0.3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    Correction { node: String, detail: String },
    Approval { what: String },
    Rejection { what: String },
    Comment { by: String, text: String },
    Chat { by: String },
    Phone { by: String },
    Inspo { reference: String },
    Manual { by: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Status {
    Proposed,
    Approved,
    Discarded,
    Superseded { by: FactId },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub id: FactId,
    pub text: String,
    pub scope: Scope,
    #[serde(default)]
    pub entities: Vec<String>,
    pub source: Source,
    pub confidence: f32,
    #[serde(flatten)]
    pub status: Status,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub confirmed_ms: u64,
    #[serde(default)]
    pub last_used_ms: u64,
    #[serde(default)]
    pub uses: u32,
    /// Approved facts this one appears to contradict. Approving it supersedes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contradicts: Vec<FactId>,
}

#[derive(Debug, thiserror::Error)]
pub enum MemoryError {
    #[error("no fact {0}")]
    NoFact(FactId),
    #[error("fact {0} is {1}, not proposed")]
    NotProposed(FactId, String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("markdown line {0}: {1}")]
    Markdown(usize, String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryStore {
    pub facts: Vec<Fact>,
    pub half_life_days: f32,
    /// Scopes where proposals from these sources are approved without review.
    #[serde(default)]
    pub auto_approve: BTreeSet<Scope>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl Default for MemoryStore {
    fn default() -> Self {
        MemoryStore {
            facts: vec![],
            half_life_days: 120.0,
            auto_approve: BTreeSet::new(),
            path: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ContextBlock {
    pub text: String,
    pub facts: Vec<(FactId, f32)>,
    pub tokens: usize,
    pub truncated: bool,
}

const NEG: &[&str] = &[
    "hate", "hates", "avoid", "avoids", "never", "no", "dislike", "dislikes", "not", "don't",
    "stop", "dropped", "drop",
];
const POS: &[&str] = &[
    "love", "loves", "like", "likes", "prefer", "prefers", "always", "use", "uses", "want",
    "wants", "keep",
];
const STOP: &[&str] = &[
    "the", "a", "an", "of", "to", "and", "or", "for", "in", "on", "with", "is", "are", "be", "it",
    "this", "that", "over", "than", "our", "we", "they",
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .filter(|w| {
            (w.len() > 1 || w.chars().all(|c| c.is_ascii_digit()))
                && !w.is_empty()
                && !STOP.contains(w)
        })
        .map(str::to_string)
        .collect()
}

fn polarity(ws: &[String]) -> i32 {
    let neg = ws.iter().filter(|w| NEG.contains(&w.as_str())).count() as i32;
    let pos = ws.iter().filter(|w| POS.contains(&w.as_str())).count() as i32;
    (pos - neg).signum()
}

fn content(ws: &[String]) -> BTreeSet<String> {
    ws.iter()
        .filter(|w| !NEG.contains(&w.as_str()) && !POS.contains(&w.as_str()))
        .map(|w| w.trim_end_matches('s').to_string())
        .collect()
}

pub fn estimate_tokens(s: &str) -> usize {
    s.len().div_ceil(4)
}

impl MemoryStore {
    pub fn open(path: &Path) -> Result<MemoryStore, MemoryError> {
        let mut s = if path.exists() {
            serde_json::from_slice(&std::fs::read(path)?)?
        } else {
            MemoryStore::default()
        };
        s.path = Some(path.to_path_buf());
        Ok(s)
    }

    pub fn save(&self) -> Result<(), MemoryError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn get(&self, id: FactId) -> Option<&Fact> {
        self.facts.iter().find(|f| f.id == id)
    }

    fn get_mut(&mut self, id: FactId) -> Result<&mut Fact, MemoryError> {
        self.facts
            .iter_mut()
            .find(|f| f.id == id)
            .ok_or(MemoryError::NoFact(id))
    }

    pub fn inbox(&self) -> Vec<&Fact> {
        self.facts
            .iter()
            .filter(|f| f.status == Status::Proposed)
            .collect()
    }

    fn contradictions(&self, text: &str, scope: &Scope, entities: &[String]) -> Vec<FactId> {
        let ws = words(text);
        let (pol, terms) = (polarity(&ws), content(&ws));
        if pol == 0 {
            return vec![];
        }
        self.facts
            .iter()
            .filter(|f| f.status == Status::Approved && &f.scope == scope)
            .filter(|f| entities.is_empty() || f.entities.iter().any(|e| entities.contains(e)))
            .filter(|f| {
                let fw = words(&f.text);
                let overlap = content(&fw).intersection(&terms).count();
                polarity(&fw) == -pol && overlap * 2 >= terms.len().min(content(&fw).len()).max(1)
            })
            .map(|f| f.id)
            .collect()
    }

    /// Proposes a fact. A duplicate of an approved fact confirms it instead.
    pub fn propose(
        &mut self,
        text: &str,
        scope: Scope,
        entities: Vec<String>,
        source: Source,
        confidence: f32,
        now: u64,
    ) -> FactId {
        let norm = |s: &str| words(s).join(" ");
        if let Some(f) = self.facts.iter_mut().find(|f| {
            f.scope == scope
                && norm(&f.text) == norm(text)
                && matches!(f.status, Status::Approved | Status::Proposed)
        }) {
            f.confidence = (f.confidence + 0.1).min(1.0);
            f.confirmed_ms = now;
            f.updated_ms = now;
            return f.id;
        }
        let contradicts = self.contradictions(text, &scope, &entities);
        let id = FactId(Ulid::generate());
        let auto = self.auto_approve.contains(&scope) && contradicts.is_empty();
        self.facts.push(Fact {
            id,
            text: text.trim().to_string(),
            scope,
            entities: entities.into_iter().map(|e| e.to_lowercase()).collect(),
            source,
            confidence: confidence.clamp(0.0, 1.0),
            status: if auto {
                Status::Approved
            } else {
                Status::Proposed
            },
            created_ms: now,
            updated_ms: now,
            confirmed_ms: now,
            last_used_ms: 0,
            uses: 0,
            contradicts,
        });
        id
    }

    pub fn approve(&mut self, id: FactId, now: u64) -> Result<Vec<FactId>, MemoryError> {
        let f = self.get_mut(id)?;
        if f.status != Status::Proposed {
            return Err(MemoryError::NotProposed(id, format!("{:?}", f.status)));
        }
        f.status = Status::Approved;
        f.updated_ms = now;
        f.confirmed_ms = now;
        let olds = f.contradicts.clone();
        for old in &olds {
            if let Ok(o) = self.get_mut(*old) {
                if o.status == Status::Approved {
                    o.status = Status::Superseded { by: id };
                    o.updated_ms = now;
                }
            }
        }
        Ok(olds)
    }

    pub fn edit(&mut self, id: FactId, text: &str, now: u64) -> Result<(), MemoryError> {
        let f = self.get_mut(id)?;
        f.text = text.trim().to_string();
        f.updated_ms = now;
        Ok(())
    }

    pub fn discard(&mut self, id: FactId, now: u64) -> Result<(), MemoryError> {
        let f = self.get_mut(id)?;
        f.status = Status::Discarded;
        f.updated_ms = now;
        Ok(())
    }

    /// Replaces `old` with a new approved fact ("was A, now B").
    pub fn supersede(
        &mut self,
        old: FactId,
        text: &str,
        source: Source,
        now: u64,
    ) -> Result<FactId, MemoryError> {
        let (scope, entities, confidence) = {
            let o = self.get(old).ok_or(MemoryError::NoFact(old))?;
            (o.scope.clone(), o.entities.clone(), o.confidence.max(0.7))
        };
        let id = FactId(Ulid::generate());
        self.facts.push(Fact {
            id,
            text: text.trim().to_string(),
            scope,
            entities,
            source,
            confidence,
            status: Status::Approved,
            created_ms: now,
            updated_ms: now,
            confirmed_ms: now,
            last_used_ms: 0,
            uses: 0,
            contradicts: vec![old],
        });
        let o = self.get_mut(old)?;
        o.status = Status::Superseded { by: id };
        o.updated_ms = now;
        Ok(id)
    }

    pub fn confirm(&mut self, id: FactId, now: u64) -> Result<(), MemoryError> {
        let f = self.get_mut(id)?;
        f.confirmed_ms = now;
        f.confidence = (f.confidence + 0.05).min(1.0);
        Ok(())
    }

    pub fn effective_confidence(&self, f: &Fact, now: u64) -> f32 {
        let anchor = f.confirmed_ms.max(f.last_used_ms);
        let days = now.saturating_sub(anchor) as f32 / 86_400_000.0;
        f.confidence * 0.5f32.powf(days / self.half_life_days)
    }

    /// Approved facts whose confidence has decayed under `threshold`: candidates for review.
    pub fn stale(&self, now: u64, threshold: f32) -> Vec<&Fact> {
        self.facts
            .iter()
            .filter(|f| {
                f.status == Status::Approved && self.effective_confidence(f, now) < threshold
            })
            .collect()
    }

    /// Hybrid retrieval: keyword overlap, entity match with one hop through co-mentioned entities, scope and confidence.
    pub fn retrieve(
        &self,
        task: &str,
        chain: &[Scope],
        entities: &[String],
        now: u64,
        limit: usize,
    ) -> Vec<(&Fact, f32)> {
        let q: BTreeSet<String> = content(&words(task));
        let ents: BTreeSet<String> = entities.iter().map(|e| e.to_lowercase()).collect();
        let live: Vec<&Fact> = self
            .facts
            .iter()
            .filter(|f| f.status == Status::Approved && chain.contains(&f.scope))
            .collect();
        let mut hop: BTreeMap<String, f32> = BTreeMap::new();
        for f in &live {
            if f.entities.iter().any(|e| ents.contains(e)) {
                for e in &f.entities {
                    if !ents.contains(e) {
                        *hop.entry(e.clone()).or_default() += 0.5;
                    }
                }
            }
        }
        let mut scored: Vec<(&Fact, f32)> = live
            .into_iter()
            .map(|f| {
                let fw = content(&words(&f.text));
                let kw = q.intersection(&fw).count() as f32 / (q.len().max(1) as f32).sqrt();
                let ent: f32 = f
                    .entities
                    .iter()
                    .map(|e| {
                        if ents.contains(e) {
                            1.0
                        } else {
                            hop.get(e).copied().unwrap_or(0.0).min(0.5)
                        }
                    })
                    .sum();
                let ent_kw = f
                    .entities
                    .iter()
                    .filter(|e| q.contains(e.trim_end_matches('s')))
                    .count() as f32
                    * 0.5;
                let relevance = kw + ent + ent_kw;
                let score = if relevance > 0.0 {
                    (relevance + f.scope.rank()) * (0.5 + self.effective_confidence(f, now))
                } else {
                    0.0
                };
                (f, score)
            })
            .filter(|(_, s)| *s > 0.0)
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored.truncate(limit);
        scored
    }

    /// Rules first, then the most relevant memories, within a token budget. Marks returned facts as used.
    pub fn context(
        &mut self,
        task: &str,
        chain: &[Scope],
        entities: &[String],
        rules: &str,
        budget: usize,
        now: u64,
    ) -> ContextBlock {
        let mut text = String::new();
        let mut truncated = false;
        if !rules.trim().is_empty() {
            text.push_str(rules.trim());
            text.push_str("\n\n");
        }
        if estimate_tokens(&text) > budget {
            let keep = budget * 4;
            text.truncate(
                text.char_indices()
                    .nth(keep)
                    .map(|(i, _)| i)
                    .unwrap_or(text.len()),
            );
            truncated = true;
        }
        let picks: Vec<(FactId, f32, String)> = self
            .retrieve(task, chain, entities, now, 50)
            .into_iter()
            .map(|(f, s)| {
                (
                    f.id,
                    s,
                    format!(
                        "- {} ({}, confidence {:.2})\n",
                        f.text,
                        f.scope,
                        self.effective_confidence(f, now)
                    ),
                )
            })
            .collect();
        let mut facts = Vec::new();
        if !picks.is_empty() && !truncated {
            text.push_str("## Team memory\n");
        }
        for (id, score, line) in picks {
            if truncated || estimate_tokens(&text) + estimate_tokens(&line) > budget {
                truncated = true;
                break;
            }
            text.push_str(&line);
            facts.push((id, score));
        }
        for (id, _) in &facts {
            if let Ok(f) = self.get_mut(*id) {
                f.last_used_ms = now;
                f.uses += 1;
            }
        }
        let tokens = estimate_tokens(&text);
        ContextBlock {
            text,
            facts,
            tokens,
            truncated,
        }
    }

    pub fn to_markdown(&self) -> String {
        let mut by_scope: BTreeMap<String, Vec<&Fact>> = BTreeMap::new();
        for f in &self.facts {
            by_scope.entry(f.scope.to_string()).or_default().push(f);
        }
        let mut out = String::from("# Omarki memory\n");
        for (scope, facts) in by_scope {
            out.push_str(&format!("\n## {scope}\n\n"));
            for f in facts {
                let status = match &f.status {
                    Status::Proposed => "proposed".to_string(),
                    Status::Approved => "approved".to_string(),
                    Status::Discarded => "discarded".to_string(),
                    Status::Superseded { by } => format!("superseded-by:{by}"),
                };
                out.push_str(&format!(
                    "- [{status} {:.2}] {} {{id: {}, entities: [{}], source: {}}}\n",
                    f.confidence,
                    f.text.replace('\n', " "),
                    f.id,
                    f.entities.join(", "),
                    serde_json::to_string(&f.source).unwrap_or_default()
                ));
            }
        }
        out
    }

    pub fn import_markdown(&mut self, md: &str, now: u64) -> Result<usize, MemoryError> {
        let mut scope = Scope::Org;
        let mut n = 0;
        for (i, line) in md.lines().enumerate() {
            let line = line.trim();
            if let Some(s) = line.strip_prefix("## ") {
                scope = s
                    .trim()
                    .parse()
                    .map_err(|e| MemoryError::Markdown(i + 1, e))?;
                continue;
            }
            let Some(rest) = line.strip_prefix("- [") else {
                continue;
            };
            let bad = |m: &str| MemoryError::Markdown(i + 1, m.to_string());
            let (head, rest) = rest
                .split_once("] ")
                .ok_or_else(|| bad("expected `[status confidence]`"))?;
            let (status, conf) = head
                .split_once(' ')
                .ok_or_else(|| bad("expected `status confidence`"))?;
            let (text, meta) = match rest.rfind(" {id: ") {
                Some(at) => (&rest[..at], &rest[at + 2..rest.len().saturating_sub(1)]),
                None => (rest, ""),
            };
            let field = |k: &str| -> Option<&str> {
                let start = meta.find(&format!("{k}: "))? + k.len() + 2;
                let tail = &meta[start..];
                Some(match k {
                    "entities" => &tail[1..tail.find(']').unwrap_or(1)],
                    "source" => tail.trim(),
                    _ => tail.split(',').next().unwrap_or("").trim(),
                })
            };
            let id = field("id")
                .and_then(|s| s.parse().ok())
                .unwrap_or(FactId(Ulid::generate()));
            if self.get(id).is_some() {
                continue;
            }
            let entities = field("entities")
                .map(|e| {
                    e.split(',')
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let source = field("source")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or(Source::Manual {
                    by: "import".into(),
                });
            let status = match status {
                "approved" => Status::Approved,
                "discarded" => Status::Discarded,
                s if s.starts_with("superseded-by:") => Status::Superseded {
                    by: s[14..].parse().map_err(|e: String| bad(&e))?,
                },
                _ => Status::Proposed,
            };
            self.facts.push(Fact {
                id,
                text: text.to_string(),
                scope: scope.clone(),
                entities,
                source,
                confidence: conf
                    .parse()
                    .map_err(|_| bad("confidence must be a number"))?,
                status,
                created_ms: now,
                updated_ms: now,
                confirmed_ms: now,
                last_used_ms: 0,
                uses: 0,
                contradicts: vec![],
            });
            n += 1;
        }
        Ok(n)
    }
}

/// Turns a human correction of agent output into proposed lessons, one per changed property.
pub fn lessons_from_correction(subject: &str, before: &Style, after: &Style) -> Vec<String> {
    let mut out = Vec::new();
    for k in StyleKey::ALL {
        let (b, a) = (before.get_css(*k, &Braces), after.get_css(*k, &Braces));
        if a == b {
            continue;
        }
        let prop = k.css_name();
        out.push(match (b, a) {
            (Some(b), Some(a)) => format!("For {subject}, prefer {prop}: {a} over {b}"),
            (None, Some(a)) => format!("For {subject}, set {prop}: {a}"),
            (Some(b), None) => format!("For {subject}, avoid {prop}: {b}"),
            (None, None) => continue,
        });
    }
    out
}
