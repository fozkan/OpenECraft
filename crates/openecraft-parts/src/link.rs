//! Links of a part or a catalog to the pages and files of the manufacturer: product
//! page, datasheet, manual, certificates, drawings, 3D models, EPLAN data (EDZ),
//! device descriptions (GSD, ESI) and download pages. The files stay on the
//! manufacturer's site, so they are always current; files stored on the parts server
//! are attachments ([`crate::portal::Attachment`]).

use crate::Part;
use serde::{Deserialize, Serialize};

/// What a link points to; also read in lower case (`product_page`, `edz`, …).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LinkKind {
    /// The page of the product in the manufacturer's online catalog.
    #[serde(alias = "product_page", alias = "product")]
    ProductPage,
    #[serde(alias = "datasheet")]
    Datasheet,
    /// Operating, installation or assembly instructions.
    #[serde(alias = "manual")]
    Manual,
    /// Declarations of conformity, approvals, test reports.
    #[serde(alias = "certificate")]
    Certificate,
    /// Dimension drawing, 2D CAD data (DXF, DWG).
    #[serde(alias = "drawing")]
    Drawing,
    /// 3D CAD data (STEP, IGES, …).
    #[serde(alias = "model3d")]
    Model3d,
    /// EPLAN Data Portal archive (EDZ) or other data of the part for CAE tools.
    #[serde(alias = "edz", alias = "eplan")]
    Edz,
    /// Device description of a fieldbus device (GSD, GSDML, ESI, EDS), firmware, software.
    #[serde(alias = "device_description", alias = "software")]
    DeviceDescription,
    /// The manufacturer's download page (several of the above for a product family).
    #[serde(alias = "downloads")]
    Downloads,
    #[default]
    #[serde(alias = "other")]
    Other,
}

impl LinkKind {
    pub const ALL: [LinkKind; 10] = [
        LinkKind::ProductPage,
        LinkKind::Datasheet,
        LinkKind::Manual,
        LinkKind::Certificate,
        LinkKind::Drawing,
        LinkKind::Model3d,
        LinkKind::Edz,
        LinkKind::DeviceDescription,
        LinkKind::Downloads,
        LinkKind::Other,
    ];

    pub fn title(self) -> &'static str {
        match self {
            LinkKind::ProductPage => "Product page",
            LinkKind::Datasheet => "Datasheet",
            LinkKind::Manual => "Manual",
            LinkKind::Certificate => "Certificate",
            LinkKind::Drawing => "Drawing",
            LinkKind::Model3d => "3D model",
            LinkKind::Edz => "EPLAN data (EDZ)",
            LinkKind::DeviceDescription => "Device description (GSD, ESI)",
            LinkKind::Downloads => "Download page",
            LinkKind::Other => "Other link",
        }
    }

    /// The key in files and the API (`ProductPage`).
    pub fn key(self) -> &'static str {
        match self {
            LinkKind::ProductPage => "ProductPage",
            LinkKind::Datasheet => "Datasheet",
            LinkKind::Manual => "Manual",
            LinkKind::Certificate => "Certificate",
            LinkKind::Drawing => "Drawing",
            LinkKind::Model3d => "Model3d",
            LinkKind::Edz => "Edz",
            LinkKind::DeviceDescription => "DeviceDescription",
            LinkKind::Downloads => "Downloads",
            LinkKind::Other => "Other",
        }
    }

    /// The kind of a key, case and `_` ignored (`product_page`).
    pub fn from_key(key: &str) -> Option<LinkKind> {
        let key: String = key.trim().chars().filter(|c| *c != '_').collect();
        LinkKind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(&key)).or(match key.to_ascii_lowercase().as_str() {
            "product" => Some(LinkKind::ProductPage),
            "eplan" => Some(LinkKind::Edz),
            "software" => Some(LinkKind::DeviceDescription),
            _ => None,
        })
    }

    /// Kind suggested by the address (file extension, words in it).
    pub fn guess(url: &str) -> LinkKind {
        LinkKind::guess_named(url, "")
    }

    /// Kind suggested by the address and the name of a link.
    pub fn guess_named(url: &str, name: &str) -> LinkKind {
        let url = url.trim().to_lowercase();
        let lower = format!("{url} {}", name.to_lowercase());
        let path = url.split(['?', '#']).next().unwrap_or_default();
        let file = path.rsplit('/').next().unwrap_or_default();
        let ext = file.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
        let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
        match ext {
            "edz" => LinkKind::Edz,
            "step" | "stp" | "iges" | "igs" | "x_t" | "x_b" | "stl" | "jt" | "sat" | "3ds" | "ifc" => LinkKind::Model3d,
            "dxf" | "dwg" => LinkKind::Drawing,
            "gsd" | "gsdml" | "eds" | "esi" => LinkKind::DeviceDescription,
            "xml" if has(&["gsdml", "esi"]) => LinkKind::DeviceDescription,
            "pdf" if has(&["manual", "handbuch", "instruction", "anleitung", "notice"]) => LinkKind::Manual,
            "pdf" if has(&["certificat", "zertifikat", "declaration", "konformit", "conformity"]) => LinkKind::Certificate,
            "pdf" if has(&["drawing", "zeichnung", "dimension", "masszeichnung"]) => LinkKind::Drawing,
            "pdf" => LinkKind::Datasheet,
            _ if has(&["download"]) => LinkKind::Downloads,
            _ if has(&["datasheet", "datenblatt", "data-sheet", "data_sheet"]) => LinkKind::Datasheet,
            _ => LinkKind::Other,
        }
    }
}

/// A link of a part or a catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartLink {
    pub kind: LinkKind,
    /// Web address (http, https).
    pub url: String,
    /// Name shown instead of the kind ("Manual (German)"); empty: the kind's title.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Archived copy of [`Self::url`] (http, https), for example a Wayback Machine
    /// snapshot, kept when the manufacturer's address may later break.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_url: Option<String>,
}

/// Most links of a part or a catalog the parts server takes.
pub const MAX_LINKS: usize = 64;
/// Longest address of a link.
pub const MAX_LINK_LEN: usize = 2048;
/// Longest name of a link.
pub const MAX_LINK_TITLE_LEN: usize = 256;

impl PartLink {
    pub fn new(kind: LinkKind, url: impl Into<String>) -> PartLink {
        PartLink { kind, url: url.into(), title: String::new(), archive_url: None }
    }

    pub fn titled(mut self, title: impl Into<String>) -> PartLink {
        self.title = title.into();
        self
    }

    pub fn archived(mut self, archive_url: impl Into<String>) -> PartLink {
        self.archive_url = Some(archive_url.into());
        self
    }

    /// The site of the address (`www.example.com`), shown for a link without a name.
    pub fn site(&self) -> &str {
        let url = self.url.trim();
        let rest = url.split_once("://").map_or(url, |(_, r)| r);
        rest.split(['/', '?', '#']).next().unwrap_or(rest)
    }

    /// The address may be opened ([`crate::api::is_web_link`]).
    pub fn is_web(&self) -> bool {
        crate::api::is_web_link(&self.url)
    }

    /// The archived copy, if one is given and not empty.
    pub fn archive(&self) -> Option<&str> {
        self.archive_url.as_deref().map(str::trim).filter(|u| !u.is_empty())
    }

    /// The archived copy may be opened, or there is none: an http or https address
    /// ([`is_http_url`]).
    pub fn archive_is_web(&self) -> bool {
        self.archive().is_none_or(is_http_url)
    }

    /// The link with the fields of the part put into its address: `{order_number}`,
    /// `{type_number}` and `{number}`, percent-encoded. Bundled catalogs give their
    /// parts the links of the manufacturer's site this way. The archived copy is left out
    /// where its template needs a field the part leaves empty.
    pub fn expand(&self, part: &Part) -> PartLink {
        let expanded = |url: &str| fields(part).iter().fold(url.to_string(), |url, (key, value)| if url.contains(key) { url.replace(key, &percent_encode(value.trim())) } else { url });
        let archive_url = self.archive().filter(|a| !misses(a, part)).map(expanded);
        PartLink { kind: self.kind, url: expanded(&self.url), title: self.title.clone(), archive_url }
    }

    /// The template needs a field the part leaves empty.
    pub fn misses_field(&self, part: &Part) -> bool {
        misses(&self.url, part)
    }
}

/// The fields of a part a link template may name.
fn fields(part: &Part) -> [(&'static str, &str); 3] {
    [("{order_number}", part.order_number.as_str()), ("{type_number}", part.type_number.as_str()), ("{number}", part.number.as_str())]
}

/// The template `url` names a field `part` leaves empty.
fn misses(url: &str, part: &Part) -> bool {
    fields(part).iter().any(|(key, value)| url.contains(key) && value.trim().is_empty())
}

/// An http or https address that may be opened: [`crate::api::is_web_link`] without
/// `mailto`. Wayback Machine addresses keep the original `https://…` in the path.
pub fn is_http_url(url: &str) -> bool {
    let url = url.trim();
    crate::api::is_web_link(url) && url.split_once(':').is_some_and(|(scheme, _)| matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https"))
}

/// `value` with every byte but the unreserved characters of RFC 3986 as `%XX`.
pub fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Links the parts server takes: at most [`MAX_LINKS`], each a web address of at
/// most [`MAX_LINK_LEN`] characters with a name of at most [`MAX_LINK_TITLE_LEN`].
pub fn check_links(links: &[PartLink]) -> Result<(), String> {
    if links.len() > MAX_LINKS {
        return Err(format!("more than {MAX_LINKS} links"));
    }
    for l in links {
        if !l.is_web() {
            return Err(format!("the link '{}' is no web address (http, https)", l.url.chars().take(80).collect::<String>()));
        }
        if l.url.chars().count() > MAX_LINK_LEN {
            return Err(format!("a link is longer than {MAX_LINK_LEN} characters"));
        }
        if l.title.chars().count() > MAX_LINK_TITLE_LEN || l.title.chars().any(char::is_control) {
            return Err(format!("the name of the link '{}' is longer than {MAX_LINK_TITLE_LEN} characters or holds control characters", l.url.chars().take(80).collect::<String>()));
        }
        if let Some(archive) = l.archive() {
            if !is_http_url(archive) {
                return Err(format!("the archive address '{}' is no web address (http, https)", archive.chars().take(80).collect::<String>()));
            }
            if archive.chars().count() > MAX_LINK_LEN {
                return Err(format!("an archive address is longer than {MAX_LINK_LEN} characters"));
            }
        }
    }
    Ok(())
}

/// Links as text: `Kind address [name]` each, joined by `separator` (the CSV column
/// `Links` with ` | `).
pub fn links_to_text(links: &[PartLink], separator: &str) -> String {
    links
        .iter()
        .map(|l| if l.title.is_empty() { format!("{} {}", l.kind.key(), l.url) } else { format!("{} {} {}", l.kind.key(), l.url, l.title) })
        .collect::<Vec<_>>()
        .join(separator)
}

/// Archived copies as text: `<address> <archive>` of every link that has one, joined
/// by `separator` (the CSV column `Archive links` with ` | `). A `|` in an archive address, which would
/// end the entry, is written as `%7C`.
pub fn archive_links_to_text(links: &[PartLink], separator: &str) -> String {
    links.iter().filter_map(|l| l.archive().map(|a| format!("{} {}", l.url.trim(), a.replace('|', "%7C")))).collect::<Vec<_>>().join(separator)
}

/// Puts the archived copies of [`archive_links_to_text`] onto `links`: entries split at
/// `|` or line breaks, each `<address> <archive>`. Other entries are ignored.
pub fn apply_archive_links(links: &mut [PartLink], text: &str) {
    for entry in text.split(['|', '\n']) {
        let mut words = entry.split_whitespace();
        let (Some(url), Some(archive), None) = (words.next(), words.next(), words.next()) else { continue };
        if let Some(link) = links.iter_mut().find(|l| l.url.trim() == url) {
            link.archive_url = Some(archive.to_string());
        }
    }
}

/// Links from text: entries split at `|` or line breaks, each `[Kind] address [name]`;
/// without a known kind the address decides ([`LinkKind::guess`]).
pub fn links_from_text(text: &str) -> Vec<PartLink> {
    text.split(['|', '\n'])
        .filter_map(|entry| {
            let mut words = entry.split_whitespace();
            let first = words.next()?;
            let (kind, url) = match LinkKind::from_key(first) {
                Some(k) => (Some(k), words.next()?),
                None => (None, first),
            };
            let title = words.collect::<Vec<_>>().join(" ");
            Some(PartLink { kind: kind.unwrap_or_else(|| LinkKind::guess(url)), url: url.to_string(), title, archive_url: None })
        })
        .collect()
}

impl Part {
    /// The address of the part's datasheet: the datasheet field, else its first
    /// datasheet link.
    pub fn datasheet_url(&self) -> &str {
        let own = self.datasheet.trim();
        if !own.is_empty() {
            return own;
        }
        self.links.iter().find(|l| l.kind == LinkKind::Datasheet).map_or("", |l| l.url.trim())
    }

    /// All links of the part: the datasheet field as the first datasheet link, then
    /// the links, each address once, with its archived copy where one of them has it.
    pub fn all_links(&self) -> Vec<PartLink> {
        let mut out: Vec<PartLink> = Vec::new();
        let sheet = self.datasheet.trim();
        if !sheet.is_empty() {
            out.push(PartLink::new(LinkKind::Datasheet, sheet));
        }
        for l in &self.links {
            if let Some(at) = out.iter().position(|o| o.url.trim() == l.url.trim()) {
                if out[at].archive().is_none() {
                    out[at].archive_url = l.archive().map(String::from);
                }
            } else if !l.url.trim().is_empty() {
                out.push(l.clone());
            }
        }
        out
    }

    /// Adds a link unless the part has its address already (as a link or as its
    /// datasheet); `false` if not added.
    pub fn add_link(&mut self, link: PartLink) -> bool {
        let url = link.url.trim();
        if url.is_empty() || self.datasheet.trim() == url || self.links.iter().any(|l| l.url.trim() == url) {
            return false;
        }
        self.links.push(link);
        true
    }
}

#[cfg(test)]
mod tests;
