//! Shared fixtures for benchmarks and the token budget.

use omarki_core::{Doc, Node, NodeId, NodeKind, build};

/// A realistic landing page: nav, hero, six feature cards, three pricing tiers, footer. About 80 nodes.
pub fn page_html() -> String {
    let card = |t: &str| {
        format!(
            r#"<div class="card"><img src="assets/{t}.png" alt=""><h3>{t}</h3><p>Ship faster with fewer meetings and less glue code between tools.</p><a class="link">Learn more</a></div>"#
        )
    };
    let tier = |t: &str, p: u32| {
        format!(
            r#"<div class="tier"><h4>{t}</h4><p class="price">${p}/mo</p><ul><li>Unlimited files</li><li>Version history</li><li>Agent seats</li></ul><button class="cta">Choose {t}</button></div>"#
        )
    };
    format!(
        r#"<style>
.nav {{ display: flex; justify-content: space-between; padding: 16px 32px; }}
.hero {{ display: flex; flex-direction: column; gap: 24px; padding: 96px 32px; align-items: center; }}
.grid {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 24px; padding: 64px 32px; }}
.card {{ display: flex; flex-direction: column; gap: 12px; padding: 24px; border-radius: 16px; background: #ffffff; }}
.tier {{ display: flex; flex-direction: column; gap: 16px; padding: 32px; border-radius: 16px; border: 1px solid #e5e7eb; }}
.cta {{ padding: 12px 24px; border-radius: 8px; background: #4f46e5; color: #ffffff; }}
.footer {{ display: flex; gap: 32px; padding: 48px 32px; }}
</style>
<div class="nav"><span>Omarki</span><div class="links"><a>Product</a><a>Pricing</a><a>Docs</a><a>Sign in</a></div></div>
<section class="hero"><h1>Design where your agents already work</h1><p>One file, typed CSS, every edit reversible.</p><div class="actions"><button class="cta">Start free</button><button>Book a demo</button></div></section>
<section class="grid">{}{}{}{}{}{}</section>
<section class="grid">{}{}{}</section>
<footer class="footer"><div><h5>Product</h5><a>Editor</a><a>Agents</a></div><div><h5>Company</h5><a>About</a><a>Careers</a></div><div><h5>Legal</h5><a>Privacy</a><a>Terms</a></div></footer>"#,
        card("Typed CSS"),
        card("Agents"),
        card("Rules"),
        card("Memory"),
        card("Sync"),
        card("Export"),
        tier("Solo", 0),
        tier("Team", 24),
        tier("Studio", 64),
    )
}

/// A doc with `copies` landing pages under one page. Returns the doc and the page id.
pub fn landing(copies: usize) -> (Doc, NodeId) {
    let mut doc = Doc::new("bench");
    let page = Node::new(NodeKind::Page, "Home");
    let pid = page.id;
    let op = build::insert(&doc, None, None, vec![page]);
    doc.apply(&op).expect("page insert");
    let html = page_html();
    for _ in 0..copies {
        let op = omarki_html::from_html(&html, &doc).into_op(&doc, Some(pid), None);
        doc.apply(&op).expect("import");
    }
    (doc, pid)
}
