//! Upstream: justinrainbow/json-schema src/JsonSchema/Entity/JsonPointer.php

use php2rs_compatibility_tools::value::numeric::{is_numeric, string_to_int};

use crate::assert::translate;

/// The name or the index that a constraint adds to a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    None,
    Name(String),
    Index(usize),
}

impl Segment {
    pub fn text(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Name(name) => name.clone(),
            Self::Index(index) => index.to_string(),
        }
    }
}

/// A file name and the path in its document.
#[derive(Clone, Debug, Default)]
pub struct JsonPointer {
    pub file: String,
    pub path: Vec<String>,
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
        .collect()
}

impl JsonPointer {
    pub fn new(reference: &str) -> Self {
        let (file, path) = reference.split_once('#').unwrap_or((reference, ""));
        let names = pairs(&[("~1", "/"), ("~0", "~"), ("%25", "%")]);

        Self {
            file: file.to_owned(),
            path: path
                .trim_matches('/')
                .split('/')
                .map(|name| translate(name, &names))
                .filter(|name| !name.is_empty())
                .collect(),
        }
    }

    /// `incrementPath($path, $i)`.
    pub fn with(&self, segment: &Segment) -> Self {
        let mut pointer = self.clone();
        let name = segment.text();
        if !name.is_empty() {
            pointer.path.push(name);
        }

        pointer
    }

    /// `getPropertyPathAsString()`.
    pub fn path_text(&self) -> String {
        let names = pairs(&[("/", "~1"), ("~", "~0"), ("%", "%25")]);
        let path: Vec<_> = self
            .path
            .iter()
            .map(|name| translate(name, &names))
            .collect();

        format!("#/{}", path.join("/"))
            .trim_end_matches('/')
            .to_owned()
    }

    pub fn text(&self) -> String {
        format!("{}{}", self.file, self.path_text())
    }

    /// The `pointer` of an error.
    pub fn fragment(&self) -> String {
        self.text().trim_start_matches('#').to_owned()
    }

    /// `convertJsonPointerIntoPropertyPath()`: the `property` of an error.
    pub fn property_path(&self) -> String {
        let path: String = self
            .path
            .iter()
            .map(|name| {
                if is_numeric(name.as_bytes()) {
                    format!("[{}]", string_to_int(name.as_bytes()))
                } else {
                    format!(".{name}")
                }
            })
            .collect();

        path.trim_matches('.').to_owned()
    }
}
