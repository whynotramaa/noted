use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use omarki_agent::{Access, Grants, Session, serve_stdio};
use omarki_core::{Author, Doc, Editor, Node, NodeId, NodeKind, build};
use omarki_html::{ExportOptions, from_html, react_component, to_html, tokens_css};
use omarki_layout::{ApproxText, responsive_sweep};
use omarki_memory::FactId;
use omarki_store::library::LibraryPayload;
use omarki_store::workspace::now_ms;
use omarki_store::{FileStore, Workspace};

#[derive(Parser)]
#[command(
    name = "omarki",
    version,
    about = "Omarki Studio from the command line"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args, Clone, Default)]
struct ScopeArgs {
    #[arg(long)]
    client: Option<String>,
    #[arg(long)]
    project: Option<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a workspace with an OMARKI.md starter.
    Init { dir: Option<PathBuf> },
    /// Create a new .omarki file with one page.
    New {
        file: PathBuf,
        #[arg(long, default_value = "Page 1")]
        page: String,
    },
    /// Print the node tree.
    Tree {
        file: PathBuf,
        #[arg(long, default_value_t = 6)]
        depth: usize,
    },
    /// Import an HTML file as a new page (or under --parent).
    Import {
        file: PathBuf,
        html: PathBuf,
        #[arg(long)]
        parent: Option<String>,
    },
    /// Export a page or frame as html, react or tokens.
    Export {
        file: PathBuf,
        #[arg(long)]
        root: Option<String>,
        #[arg(long, default_value = "html")]
        format: String,
        #[arg(long, short, default_value = "out")]
        out: PathBuf,
    },
    /// Lint against workspace rules. Exits non-zero on hard violations, for CI.
    Lint {
        files: Vec<PathBuf>,
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        json: bool,
    },
    /// Run the MCP server on stdio for one file.
    Mcp {
        file: PathBuf,
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, default_value = "agent")]
        agent: String,
        #[arg(long)]
        role: Option<String>,
        #[arg(long)]
        read_only: bool,
        /// Limit writes to these node ids (comma separated).
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Grants: library, memory, export (comma separated).
        #[arg(long, value_delimiter = ',')]
        grant: Vec<String>,
    },
    /// Review learned memory.
    Memory {
        #[command(subcommand)]
        cmd: MemoryCmd,
        #[arg(long, global = true)]
        workspace: Option<PathBuf>,
    },
    /// History of a file.
    History {
        file: PathBuf,
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
    /// Revert everything an agent did in the last N minutes.
    RevertAgent {
        file: PathBuf,
        agent: String,
        #[arg(long, default_value_t = 60)]
        minutes: u64,
        #[arg(long, default_value = "cli")]
        by: String,
    },
    /// Lay out a page across widths and report overflowing children.
    Sweep {
        file: PathBuf,
        #[arg(long)]
        root: Option<String>,
        #[arg(long, value_delimiter = ',', default_value = "320,390,768,1024,1440")]
        widths: Vec<f32>,
    },
    /// Copy a library item's code into a repo, shadcn style.
    Add {
        name: String,
        #[arg(long, default_value = "src/components")]
        to: PathBuf,
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// List the workspace library.
    Library {
        #[arg(long)]
        workspace: Option<PathBuf>,
        query: Option<String>,
    },
}

#[derive(Subcommand)]
enum MemoryCmd {
    /// Proposals waiting for review.
    Inbox,
    Approve {
        id: String,
    },
    Discard {
        id: String,
    },
    Edit {
        id: String,
        text: String,
    },
    /// Facts whose confidence has decayed.
    Stale,
    /// Export all memory as markdown.
    Export,
    /// Import memory from markdown.
    Import {
        path: PathBuf,
    },
}

const STARTER: &str = r#"# Workspace rules

These apply to every client and project in this workspace. Add more specific
rules in clients/<name>/OMARKI.md and projects/<name>/OMARKI.md.

Write interface copy in sentence case.

```omarki-rules
no-raw-hex = true
spacing-grid = 8
icon-set = "rune"
avatar = "inkfolk"
avatar-styles = ["folk", "ink"]
no-absolute-in-flex = "warn"
min-contrast = 4.5
min-tap-target = 44
```
"#;

fn open(file: &Path) -> Result<(FileStore, Editor)> {
    FileStore::open(file).with_context(|| format!("opening {}", file.display()))
}

fn pick_root(doc: &Doc, root: Option<&str>) -> Result<NodeId> {
    match root {
        None => doc
            .pages()
            .first()
            .copied()
            .ok_or_else(|| anyhow!("file has no pages")),
        Some(r) => match r.parse::<NodeId>() {
            Ok(id) if doc.node(id).is_some() => Ok(id),
            _ => doc
                .find_by_name(r)
                .first()
                .copied()
                .ok_or_else(|| anyhow!("no node with id or name `{r}`")),
        },
    }
}

fn print_tree(doc: &Doc, id: NodeId, depth: usize, max: usize) {
    let Some(n) = doc.node(id) else { return };
    let text = n
        .kind
        .text()
        .map(|t| format!(" \"{}\"", t.chars().take(40).collect::<String>()))
        .unwrap_or_default();
    let role = n
        .role
        .map(|r| {
            format!(
                " [{}]",
                serde_json::to_value(r).unwrap().as_str().unwrap_or("")
            )
        })
        .unwrap_or_default();
    println!(
        "{}{} {} ({}){role}{text}",
        "  ".repeat(depth),
        n.kind.name(),
        n.name,
        n.id
    );
    if depth < max {
        for c in doc.children(Some(id)) {
            print_tree(doc, c, depth + 1, max);
        }
    }
}

fn scope_names(scope: &ScopeArgs) -> (Option<&str>, Option<&str>) {
    (scope.client.as_deref(), scope.project.as_deref())
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.cmd {
        Cmd::Init { dir } => {
            let dir = dir.unwrap_or_else(|| PathBuf::from("."));
            Workspace::open(&dir)?;
            let rules = dir.join("OMARKI.md");
            if !rules.exists() {
                std::fs::write(&rules, STARTER)?;
            }
            println!("workspace ready at {}", dir.display());
        }
        Cmd::New { file, page } => {
            let mut doc = Doc::new(
                file.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
            );
            let p = Node::new(NodeKind::Page, page);
            let op = build::insert(&doc, None, None, vec![p]);
            doc.apply(&op).map_err(|e| anyhow!("{e}"))?;
            FileStore::create(&file, &doc)?;
            println!("created {}", file.display());
        }
        Cmd::Tree { file, depth } => {
            let (_, ed) = open(&file)?;
            for p in ed.doc.pages() {
                print_tree(&ed.doc, p, 0, depth);
            }
        }
        Cmd::Import { file, html, parent } => {
            let (mut store, mut ed) = open(&file)?;
            let text = std::fs::read_to_string(&html)?;
            let parent = parent.map(|p| pick_root(&ed.doc, Some(&p))).transpose()?;
            let r = from_html(&text, &ed.doc);
            for w in &r.warnings {
                eprintln!("warning: {w}");
            }
            let mut ops: Vec<omarki_core::Op> = r
                .tokens
                .collections
                .iter()
                .filter(|(n, _)| !ed.doc.tokens.collections.contains_key(*n))
                .map(|(n, c)| omarki_core::Op::SetCollection {
                    name: n.clone(),
                    collection: Some(c.clone()),
                })
                .collect();
            ops.extend(
                r.breakpoints
                    .iter()
                    .map(|(n, w)| omarki_core::Op::SetBreakpoint {
                        name: n.clone(),
                        max_width: Some(*w),
                    }),
            );
            let count = r.nodes.len();
            ops.push(r.into_op(&ed.doc, parent, None));
            ed.transact(Author::human("cli"), "import html", ops)
                .map_err(|e| anyhow!("{e}"))?;
            store.sync(&ed)?;
            println!("imported {count} nodes");
        }
        Cmd::Export {
            file,
            root,
            format,
            out,
        } => {
            let (_, ed) = open(&file)?;
            let root = pick_root(&ed.doc, root.as_deref())?;
            std::fs::create_dir_all(&out)?;
            match format.as_str() {
                "html" => {
                    let b = to_html(
                        &ed.doc,
                        root,
                        &ExportOptions {
                            keep_ids: false,
                            ..Default::default()
                        },
                    )
                    .ok_or_else(|| anyhow!("cannot export"))?;
                    std::fs::write(out.join("index.html"), b.html)?;
                }
                "react" => {
                    let (name, jsx, css) =
                        react_component(&ed.doc, root).ok_or_else(|| anyhow!("cannot export"))?;
                    std::fs::write(out.join(&name), jsx)?;
                    std::fs::write(out.join(name.replace(".jsx", ".css")), css)?;
                }
                "tokens" => {
                    std::fs::write(
                        out.join("tokens.json"),
                        serde_json::to_string_pretty(&ed.doc.tokens.to_w3c())?,
                    )?;
                    std::fs::write(out.join("tokens.css"), tokens_css(&ed.doc))?;
                }
                other => bail!("unknown format `{other}`: use html, react or tokens"),
            }
            println!("wrote {}", out.display());
        }
        Cmd::Lint { files, scope, json } => {
            let mut hard = 0;
            let mut all = Vec::new();
            for f in &files {
                let ws = Workspace::discover(f)?;
                let (c, p) = scope_names(&scope);
                let rules = ws.rules(c, p)?;
                let (_, ed) = open(f)?;
                for v in rules.lint(&ed.doc, None) {
                    if v.hard {
                        hard += 1;
                    }
                    let name = v
                        .node
                        .and_then(|n| ed.doc.node(n))
                        .map(|n| n.name.clone())
                        .unwrap_or_default();
                    all.push(serde_json::json!({"file": f, "node": v.node, "name": name, "rule": v.rule, "message": v.message, "error": v.hard}));
                }
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&all)?);
            } else {
                for v in &all {
                    let level = if v["error"] == true { "error" } else { "warn" };
                    println!(
                        "{level} {} {}: [{}] {}",
                        v["file"].as_str().unwrap_or(""),
                        v["name"].as_str().unwrap_or(""),
                        v["rule"].as_str().unwrap_or(""),
                        v["message"].as_str().unwrap_or("")
                    );
                }
                println!("{} issue(s), {hard} error(s)", all.len());
            }
            return Ok(if hard > 0 {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            });
        }
        Cmd::Mcp {
            file,
            scope,
            agent,
            role,
            read_only,
            only,
            grant,
        } => {
            let ws = Workspace::discover(&file)?;
            let (store, ed) = open(&file)?;
            let (c, p) = scope_names(&scope);
            let mut sess = Session::new(
                Doc::new("placeholder"),
                Author::agent(agent, role.as_deref()),
            );
            sess.editor = ed;
            sess.set_rules(ws.rules(c, p)?);
            sess.memory = ws.memory()?;
            sess.store = Some(store);
            sess.client = scope.client.clone();
            sess.project = scope.project.clone();
            sess.file_name = file.file_stem().map(|s| s.to_string_lossy().to_string());
            sess.workspace = Some(ws);
            sess.access = if read_only {
                Access::ReadOnly
            } else if !only.is_empty() {
                Access::Subtrees(
                    only.iter()
                        .map(|s| s.parse().map_err(|e: String| anyhow!(e)))
                        .collect::<Result<_>>()?,
                )
            } else {
                Access::File
            };
            sess.grants = Grants {
                library: grant.iter().any(|g| g == "library"),
                memory: grant.iter().any(|g| g == "memory"),
                export: grant.iter().any(|g| g == "export"),
            };
            serve_stdio(&mut sess)?;
        }
        Cmd::Memory { cmd, workspace } => {
            let ws = Workspace::discover(&workspace.unwrap_or_else(|| PathBuf::from(".")))?;
            let mut mem = ws.memory()?;
            let now = now_ms();
            let fid = |s: &str| s.parse::<FactId>().map_err(|e| anyhow!(e));
            match cmd {
                MemoryCmd::Inbox => {
                    for f in mem.inbox() {
                        let conflicts = if f.contradicts.is_empty() {
                            String::new()
                        } else {
                            format!(" (supersedes {} fact(s) on approve)", f.contradicts.len())
                        };
                        println!("{}  [{}] {}{conflicts}", f.id, f.scope, f.text);
                    }
                }
                MemoryCmd::Approve { id } => {
                    let sup = mem.approve(fid(&id)?, now)?;
                    println!("approved; superseded {}", sup.len());
                }
                MemoryCmd::Discard { id } => mem.discard(fid(&id)?, now)?,
                MemoryCmd::Edit { id, text } => mem.edit(fid(&id)?, &text, now)?,
                MemoryCmd::Stale => {
                    for f in mem.stale(now, 0.3) {
                        println!(
                            "{}  [{}] {} (confidence now {:.2})",
                            f.id,
                            f.scope,
                            f.text,
                            mem.effective_confidence(f, now)
                        );
                    }
                }
                MemoryCmd::Export => print!("{}", mem.to_markdown()),
                MemoryCmd::Import { path } => {
                    let n = mem.import_markdown(&std::fs::read_to_string(path)?, now)?;
                    println!("imported {n} fact(s)");
                }
            }
            mem.save()?;
        }
        Cmd::History { file, limit } => {
            let (_, ed) = open(&file)?;
            for e in ed.log().iter().rev().take(limit) {
                println!(
                    "#{:<6} txn {:<5} {:<28} {:<10} {}",
                    e.seq,
                    e.txn,
                    e.author.key(),
                    e.op.label(),
                    e.label
                );
            }
        }
        Cmd::RevertAgent {
            file,
            agent,
            minutes,
            by,
        } => {
            let (mut store, mut ed) = open(&file)?;
            let since = now_ms().saturating_sub(minutes * 60_000);
            let who = ed
                .log()
                .iter()
                .map(|e| e.author.clone())
                .find(|a| a.key() == format!("agent:{agent}"))
                .ok_or_else(|| anyhow!("no ops by agent `{agent}`"))?;
            let (reverted, skipped) = ed
                .revert_author_since(&who, since, Author::human(by))
                .map_err(|e| anyhow!("{e}"))?;
            store.sync(&ed)?;
            println!("reverted {reverted} op(s), skipped {skipped} that no longer applied");
        }
        Cmd::Sweep { file, root, widths } => {
            let (_, ed) = open(&file)?;
            let root = pick_root(&ed.doc, root.as_deref())?;
            let mut bad = false;
            for (w, issues) in responsive_sweep(&ed.doc, root, &widths, &ApproxText::default()) {
                if issues.is_empty() {
                    println!("{w:>6}px  ok");
                } else {
                    bad = true;
                    for (p, c) in issues {
                        println!("{w:>6}px  `{c}` overflows `{p}`");
                    }
                }
            }
            return Ok(if bad {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            });
        }
        Cmd::Add {
            name,
            to,
            workspace,
        } => {
            let ws = Workspace::discover(&workspace.unwrap_or_else(|| PathBuf::from(".")))?;
            let (item, _) = ws
                .search(&name)
                .into_iter()
                .next()
                .ok_or_else(|| anyhow!("nothing in the library matches `{name}`"))?;
            let mut doc = Doc::new("scratch");
            let page = Node::new(NodeKind::Page, "scratch");
            let pid = page.id;
            let op = build::insert(&doc, None, None, vec![page]);
            doc.apply(&op).map_err(|e| anyhow!("{e}"))?;
            if let LibraryPayload::System { .. } = item.payload {
                bail!(
                    "`{}` is a design system; use `omarki export --format tokens` instead",
                    item.name
                );
            }
            let (ops, root) = omarki_store::library::insert_ops(&doc, &item, pid, None)
                .map_err(|e| anyhow!(e))?;
            for op in ops {
                doc.apply(&op).map_err(|e| anyhow!("{e}"))?;
            }
            let root = root.ok_or_else(|| anyhow!("item has no root"))?;
            doc.apply(&omarki_core::Op::SetName {
                id: root,
                name: item.name.clone(),
            })
            .map_err(|e| anyhow!("{e}"))?;
            let (file, jsx, css) =
                react_component(&doc, root).ok_or_else(|| anyhow!("cannot export"))?;
            std::fs::create_dir_all(&to)?;
            std::fs::write(to.join(&file), jsx)?;
            std::fs::write(to.join(file.replace(".jsx", ".css")), css)?;
            println!("added {} to {}", file, to.display());
        }
        Cmd::Library { workspace, query } => {
            let ws = Workspace::discover(&workspace.unwrap_or_else(|| PathBuf::from(".")))?;
            for (it, _) in ws.search(query.as_deref().unwrap_or("")) {
                println!("{}  {}  [{}]", it.id, it.name, it.tags.join(", "));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("omarki: {e:#}");
            ExitCode::FAILURE
        }
    }
}
