//! Small XML tree for untrusted documents, with inclusive Canonical XML 1.0 of any element.
//!
//! `signature::canonicalize_node` works on isolated fragments. A signature inside an envelope also
//! depends on where the element is: it inherits the namespaces of its ancestors, repeated
//! declarations are dropped, and the signatures of the inner documents are part of the content
//! (W3C `REC-xml-c14n-20010315` §2.2 and §2.3). This module implements those rules.

use crate::error::{Error, Result};
use quick_xml::escape::unescape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

/// Deepest nesting accepted; SII documents stay below 15 levels.
const MAX_DEPTH: usize = 64;

/// Namespaces in scope by prefix; the default one has the empty prefix.
pub(crate) type Namespaces = BTreeMap<String, String>;

/// Parsed XML document.
pub(crate) struct Document {
    text: String,
    root: Element,
}

/// Element of a [`Document`].
pub(crate) struct Element {
    name: String,
    namespaces: Namespaces,
    /// Attributes that are not namespace declarations, with their references resolved.
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
    span: Range<usize>,
}

enum Node {
    Element(Element),
    Text(String),
    Instruction(String),
}

/// Element together with the namespaces declared by its ancestors.
pub(crate) struct Located<'a> {
    pub(crate) element: &'a Element,
    /// Every namespace in scope at the parent.
    pub(crate) inherited: Namespaces,
    /// Only what the parent itself declares: the scope once the parent is extracted to its own file.
    pub(crate) from_parent: Namespaces,
}

impl Document {
    /// Parses a document encoded in UTF-8 or ISO-8859-1.
    pub(crate) fn parse(xml: &[u8]) -> Result<Self> {
        // An XML processor reads every line break as a single line feed.
        let text = decode(xml)?.replace("\r\n", "\n").replace('\r', "\n");
        let root = parse_root(&text)?;
        Ok(Self { text, root })
    }

    pub(crate) const fn root(&self) -> &Element {
        &self.root
    }

    /// Returns the root as the starting point to walk down with [`Located::child`].
    pub(crate) const fn located_root(&self) -> Located<'_> {
        Located {
            element: &self.root,
            inherited: Namespaces::new(),
            from_parent: Namespaces::new(),
        }
    }

    /// Returns the text of an element exactly as it is written in the document.
    pub(crate) fn source(&self, element: &Element) -> &str {
        self.text.get(element.span.clone()).unwrap_or_default()
    }

    /// Returns every element that satisfies `matches`, in document order.
    pub(crate) fn find_all(&self, matches: &dyn Fn(&Element) -> bool) -> Vec<Located<'_>> {
        let mut found = Vec::new();
        collect(self.located_root(), matches, &mut found);
        found
    }
}

fn collect<'a>(
    located: Located<'a>,
    matches: &dyn Fn(&Element) -> bool,
    found: &mut Vec<Located<'a>>,
) {
    let children: Vec<_> = located
        .element
        .elements()
        .map(|child| located.child(child))
        .collect();
    if matches(located.element) {
        found.push(located);
    }
    for child in children {
        collect(child, matches, found);
    }
}

impl<'a> Located<'a> {
    /// Locates a direct child of this element.
    pub(crate) fn child(&self, element: &'a Element) -> Self {
        let mut inherited = self.inherited.clone();
        inherited.extend(self.element.namespaces.clone());
        Self {
            element,
            inherited,
            from_parent: self.element.namespaces.clone(),
        }
    }
}

impl Element {
    /// Returns the name without prefix.
    pub(crate) fn local_name(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or(&self.name)
    }

    /// Returns the `ID` attribute.
    pub(crate) fn id(&self) -> Option<&str> {
        self.attribute("ID")
            .or_else(|| self.attribute("Id"))
            .or_else(|| self.attribute("id"))
    }

    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) | Node::Instruction(_) => None,
        })
    }

    /// Returns the first direct child with this name.
    pub(crate) fn child(&self, local_name: &str) -> Option<&Element> {
        self.elements()
            .find(|element| element.local_name() == local_name)
    }

    /// Returns the trimmed text of the first direct child with this name.
    pub(crate) fn child_text(&self, local_name: &str) -> Option<String> {
        self.child(local_name).map(Self::text)
    }

    /// Returns the trimmed text directly inside this element.
    pub(crate) fn text(&self) -> String {
        let text: String = self
            .children
            .iter()
            .filter_map(|node| match node {
                Node::Text(text) => Some(text.as_str()),
                Node::Element(_) | Node::Instruction(_) => None,
            })
            .collect();
        text.trim().to_string()
    }

    fn is_same(&self, other: &Self) -> bool {
        self.span == other.span
    }

    /// Returns the namespaces this element declares.
    pub(crate) const fn namespaces(&self) -> &Namespaces {
        &self.namespaces
    }
}

/// Canonical form of `element` when `inherited` is in scope around it, without comments.
///
/// `excluded` is the `<Signature>` the enveloped-signature transform removes, if it is inside.
pub(crate) fn canonicalize(
    element: &Element,
    inherited: &Namespaces,
    excluded: Option<&Element>,
) -> Vec<u8> {
    let mut out = String::new();
    write_canonical(element, inherited, &Namespaces::new(), excluded, &mut out);
    out.into_bytes()
}

fn write_canonical(
    element: &Element,
    inherited: &Namespaces,
    rendered: &Namespaces,
    excluded: Option<&Element>,
    out: &mut String,
) {
    if excluded.is_some_and(|signature| signature.is_same(element)) {
        return;
    }
    let mut in_scope = inherited.clone();
    in_scope.extend(element.namespaces.clone());

    out.push('<');
    out.push_str(&element.name);
    let mut now_rendered = rendered.clone();
    // `BTreeMap` order is the canonical one: the default namespace first, then by prefix.
    for (prefix, uri) in &in_scope {
        let already = rendered.get(prefix).map_or("", String::as_str);
        if already == uri || prefix == "xml" {
            continue;
        }
        let name = if prefix.is_empty() {
            "xmlns".to_string()
        } else {
            format!("xmlns:{prefix}")
        };
        push_attribute(&name, uri, out);
        now_rendered.insert(prefix.clone(), uri.clone());
    }
    let mut attributes: Vec<_> = element.attributes.iter().collect();
    attributes.sort_by_key(|(name, _)| attribute_order(name, &in_scope));
    for (name, value) in attributes {
        push_attribute(name, value, out);
    }
    out.push('>');
    for node in &element.children {
        match node {
            Node::Element(child) => {
                write_canonical(child, &in_scope, &now_rendered, excluded, out);
            }
            Node::Text(text) => push_text(text, out),
            Node::Instruction(content) => {
                out.push_str("<?");
                out.push_str(content);
                out.push_str("?>");
            }
        }
    }
    out.push_str("</");
    out.push_str(&element.name);
    out.push('>');
}

/// Attributes sort by namespace URI and then by local name; those without prefix go first.
fn attribute_order(name: &str, in_scope: &Namespaces) -> (String, String) {
    name.split_once(':').map_or_else(
        || (String::new(), name.to_string()),
        |(prefix, local)| {
            let uri = in_scope.get(prefix).cloned().unwrap_or_default();
            (uri, local.to_string())
        },
    )
}

fn push_attribute(name: &str, value: &str, out: &mut String) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
    out.push('"');
}

fn push_text(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            other => out.push(other),
        }
    }
}

fn parse_root(text: &str) -> Result<Element> {
    let mut reader = Reader::from_str(text);
    let mut open: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    loop {
        let start = position(&reader)?;
        let event = reader.read_event().map_err(|e| Error::Xml(e.to_string()))?;
        let end = position(&reader)?;
        match event {
            Event::Start(tag) => {
                if open.len() >= MAX_DEPTH {
                    return Err(Error::Xml("document is nested too deeply".into()));
                }
                open.push(new_element(&tag, start..end)?);
            }
            Event::Empty(tag) => {
                let element = new_element(&tag, start..end)?;
                attach(element, &mut open, &mut root)?;
            }
            Event::End(_) => {
                let mut element = open
                    .pop()
                    .ok_or_else(|| Error::Xml("unexpected closing tag".into()))?;
                element.span.end = end;
                attach(element, &mut open, &mut root)?;
            }
            Event::Text(content) => {
                let content = content
                    .unescape()
                    .map_err(|e| Error::Xml(e.to_string()))?
                    .into_owned();
                push_node(&mut open, Node::Text(content));
            }
            Event::CData(content) => {
                let content = String::from_utf8_lossy(&content).into_owned();
                push_node(&mut open, Node::Text(content));
            }
            Event::PI(content) => {
                let content = String::from_utf8_lossy(&content).into_owned();
                push_node(&mut open, Node::Instruction(content));
            }
            // A DTD can define entities; SII documents never carry one.
            Event::DocType(_) => return Err(Error::Xml("DOCTYPE is not allowed".into())),
            Event::Decl(_) | Event::Comment(_) => {}
            Event::Eof => break,
        }
    }
    if !open.is_empty() {
        return Err(Error::Xml("document is truncated".into()));
    }
    root.ok_or_else(|| Error::Xml("document has no root element".into()))
}

fn position(reader: &Reader<&[u8]>) -> Result<usize> {
    usize::try_from(reader.buffer_position()).map_err(|e| Error::Xml(e.to_string()))
}

fn push_node(open: &mut [Element], node: Node) {
    if let Some(parent) = open.last_mut() {
        parent.children.push(node);
    }
}

fn attach(element: Element, open: &mut [Element], root: &mut Option<Element>) -> Result<()> {
    if let Some(parent) = open.last_mut() {
        parent.children.push(Node::Element(element));
    } else if root.is_none() {
        *root = Some(element);
    } else {
        return Err(Error::Xml("document has more than one root element".into()));
    }
    Ok(())
}

fn new_element(tag: &BytesStart<'_>, span: Range<usize>) -> Result<Element> {
    let mut namespaces = Namespaces::new();
    let mut attributes = Vec::new();
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|e| Error::Xml(e.to_string()))?;
        let name = String::from_utf8_lossy(attribute.key.as_ref()).into_owned();
        // Literal blanks become spaces; the ones written as character references do not.
        let raw = String::from_utf8_lossy(&attribute.value).replace(['\n', '\t'], " ");
        let value = unescape(&raw)
            .map_err(|e| Error::Xml(e.to_string()))?
            .into_owned();
        if name == "xmlns" {
            namespaces.insert(String::new(), value);
        } else if let Some(prefix) = name.strip_prefix("xmlns:") {
            namespaces.insert(prefix.to_string(), value);
        } else {
            attributes.push((name, value));
        }
    }
    Ok(Element {
        name: String::from_utf8_lossy(tag.name().as_ref()).into_owned(),
        namespaces,
        attributes,
        children: Vec::new(),
        span,
    })
}

/// Decodes a document as UTF-8 when it is valid, and as ISO-8859-1 otherwise.
///
/// The declaration is not enough: many issuers write `ISO-8859-1` and send UTF-8.
pub(crate) fn decode(xml: &[u8]) -> Result<String> {
    let xml = xml.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(xml);
    if let Ok(text) = std::str::from_utf8(xml) {
        return Ok(text.to_string());
    }
    if declared_encoding(xml).is_some_and(|name| name.eq_ignore_ascii_case("utf-8")) {
        return Err(Error::Xml("document declares UTF-8 but is not".into()));
    }
    Ok(decode_iso_8859_1(xml))
}

/// Every byte of ISO-8859-1 is the Unicode character with the same number.
pub(crate) fn decode_iso_8859_1(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

/// Encodes a document in ISO-8859-1. A character outside it becomes a numeric reference, which an
/// XML processor reads as the same character, so signatures stay valid.
pub(crate) fn encode_iso_8859_1(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        if let Ok(byte) = u8::try_from(u32::from(c)) {
            out.push(byte);
        } else {
            out.extend_from_slice(format!("&#{};", u32::from(c)).as_bytes());
        }
    }
    out
}

/// Returns the document in the encoding it declares when that is ISO-8859-1, or as it is.
pub(crate) fn to_declared_encoding(xml: &[u8]) -> Cow<'_, [u8]> {
    let declares_latin =
        declared_encoding(xml).is_some_and(|name| name.eq_ignore_ascii_case("iso-8859-1"));
    match std::str::from_utf8(xml) {
        Ok(text) if declares_latin && !xml.is_ascii() => Cow::Owned(encode_iso_8859_1(text)),
        _ => Cow::Borrowed(xml),
    }
}

fn declared_encoding(xml: &[u8]) -> Option<String> {
    let head = decode_iso_8859_1(xml.get(..xml.len().min(200))?);
    let declaration = head
        .trim_start()
        .strip_prefix("<?xml")?
        .split("?>")
        .next()?;
    let value = declaration.split("encoding").nth(1)?;
    let value = value.trim_start().strip_prefix('=')?.trim_start();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    value.split(quote).nth(1).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canonical(xml: &str, id: &str) -> String {
        let doc = Document::parse(xml.as_bytes()).expect("valid XML");
        let found = doc.find_all(&|element| element.id() == Some(id));
        let located = found.first().expect("element with the ID");
        String::from_utf8(canonicalize(located.element, &located.inherited, None)).expect("UTF-8")
    }

    #[test]
    fn inherited_namespaces_are_rendered_on_the_first_element() {
        assert_eq!(
            canonical(
                "<E xmlns=\"urn:d\" xmlns:x=\"urn:x\" x:l=\"1\"><S ID=\"a\"><T/></S></E>",
                "a"
            ),
            "<S xmlns=\"urn:d\" xmlns:x=\"urn:x\" ID=\"a\"><T></T></S>"
        );
    }

    #[test]
    fn repeated_declarations_are_dropped_and_new_ones_kept() {
        assert_eq!(
            canonical(
                "<E xmlns=\"urn:d\"><S ID=\"a\"><D xmlns=\"urn:d\"><G xmlns=\"urn:g\"/></D></S></E>",
                "a"
            ),
            "<S xmlns=\"urn:d\" ID=\"a\"><D><G xmlns=\"urn:g\"></G></D></S>"
        );
    }

    #[test]
    fn inner_signatures_are_content() {
        let ns = "http://www.w3.org/2000/09/xmldsig#";
        let xml = format!("<E><S ID=\"a\"><Signature xmlns=\"{ns}\">x</Signature></S></E>");
        assert!(canonical(&xml, "a").contains(">x</Signature>"));
    }

    #[test]
    fn attributes_text_and_line_breaks_follow_the_standard() {
        assert_eq!(
            canonical(
                "<S b='2' ID='a' a='x\ty &quot;&#10;'>1 &gt; 0\r\n<!-- c --><![CDATA[<&]]></S>",
                "a"
            ),
            "<S ID=\"a\" a=\"x y &quot;&#xA;\" b=\"2\">1 &gt; 0\n&lt;&amp;</S>"
        );
    }

    #[test]
    fn hostile_or_broken_documents_are_errors() {
        let deep = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
        for xml in [
            "",
            "text",
            "<a>",
            "<a></b>",
            "<a/><b/>",
            "<!DOCTYPE a [<!ENTITY e \"x\">]><a>&e;</a>",
            "<a>&unknown;</a>",
            deep.as_str(),
        ] {
            assert!(Document::parse(xml.as_bytes()).is_err(), "{xml:.40}");
        }
    }

    #[test]
    fn encodings_round_trip() {
        let text = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a>PEÑA €</a>";
        let encoded = encode_iso_8859_1(text);
        assert!(encoded.windows(4).any(|w| w == b"PE\xD1A"));
        let doc = Document::parse(&encoded).expect("ISO-8859-1");
        assert_eq!(doc.root().text(), "PEÑA €");
        assert_eq!(
            Document::parse(text.as_bytes())
                .expect("UTF-8")
                .root()
                .text(),
            "PEÑA €"
        );
        assert_eq!(*to_declared_encoding(text.as_bytes()), *encoded);
        assert_eq!(*to_declared_encoding(&encoded), *encoded);
        let utf8 = text.replace("ISO-8859-1", "UTF-8");
        assert_eq!(*to_declared_encoding(utf8.as_bytes()), *utf8.as_bytes());
        assert!(decode(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><a>\xD1</a>").is_err());
    }
}
