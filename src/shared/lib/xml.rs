//! A small XML tree (names without namespace prefixes) for reading the
//! XML inside hwpx and docx packages.

use quick_xml::events::Event;

#[derive(Clone, Debug, Default)]
pub struct Elem {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug)]
pub enum Node {
    Elem(Elem),
    Text(String),
}

fn local(s: &str) -> String {
    match s.rfind(':') {
        Some(i) => s[i + 1..].to_string(),
        None => s.to_string(),
    }
}

pub fn parse(data: &[u8]) -> Result<Elem, String> {
    let mut r = quick_xml::Reader::from_reader(data);
    r.config_mut().trim_text(false);
    let mut stack: Vec<Elem> = vec![Elem::default()];
    let mut buf = Vec::new();
    loop {
        let ev = r.read_event_into(&mut buf).map_err(|e| format!("XML: {e}"))?;
        match ev {
            Event::Start(e) => {
                stack.push(start(&e));
            }
            Event::Empty(e) => {
                let el = start(&e);
                stack.last_mut().unwrap().children.push(Node::Elem(el));
            }
            Event::End(_) => {
                if stack.len() > 1 {
                    let el = stack.pop().unwrap();
                    stack.last_mut().unwrap().children.push(Node::Elem(el));
                }
            }
            Event::Text(t) => {
                let s = t.xml10_content().into_owned();
                if !s.is_empty() {
                    stack.last_mut().unwrap().children.push(Node::Text(s));
                }
            }
            Event::GeneralRef(e) => {
                let name = e.into_inner().into_owned();
                let s = match name.as_str() {
                    "amp" => "&".to_string(),
                    "lt" => "<".to_string(),
                    "gt" => ">".to_string(),
                    "quot" => "\"".to_string(),
                    "apos" => "'".to_string(),
                    n if n.starts_with("#x") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32).map(String::from).unwrap_or_default(),
                    n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32).map(String::from).unwrap_or_default(),
                    _ => String::new(),
                };
                if !s.is_empty() {
                    stack.last_mut().unwrap().children.push(Node::Text(s));
                }
            }
            Event::CData(t) => {
                stack.last_mut().unwrap().children.push(Node::Text(t.into_inner().into_owned()));
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    while stack.len() > 1 {
        let el = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(Node::Elem(el));
    }
    let root = stack.pop().unwrap();
    root.children
        .into_iter()
        .find_map(|n| match n {
            Node::Elem(e) => Some(e),
            _ => None,
        })
        .ok_or_else(|| "XML: empty".to_string())
}

fn start(e: &quick_xml::events::BytesStart) -> Elem {
    let mut el = Elem { name: local(e.name().as_ref()), ..Default::default() };
    for a in e.attributes().flatten() {
        let v = a.unescape_value().map(|c| c.into_owned()).unwrap_or_else(|_| a.value.clone().into_owned());
        el.attrs.push((local(a.key.as_ref()), v));
    }
    el
}

impl Elem {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    pub fn attr_f(&self, name: &str) -> Option<f32> {
        self.attr(name)?.trim().parse().ok()
    }
    pub fn attr_i(&self, name: &str) -> Option<i64> {
        self.attr(name)?.trim().parse().ok()
    }
    pub fn elems(&self) -> impl Iterator<Item = &Elem> {
        self.children.iter().filter_map(|n| match n {
            Node::Elem(e) => Some(e),
            _ => None,
        })
    }
    pub fn child(&self, name: &str) -> Option<&Elem> {
        self.elems().find(|e| e.name == name)
    }
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Elem> + 'a {
        self.elems().filter(move |e| e.name == name)
    }
    /// The first element with this name anywhere below.
    pub fn find(&self, name: &str) -> Option<&Elem> {
        for e in self.elems() {
            if e.name == name {
                return Some(e);
            }
            if let Some(f) = e.find(name) {
                return Some(f);
            }
        }
        None
    }
    pub fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a Elem>) {
        for e in self.elems() {
            if e.name == name {
                out.push(e);
            } else {
                e.find_all(name, out);
            }
        }
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        for n in &self.children {
            match n {
                Node::Text(t) => s.push_str(t),
                Node::Elem(e) => s.push_str(&e.text()),
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_names_attrs_text() {
        let e = super::parse(br#"<?xml version="1.0"?><a:root xmlns:a="x" k="1 &amp; 2"><a:t>x &lt; y</a:t><b/></a:root>"#).unwrap();
        assert_eq!(e.name, "root");
        assert_eq!(e.attr("k"), Some("1 & 2"));
        assert_eq!(e.child("t").unwrap().text(), "x < y");
        assert!(e.child("b").is_some());
    }
}
