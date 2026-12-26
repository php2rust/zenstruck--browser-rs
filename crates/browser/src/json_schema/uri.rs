//! Upstream: justinrainbow/json-schema src/JsonSchema/Uri/UriResolver.php src/JsonSchema/Uri/UriRetriever.php src/JsonSchema/Uri/Retrievers/FileGetContents.php

use std::path::Path;
use std::{env, fs};

use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_URL, filter_var};
use php2rs_compatibility_tools::value::json::decode_object;
use php2rs_compatibility_tools::value::{Thrown, Value};

use super::node::Node;
use crate::Result;

/// The components of a URI. A query and a fragment that are not there are
/// `None`.
#[derive(Clone, Debug, Default)]
struct Components {
    scheme: String,
    authority: String,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

fn matches(pattern: &str, subject: &str) -> bool {
    Pcre::new(pattern.as_bytes())
        .is_ok_and(|pattern| pattern.is_match(subject.as_bytes()).unwrap_or(false))
}

fn parse(uri: &str) -> Components {
    let (rest, fragment) = match uri.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment.to_owned())),
        None => (uri, None),
    };
    let (rest, query) = match rest.split_once('?') {
        Some((rest, query)) => (rest, Some(query.to_owned())),
        None => (rest, None),
    };
    let (scheme, rest) = match rest.split_once(':') {
        Some((scheme, after)) if !scheme.is_empty() && !scheme.contains('/') => (scheme, after),
        _ => ("", rest),
    };
    let (authority, path) = rest.strip_prefix("//").map_or(("", rest), |rest| {
        rest.split_at(rest.find('/').unwrap_or(rest.len()))
    });

    Components {
        scheme: scheme.to_owned(),
        authority: authority.to_owned(),
        path: path.to_owned(),
        query,
        fragment,
    }
}

fn generate(components: &Components) -> String {
    let mut uri = format!(
        "{}://{}{}",
        components.scheme, components.authority, components.path
    );
    if let Some(query) = components.query.as_ref().filter(|query| !query.is_empty()) {
        uri.push('?');
        uri.push_str(query);
    }
    if let Some(fragment) = &components.fragment {
        uri.push('#');
        uri.push_str(fragment);
    }

    uri
}

fn file_uri(base: &str) -> String {
    let path = Path::new(base);
    let real = |path: &Path| {
        path.canonicalize()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    if path.is_file() {
        format!("file://{}", real(path))
    } else if path.is_dir() {
        format!("file://{}/", real(path))
    } else {
        let directory = env::current_dir().unwrap_or_default();
        format!("file://{}/{base}", directory.to_string_lossy())
    }
}

/// `resolve($uri, $baseUri)`.
pub fn resolve(uri: &str, base: Option<&str>) -> Result<String> {
    // treat non-uri base as local file path
    let base = base.map(|base| {
        let is_url = filter_var(&Value::string(base), FILTER_VALIDATE_URL, &Value::Int(0))
            .is_ok_and(|url| url.is_truthy());
        if is_url || matches("|^[^/]+://|u", base) {
            base.to_owned()
        } else {
            file_uri(base)
        }
    });
    if uri.is_empty() {
        return Ok(base.unwrap_or_default());
    }

    let components = parse(uri);
    if !components.scheme.is_empty() && components.scheme != "0" {
        return Ok(uri.to_owned());
    }

    let mut result = parse(&base.unwrap_or_default());
    result.path = combine(&components.path, &result.path)?;
    if components.fragment.is_some() {
        result.fragment = components.fragment;
    }

    Ok(generate(&result))
}

/// `combineRelativePathWithBasePath($relativePath, $basePath)`.
fn combine(relative: &str, base: &str) -> Result<String> {
    let relative = normalize(relative);
    if relative.is_empty() {
        return Ok(base.to_owned());
    }
    if relative.starts_with('/') {
        return Ok(relative);
    }

    let mut up = 1;
    let mut rest = relative.as_str();
    while let Some(after) = rest.strip_prefix("../") {
        up += 1;
        rest = after;
        while let Some(after) = rest.strip_prefix("./") {
            rest = after;
        }
    }
    let segments: Vec<_> = base.split('/').collect();
    if up >= segments.len() {
        return Err(Thrown::new(
            "JsonSchema\\Exception\\UriResolverException",
            format!("Unable to resolve URI '{relative}' from base '{base}'"),
            0,
        ));
    }

    Ok(format!(
        "{}/{rest}",
        segments[..segments.len() - up].join("/")
    ))
}

/// `normalizePath($path)`: without `./` and `//`.
fn normalize(path: &str) -> String {
    let mut result = String::with_capacity(path.len());
    let mut rest = path;
    let mut before = None;
    while let Some(first) = rest.chars().next() {
        if before != Some('.') && rest.starts_with("./") {
            before = Some('/');
            rest = &rest[2..];
        } else {
            result.push(first);
            before = Some(first);
            rest = &rest[first.len_utf8()..];
        }
    }

    result.replace("//", "/")
}

fn not_found(message: String) -> Thrown {
    Thrown::new(
        "JsonSchema\\Exception\\ResourceNotFoundException",
        message,
        0,
    )
}

/// `retrieve($uri, $baseUri)`: the schema of a local file, with its URI as its
/// `id`. A schema of another server is not read.
pub fn retrieve(uri: &str, base: Option<&str>) -> Result<Node> {
    let resolved = resolve(uri, base)?;
    let mut components = parse(&resolved);
    let fragment = components.fragment.take();
    let address = if fragment.is_some() {
        generate(&components)
    } else {
        resolved.clone()
    };

    let Some(path) = address.strip_prefix("file://") else {
        return Err(not_found(format!("JSON schema not found at {address}")));
    };
    let contents = fs::read(path).map_err(|_| {
        not_found(format!(
            "file_get_contents({address}): Failed to open stream: No such file or directory"
        ))
    })?;
    let schema = decode_object(&contents, 512, false).map_err(|error| {
        Thrown::new(
            "JsonSchema\\Exception\\JsonDecodingException",
            match error.code() {
                1 => "The maximum stack depth has been exceeded",
                2 => "Invalid or malformed JSON",
                3 => "Control character error, possibly incorrectly encoded",
                4 => "JSON syntax is malformed",
                5 => "Malformed UTF-8 characters, possibly incorrectly encoded",
                _ => "Syntax error",
            },
            error.code(),
        )
    })?;
    let mut schema = Node::from_value(&schema);

    // Use the JSON pointer if specified
    if let Some(fragment) = fragment.filter(|fragment| !matches!(fragment.as_str(), "" | "0")) {
        for name in fragment
            .split('/')
            .filter(|name| !matches!(*name, "" | "0"))
        {
            let name = name.replace("~1", "/").replace("~0", "~");
            schema = schema
                .get(&name)
                .filter(|node| node.is_truthy())
                .cloned()
                .ok_or_else(|| {
                    not_found(format!("Fragment \"{fragment}\" not found in {resolved}"))
                })?;
            if !schema.is_object() {
                return Err(not_found(format!(
                    "Fragment part \"{name}\" is no object  in {resolved}"
                )));
            }
        }
    }
    if let Node::Object(members) = &mut schema {
        members.retain(|(name, _)| name != "id");
        members.push(("id".to_owned(), Node::Text(resolved)));
    }

    Ok(schema)
}
