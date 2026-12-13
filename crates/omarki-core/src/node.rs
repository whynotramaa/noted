use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::id::{ComponentId, NodeId};
use crate::style::Style;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Author {
    Human { id: String },
    Agent { id: String, role: Option<String> },
    System,
}

impl Author {
    pub fn human(id: impl Into<String>) -> Self {
        Author::Human { id: id.into() }
    }
    pub fn agent(id: impl Into<String>, role: Option<&str>) -> Self {
        Author::Agent {
            id: id.into(),
            role: role.map(str::to_string),
        }
    }
    pub fn is_agent(&self) -> bool {
        matches!(self, Author::Agent { .. })
    }
    pub fn key(&self) -> String {
        match self {
            Author::Human { id } => format!("human:{id}"),
            Author::Agent { id, .. } => format!("agent:{id}"),
            Author::System => "system".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    #[serde(default, skip_serializing_if = "Style::is_empty")]
    pub style: Style,
}

impl TextRun {
    pub fn plain(text: impl Into<String>) -> Self {
        TextRun {
            text: text.into(),
            style: Style::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Override {
    /// Node inside the main component this override targets.
    pub target: NodeId,
    #[serde(default, skip_serializing_if = "Style::is_empty")]
    pub style: Style,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Vec<TextRun>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeKind {
    Page,
    Frame,
    Text {
        runs: Vec<TextRun>,
    },
    Image {
        asset: String,
        #[serde(default)]
        alt: String,
    },
    Vector {
        path: String,
        #[serde(default)]
        view_box: Option<[f32; 4]>,
    },
    Instance {
        component: ComponentId,
        #[serde(default)]
        variant: BTreeMap<String, String>,
        #[serde(default)]
        props: BTreeMap<String, serde_json::Value>,
        #[serde(default)]
        overrides: Vec<Override>,
    },
    Slot {
        name: String,
    },
    Shader {
        wgsl: String,
    },
    Model3d {
        asset: String,
    },
    Repeater {
        component: ComponentId,
        #[serde(default)]
        data: Vec<serde_json::Value>,
        #[serde(default)]
        bind: BTreeMap<String, String>,
    },
}

impl NodeKind {
    pub fn name(&self) -> &'static str {
        match self {
            NodeKind::Page => "page",
            NodeKind::Frame => "frame",
            NodeKind::Text { .. } => "text",
            NodeKind::Image { .. } => "image",
            NodeKind::Vector { .. } => "vector",
            NodeKind::Instance { .. } => "instance",
            NodeKind::Slot { .. } => "slot",
            NodeKind::Shader { .. } => "shader",
            NodeKind::Model3d { .. } => "model3d",
            NodeKind::Repeater { .. } => "repeater",
        }
    }

    pub fn text(&self) -> Option<String> {
        match self {
            NodeKind::Text { runs } => Some(runs.iter().map(|r| r.text.as_str()).collect()),
            _ => None,
        }
    }

    pub fn can_have_children(&self) -> bool {
        matches!(
            self,
            NodeKind::Page | NodeKind::Frame | NodeKind::Slot { .. }
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Button,
    Link,
    Nav,
    Header,
    Footer,
    Main,
    Section,
    Article,
    Aside,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Paragraph,
    List,
    ListItem,
    Input,
    Label,
    Icon,
    Avatar,
    Image,
}

impl Role {
    pub fn tag(&self) -> &'static str {
        match self {
            Role::Button => "button",
            Role::Link => "a",
            Role::Nav => "nav",
            Role::Header => "header",
            Role::Footer => "footer",
            Role::Main => "main",
            Role::Section => "section",
            Role::Article => "article",
            Role::Aside => "aside",
            Role::Heading1 => "h1",
            Role::Heading2 => "h2",
            Role::Heading3 => "h3",
            Role::Heading4 => "h4",
            Role::Paragraph => "p",
            Role::List => "ul",
            Role::ListItem => "li",
            Role::Input => "input",
            Role::Label => "label",
            Role::Icon | Role::Avatar | Role::Image => "img",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Role> {
        Some(match tag {
            "button" => Role::Button,
            "a" => Role::Link,
            "nav" => Role::Nav,
            "header" => Role::Header,
            "footer" => Role::Footer,
            "main" => Role::Main,
            "section" => Role::Section,
            "article" => Role::Article,
            "aside" => Role::Aside,
            "h1" => Role::Heading1,
            "h2" => Role::Heading2,
            "h3" => Role::Heading3,
            "h4" | "h5" | "h6" => Role::Heading4,
            "p" => Role::Paragraph,
            "ul" | "ol" => Role::List,
            "li" => Role::ListItem,
            "input" => Role::Input,
            "label" => Role::Label,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiver {
    pub rule: String,
    pub reason: String,
    pub by: Author,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub name: String,
    #[serde(default)]
    pub parent: Option<NodeId>,
    pub order: String,
    #[serde(flatten)]
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "Style::is_empty")]
    pub style: Style,
    /// Overrides keyed by `collection:mode`, e.g. `theme:dark`, `breakpoint:mobile`, `state:hover`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, Style>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waivers: Vec<Waiver>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<Author>,
}

impl Node {
    pub fn new(kind: NodeKind, name: impl Into<String>) -> Self {
        Node {
            id: NodeId::new(),
            name: name.into(),
            parent: None,
            order: String::new(),
            kind,
            style: Style::default(),
            modes: BTreeMap::new(),
            role: None,
            props: BTreeMap::new(),
            waivers: Vec::new(),
            created_by: None,
        }
    }

    pub fn frame(name: impl Into<String>) -> Self {
        Node::new(NodeKind::Frame, name)
    }

    pub fn text(name: impl Into<String>, text: impl Into<String>) -> Self {
        Node::new(
            NodeKind::Text {
                runs: vec![TextRun::plain(text)],
            },
            name,
        )
    }

    pub fn with_style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn with_role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    pub fn waived(&self, rule: &str) -> bool {
        self.waivers.iter().any(|w| w.rule == rule)
    }
}
