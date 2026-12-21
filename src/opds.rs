use serde::{Deserialize, Serialize};

/// OPDS Link entry (download link, acquisition link, image thumbnail link).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpdsLink {
    pub rel: String,
    pub href: String,
    pub media_type: String,
    pub title: Option<String>,
}

/// OPDS Book/Catalog Entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpdsEntry {
    pub id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub summary: Option<String>,
    pub content: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub links: Vec<OpdsLink>,
}

impl OpdsEntry {
    /// Find acquisition download link for EPUB or CBZ format.
    ///
    /// The exact MIME match wins. The `rel.contains("acquisition")` disjunct used to short-circuit
    /// first, so an entry listing several acquisition links (a PDF and an EPUB, as bilingual
    /// catalogs commonly do) returned whichever came first in the feed — the caller asked for an
    /// EPUB and was handed a PDF.
    pub fn download_link(&self, target_mime: Option<&str>) -> Option<&OpdsLink> {
        let norm = |m: &str| {
            m.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        };
        if let Some(explicit) = target_mime {
            let target = norm(explicit);
            return self
                .links
                .iter()
                .find(|link| norm(&link.media_type) == target);
        }
        self.links
            .iter()
            .find(|link| norm(&link.media_type) == "application/epub+zip")
            .or_else(|| {
                self.links
                    .iter()
                    .find(|link| link.rel.contains("acquisition"))
            })
    }
}

/// OPDS 1.2 / 2.0 Library Catalog Feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpdsFeed {
    pub id: String,
    pub title: String,
    pub updated: Option<String>,
    pub icon: Option<String>,
    pub links: Vec<OpdsLink>,
    pub entries: Vec<OpdsEntry>,
}

impl OpdsFeed {
    /// Parse OPDS 1.2 Atom XML Feed.
    pub fn parse_atom_xml(xml: &str) -> Result<Self, crate::error::EbookError> {
        Self::parse_atom_xml_inner(xml).map_err(crate::error::EbookError::Xml)
    }

    fn parse_atom_xml_inner(xml: &str) -> Result<Self, String> {
        let doc = crate::dom::parse_xml_document(xml)
            .map_err(|e| format!("Failed to parse OPDS Atom XML feed: {}", e))?;

        let root = doc.root_element();
        let feed_title = root
            .children()
            .find(|n| n.has_tag_name("title"))
            .map(|n| n.text().unwrap_or("").to_string())
            .unwrap_or_else(|| "OPDS Catalog".to_string());

        let feed_id = root
            .children()
            .find(|n| n.has_tag_name("id"))
            .map(|n| n.text().unwrap_or("").to_string())
            .unwrap_or_else(|| "urn:opds:feed".to_string());

        let updated = root
            .children()
            .find(|n| n.has_tag_name("updated"))
            .map(|n| n.text().unwrap_or("").to_string());

        let icon = root
            .children()
            .find(|n| n.has_tag_name("icon") || n.has_tag_name("logo"))
            .map(|n| n.text().unwrap_or("").to_string());

        let feed_links = parse_xml_links(&root);
        let mut entries = Vec::new();

        for entry_node in root.children().filter(|n| n.has_tag_name("entry")) {
            let id = entry_node
                .children()
                .find(|n| n.has_tag_name("id"))
                .map(|n| n.text().unwrap_or("").to_string())
                .unwrap_or_default();

            let title = entry_node
                .children()
                .find(|n| n.has_tag_name("title"))
                .map(|n| n.text().unwrap_or("").to_string())
                .unwrap_or_else(|| "Untitled".to_string());

            let mut authors = Vec::new();
            for author_node in entry_node.children().filter(|n| n.has_tag_name("author")) {
                if let Some(name_node) = author_node.children().find(|n| n.has_tag_name("name"))
                    && let Some(text) = name_node.text()
                {
                    authors.push(text.to_string());
                }
            }

            let summary = entry_node
                .children()
                .find(|n| n.has_tag_name("summary"))
                .map(|n| n.text().unwrap_or("").to_string());

            let content = entry_node
                .children()
                .find(|n| n.has_tag_name("content"))
                .map(|n| n.text().unwrap_or("").to_string());

            let published = entry_node
                .children()
                .find(|n| n.has_tag_name("published"))
                .map(|n| n.text().unwrap_or("").to_string());

            let entry_updated = entry_node
                .children()
                .find(|n| n.has_tag_name("updated"))
                .map(|n| n.text().unwrap_or("").to_string());

            let links = parse_xml_links(&entry_node);

            entries.push(OpdsEntry {
                id,
                title,
                authors,
                summary,
                content,
                published,
                updated: entry_updated,
                links,
            });
        }

        Ok(Self {
            id: feed_id,
            title: feed_title,
            updated,
            icon,
            links: feed_links,
            entries,
        })
    }

    /// Parse OPDS 2.0 JSON Feed.
    pub fn parse_json(json_str: &str) -> Result<Self, crate::error::EbookError> {
        Self::parse_json_inner(json_str).map_err(crate::error::EbookError::InvalidFormat)
    }

    fn parse_json_inner(json_str: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(json_str)
            .map_err(|e| format!("Failed to parse OPDS 2.0 JSON: {}", e))?;

        let title = extract_opds2_text(&v["metadata"]["title"])
            .unwrap_or_else(|| "OPDS JSON Catalog".to_string());

        let id = v["metadata"]["identifier"]
            .as_str()
            .or_else(|| v["metadata"]["id"].as_str())
            .unwrap_or("urn:opds:json:feed")
            .to_string();

        let updated = v["metadata"]["modified"]
            .as_str()
            .or_else(|| v["metadata"]["updated"].as_str())
            .map(|s| s.to_string());

        let mut feed_links = parse_opds2_links(v["links"].as_array(), "");
        feed_links.extend(parse_opds2_links(v["navigation"].as_array(), "subsection"));

        let mut entries = Vec::new();
        if let Some(pub_arr) = v["publications"].as_array() {
            for pub_item in pub_arr {
                entries.push(parse_opds2_publication(pub_item));
            }
        }

        if let Some(groups_arr) = v["groups"].as_array() {
            for group in groups_arr {
                feed_links.extend(parse_opds2_links(group["links"].as_array(), ""));
                feed_links.extend(parse_opds2_links(
                    group["navigation"].as_array(),
                    "subsection",
                ));
                if let Some(pub_arr) = group["publications"].as_array() {
                    for pub_item in pub_arr {
                        entries.push(parse_opds2_publication(pub_item));
                    }
                }
            }
        }

        Ok(Self {
            id,
            title,
            updated,
            icon: None,
            links: feed_links,
            entries,
        })
    }
}

fn parse_opds2_authors(val: &serde_json::Value) -> Vec<String> {
    let mut authors = Vec::new();
    match val {
        serde_json::Value::String(name) => {
            if !name.trim().is_empty() {
                authors.push(name.clone());
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(name) = map.get("name").and_then(extract_opds2_text) {
                authors.push(name);
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                match item {
                    serde_json::Value::String(name) => {
                        if !name.trim().is_empty() {
                            authors.push(name.clone());
                        }
                    }
                    serde_json::Value::Object(map) => {
                        if let Some(name) = map.get("name").and_then(extract_opds2_text) {
                            authors.push(name);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    authors
}

fn parse_opds2_links(arr: Option<&Vec<serde_json::Value>>, default_rel: &str) -> Vec<OpdsLink> {
    let mut links = Vec::new();
    let Some(items) = arr else {
        return links;
    };
    for l in items {
        if let Some(href) = l["href"].as_str() {
            let media_type = l["type"].as_str().unwrap_or("").to_string();
            let rel = match l["rel"].as_str() {
                Some(r) => r.to_string(),
                None => l["rel"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or(default_rel)
                    .to_string(),
            };
            links.push(OpdsLink {
                rel,
                href: href.to_string(),
                media_type,
                title: l["title"].as_str().map(|s| s.to_string()),
            });
        }
    }
    links
}

fn extract_opds2_text(val: &serde_json::Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        return Some(s.to_string());
    }
    if let Some(map) = val.as_object() {
        if let Some(en) = map.get("en").and_then(|v| v.as_str()) {
            return Some(en.to_string());
        }
        for v in map.values() {
            if let Some(s) = v.as_str() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn parse_opds2_publication(pub_item: &serde_json::Value) -> OpdsEntry {
    let title = extract_opds2_text(&pub_item["metadata"]["title"])
        .unwrap_or_else(|| "Untitled".to_string());
    let id = pub_item["metadata"]["identifier"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let authors = parse_opds2_authors(&pub_item["metadata"]["author"]);
    let summary = pub_item["metadata"]["description"]
        .as_str()
        .map(|s| s.to_string());

    let mut links = parse_opds2_links(pub_item["links"].as_array(), "acquisition");
    links.extend(parse_opds2_links(
        pub_item["images"].as_array(),
        "http://opds-spec.org/image",
    ));

    OpdsEntry {
        id,
        title,
        authors,
        summary,
        content: None,
        published: pub_item["metadata"]["published"]
            .as_str()
            .map(|s| s.to_string()),
        updated: pub_item["metadata"]["modified"]
            .as_str()
            .or_else(|| pub_item["metadata"]["updated"].as_str())
            .map(|s| s.to_string()),
        links,
    }
}

fn parse_xml_links<'a>(node: &roxmltree::Node<'a, 'a>) -> Vec<OpdsLink> {
    let mut links = Vec::new();
    for link_node in node.children().filter(|n| n.has_tag_name("link")) {
        let rel = link_node.attribute("rel").unwrap_or("").to_string();
        let href = link_node.attribute("href").unwrap_or("").to_string();
        let media_type = link_node.attribute("type").unwrap_or("").to_string();
        let title = link_node.attribute("title").map(|s| s.to_string());

        if !href.is_empty() {
            links.push(OpdsLink {
                rel,
                href,
                media_type,
                title,
            });
        }
    }
    links
}

impl OpdsFeed {
    /// Render this feed as an OPDS 1.2 Atom XML document.
    pub fn to_atom_xml(&self) -> String {
        use crate::dom::xml_escape;
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <feed xmlns=\"http://www.w3.org/2005/Atom\" xmlns:opds=\"http://opds-spec.org/2010/catalog\">\n",
        );
        out.push_str(&format!("  <id>{}</id>\n", xml_escape(&self.id)));
        out.push_str(&format!("  <title>{}</title>\n", xml_escape(&self.title)));
        if let Some(ref u) = self.updated {
            out.push_str(&format!("  <updated>{}</updated>\n", xml_escape(u)));
        }
        if let Some(ref ic) = self.icon {
            out.push_str(&format!("  <icon>{}</icon>\n", xml_escape(ic)));
        }
        for l in &self.links {
            let title_attr = l
                .title
                .as_deref()
                .map(|t| format!(" title=\"{}\"", xml_escape(t)))
                .unwrap_or_default();
            out.push_str(&format!(
                "  <link rel=\"{}\" href=\"{}\" type=\"{}\"{title_attr}/>\n",
                xml_escape(&l.rel),
                xml_escape(&l.href),
                xml_escape(&l.media_type)
            ));
        }
        for e in &self.entries {
            out.push_str("  <entry>\n");
            out.push_str(&format!("    <id>{}</id>\n", xml_escape(&e.id)));
            out.push_str(&format!("    <title>{}</title>\n", xml_escape(&e.title)));
            for a in &e.authors {
                out.push_str(&format!(
                    "    <author><name>{}</name></author>\n",
                    xml_escape(a)
                ));
            }
            if let Some(ref s) = e.summary {
                out.push_str(&format!("    <summary>{}</summary>\n", xml_escape(s)));
            }
            if let Some(ref p) = e.published {
                out.push_str(&format!("    <published>{}</published>\n", xml_escape(p)));
            }
            if let Some(ref u) = e.updated {
                out.push_str(&format!("    <updated>{}</updated>\n", xml_escape(u)));
            }
            for l in &e.links {
                let title_attr = l
                    .title
                    .as_deref()
                    .map(|t| format!(" title=\"{}\"", xml_escape(t)))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "    <link rel=\"{}\" href=\"{}\" type=\"{}\"{title_attr}/>\n",
                    xml_escape(&l.rel),
                    xml_escape(&l.href),
                    xml_escape(&l.media_type)
                ));
            }
            out.push_str("  </entry>\n");
        }
        out.push_str("</feed>\n");
        out
    }

    /// Render this feed as an OPDS 2.0 JSON catalog.
    pub fn to_opds2_json(&self) -> Result<String, crate::error::EbookError> {
        let links: Vec<serde_json::Value> = self
            .links
            .iter()
            .map(|l| {
                let mut obj = serde_json::json!({
                    "rel": l.rel,
                    "href": l.href,
                    "type": l.media_type,
                });
                if let Some(ref t) = l.title {
                    obj["title"] = serde_json::json!(t);
                }
                obj
            })
            .collect();

        let publications: Vec<serde_json::Value> = self
            .entries
            .iter()
            .map(|e| {
                let mut meta = serde_json::json!({
                    "identifier": e.id,
                    "title": e.title,
                    "author": e.authors,
                });
                if let Some(ref s) = e.summary {
                    meta["description"] = serde_json::json!(s);
                }
                if let Some(ref p) = e.published {
                    meta["published"] = serde_json::json!(p);
                }
                if let Some(ref u) = e.updated {
                    meta["modified"] = serde_json::json!(u);
                }
                let mut pub_links = Vec::new();
                let mut images = Vec::new();
                for l in &e.links {
                    let mut obj = serde_json::json!({
                        "rel": l.rel,
                        "href": l.href,
                        "type": l.media_type,
                    });
                    if let Some(ref t) = l.title {
                        obj["title"] = serde_json::json!(t);
                    }
                    if l.rel.contains("image") {
                        images.push(obj);
                    } else {
                        pub_links.push(obj);
                    }
                }
                serde_json::json!({
                    "metadata": meta,
                    "links": pub_links,
                    "images": images,
                })
            })
            .collect();

        let mut root_meta = serde_json::json!({
            "identifier": self.id,
            "title": self.title,
        });
        if let Some(ref u) = self.updated {
            root_meta["modified"] = serde_json::json!(u);
        }

        let feed = serde_json::json!({
            "metadata": root_meta,
            "links": links,
            "publications": publications,
        });
        serde_json::to_string_pretty(&feed)
            .map_err(|e| crate::error::EbookError::Custom(format!("OPDS 2.0 JSON error: {e}")))
    }

    /// Build a paginated OPDS catalog feed directly from a [`crate::library::LibraryIndex`].
    pub fn from_library_index(
        index: &crate::library::LibraryIndex,
        feed_id: impl Into<String>,
        title: impl Into<String>,
        base_url: &str,
        page: usize,
        per_page: usize,
    ) -> Self {
        let base = base_url.trim_end_matches('/');
        let page = page.max(1);
        let per_page = per_page.clamp(1, 500);

        let mut all_books: Vec<&crate::library::LibraryBookEntry> = index.books().collect();
        all_books.sort_by(|a, b| {
            a.title
                .cmp(&b.title)
                .then_with(|| a.book_id.cmp(&b.book_id))
        });

        let total = all_books.len();
        let start = (page - 1).saturating_mul(per_page);
        let slice = if start < total {
            &all_books[start..(start + per_page).min(total)]
        } else {
            &[]
        };

        let mut feed_links = vec![OpdsLink {
            rel: "self".to_string(),
            href: format!("{base}/opds?page={page}&per_page={per_page}"),
            media_type: "application/atom+xml;profile=opds-catalog;kind=acquisition".to_string(),
            title: None,
        }];
        if page > 1 {
            feed_links.push(OpdsLink {
                rel: "previous".to_string(),
                href: format!("{base}/opds?page={}&per_page={per_page}", page - 1),
                media_type: "application/atom+xml;profile=opds-catalog;kind=acquisition"
                    .to_string(),
                title: Some("Previous Page".to_string()),
            });
        }
        if start + per_page < total {
            feed_links.push(OpdsLink {
                rel: "next".to_string(),
                href: format!("{base}/opds?page={}&per_page={per_page}", page + 1),
                media_type: "application/atom+xml;profile=opds-catalog;kind=acquisition"
                    .to_string(),
                title: Some("Next Page".to_string()),
            });
        }

        let entries = slice
            .iter()
            .map(|b| {
                let encoded_id = percent_encoding::utf8_percent_encode(
                    &b.book_id,
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string();
                OpdsEntry {
                    id: format!("urn:ebook-rs:{}", b.fingerprint.content_hash),
                    title: b.title.clone(),
                    authors: b.authors.clone(),
                    summary: None,
                    content: None,
                    published: None,
                    updated: None,
                    links: vec![
                        OpdsLink {
                            rel: "http://opds-spec.org/acquisition".to_string(),
                            href: format!("{base}/books/{encoded_id}/download"),
                            media_type: "application/epub+zip".to_string(),
                            title: Some("Download EPUB".to_string()),
                        },
                        OpdsLink {
                            rel: "http://opds-spec.org/image".to_string(),
                            href: format!("{base}/books/{encoded_id}/cover"),
                            media_type: "image/jpeg".to_string(),
                            title: Some("Cover".to_string()),
                        },
                    ],
                }
            })
            .collect();

        OpdsFeed {
            id: feed_id.into(),
            title: title.into(),
            updated: None,
            icon: None,
            links: feed_links,
            entries,
        }
    }
}
