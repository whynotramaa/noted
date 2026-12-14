use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use omarki_core::{ComponentId, NodeId, NodeKind};
use omarki_memory::{MemoryStore, Scope};
use omarki_rules::RuleSet;

use crate::file::{FileStore, StoreError};
use crate::library::{LibraryItem, LibraryPayload};

/// A folder holding `.omarki` files, `OMARKI.md` rule files, and `.omarki/` (library, memory, taste).
pub struct Workspace {
    pub root: PathBuf,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Workspace {
    pub fn open(root: &Path) -> Result<Workspace, StoreError> {
        std::fs::create_dir_all(root.join(".omarki/library"))?;
        Ok(Workspace {
            root: root.to_path_buf(),
        })
    }

    /// Finds the workspace containing `path` (the nearest ancestor with `.omarki/` or `OMARKI.md`), else its folder.
    pub fn discover(path: &Path) -> Result<Workspace, StoreError> {
        let start = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."))
        };
        let mut cur = Some(start.as_path());
        while let Some(dir) = cur {
            if dir.join(".omarki").is_dir() || dir.join("OMARKI.md").is_file() {
                return Workspace::open(dir);
            }
            cur = dir.parent();
        }
        Workspace::open(&start)
    }

    /// This workspace's stable ID, made once and kept in `.omarki/workspace-id`. Its avatar is
    /// seeded by it, never by the folder name.
    pub fn id(&self) -> String {
        let path = self.root.join(".omarki/workspace-id");
        if let Ok(id) = std::fs::read_to_string(&path)
            && id.trim().starts_with("wsp_")
        {
            return id.trim().to_string();
        }
        let id = format!("wsp_{}", ulid::Ulid::generate());
        let _ = std::fs::write(&path, &id);
        id
    }

    /// The display name: the folder's name.
    pub fn name(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Workspace".into())
    }

    pub fn files(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir()
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "omarki") {
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    pub fn rules(
        &self,
        client: Option<&str>,
        project: Option<&str>,
    ) -> Result<RuleSet, StoreError> {
        let mut chain = Vec::new();
        if let Some(c) = client {
            chain.push(("client", c));
        }
        if let Some(p) = project {
            chain.push(("project", p));
        }
        RuleSet::load(&self.root, &chain).map_err(|e| StoreError::Other(e.to_string()))
    }

    pub fn scope_chain(
        client: Option<&str>,
        project: Option<&str>,
        file: Option<&str>,
    ) -> Vec<Scope> {
        let mut v = vec![Scope::Org];
        if let Some(c) = client {
            v.push(Scope::Client(c.into()));
        }
        if let Some(p) = project {
            v.push(Scope::Project(p.into()));
        }
        if let Some(f) = file {
            v.push(Scope::File(f.into()));
        }
        v
    }

    pub fn memory(&self) -> Result<MemoryStore, StoreError> {
        MemoryStore::open(&self.root.join(".omarki/memory.json"))
            .map_err(|e| StoreError::Other(e.to_string()))
    }

    fn lib_dir(&self) -> PathBuf {
        self.root.join(".omarki/library")
    }

    pub fn save_item(
        &self,
        name: &str,
        tags: Vec<String>,
        description: &str,
        payload: LibraryPayload,
    ) -> Result<LibraryItem, StoreError> {
        self.save_item_sized(name, tags, description, payload, None)
    }

    /// [`Self::save_item`], recording the item's size in the file it came from.
    pub fn save_item_sized(
        &self,
        name: &str,
        tags: Vec<String>,
        description: &str,
        payload: LibraryPayload,
        size: Option<[f32; 2]>,
    ) -> Result<LibraryItem, StoreError> {
        let item = LibraryItem {
            id: NodeId::new().to_string(),
            name: name.into(),
            tags,
            description: description.into(),
            payload,
            saved_ms: now_ms(),
            size,
        };
        let path = self.lib_dir().join(format!("{}.json", item.id));
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&item)?)?;
        std::fs::rename(tmp, path)?;
        Ok(item)
    }

    pub fn items(&self) -> Vec<LibraryItem> {
        let Ok(rd) = std::fs::read_dir(self.lib_dir()) else {
            return vec![];
        };
        let mut v: Vec<LibraryItem> = rd
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub fn item(&self, id: &str) -> Option<LibraryItem> {
        let p = self.lib_dir().join(format!("{id}.json"));
        serde_json::from_slice(&std::fs::read(p).ok()?).ok()
    }

    pub fn search(&self, query: &str) -> Vec<(LibraryItem, f32)> {
        let terms: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let mut out: Vec<(LibraryItem, f32)> = self
            .items()
            .into_iter()
            .map(|it| {
                let name = it.name.to_lowercase();
                let tags = it.tags.join(" ").to_lowercase();
                let desc = it.description.to_lowercase();
                let score = terms
                    .iter()
                    .map(|t| {
                        (name.contains(t) as u8 as f32) * 3.0
                            + (tags.contains(t) as u8 as f32) * 2.0
                            + desc.contains(t) as u8 as f32
                    })
                    .sum::<f32>();
                (it, score)
            })
            .filter(|(_, s)| *s > 0.0 || terms.is_empty())
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        out
    }

    /// Where every component is used across all files in the workspace.
    pub fn component_graph(
        &self,
    ) -> Result<BTreeMap<ComponentId, Vec<(PathBuf, NodeId)>>, StoreError> {
        let mut g: BTreeMap<ComponentId, Vec<(PathBuf, NodeId)>> = BTreeMap::new();
        for f in self.files() {
            let (_, ed) = FileStore::open(&f)?;
            for n in ed.doc.nodes() {
                if let NodeKind::Instance { component, .. } | NodeKind::Repeater { component, .. } =
                    &n.kind
                {
                    g.entry(*component).or_default().push((f.clone(), n.id));
                }
            }
        }
        Ok(g)
    }
}
