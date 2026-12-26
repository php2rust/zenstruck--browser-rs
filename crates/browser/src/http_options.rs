//! Upstream: zenstruck/browser src/Browser/HttpOptions.php

use php2rs_compatibility_tools::value::json::{JSON_THROW_ON_ERROR, encode};
use php2rs_compatibility_tools::value::url::{http_build_query, parse_url};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_http_foundation::header_utils::parse_query;
use symfony_http_foundation::uploaded_file::UploadedFile;

use crate::Result;
use crate::error::invalid_argument;
use crate::json::encode_exception;

/// The value of the option `json`.
#[derive(Clone, Debug, Default, PartialEq)]
enum JsonBody {
    #[default]
    Unset,
    /// The JSON headers without a body.
    Empty,
    Value(Value),
}

/// The options of a request: its headers, query, files, server variables and
/// body.
///
/// PHP takes also an array of options. Here each option has a method. PHP
/// also lets an application extend the class. Here a function gives the
/// options of an application: `impl From<YourOptions> for HttpOptions`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HttpOptions {
    headers: PhpArray,
    query: PhpArray,
    files: PhpArray,
    server: PhpArray,
    body: Value,
    json: JsonBody,
    ajax: bool,
}

#[expect(clippy::wrong_self_convention, reason = "the names of the PHP methods")]
impl HttpOptions {
    /// Without headers, query, files, server variables and body.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Options with a JSON body, or only the JSON headers for a null.
    #[must_use]
    pub fn json(body: impl Into<Value>) -> Self {
        Self::new().as_json(body)
    }

    /// Options of a request that JavaScript makes.
    #[must_use]
    pub fn ajax() -> Self {
        Self::new().as_ajax()
    }

    /// Both [`Self::json`] and [`Self::ajax`].
    #[must_use]
    pub fn json_ajax(body: impl Into<Value>) -> Self {
        Self::json(body).as_ajax()
    }

    /// These options with those of `options` on top.
    #[must_use]
    pub fn merge(mut self, options: impl Into<Self>) -> Self {
        let other = options.into();

        // merge array options
        self.headers = PhpArray::merge(&[&self.headers, &other.headers]);
        self.query = PhpArray::merge(&[&self.query, &other.query]);
        self.files = PhpArray::merge(&[&self.files, &other.files]);
        self.server = PhpArray::merge(&[&self.server, &other.server]);

        // override value options only if different from default
        if !other.body.is_null() {
            self.body = other.body;
        }
        if other.json != JsonBody::Unset {
            self.json = other.json;
        }
        self.ajax |= other.ajax;

        self
    }

    /// Adds a request header.
    #[must_use]
    pub fn with_header(mut self, header: &str, value: &str) -> Self {
        self.headers.insert(header, Value::string(value));
        self
    }

    /// Sets the request headers.
    #[must_use]
    pub fn with_headers(mut self, headers: PhpArray) -> Self {
        self.headers = headers;
        self
    }

    /// Sets the query parameters.
    #[must_use]
    pub fn with_query(mut self, query: PhpArray) -> Self {
        self.query = query;
        self
    }

    /// Sets the server variables.
    #[must_use]
    pub fn with_server(mut self, server: PhpArray) -> Self {
        self.server = server;
        self
    }

    /// Sets the files of the request, by their field names.
    #[must_use]
    pub fn with_files(
        mut self,
        files: impl IntoIterator<Item = (impl Into<Key>, UploadedFile)>,
    ) -> Self {
        self.files = PhpArray::new();
        for (name, file) in files {
            self.files.insert(name, Value::new_object(file));
        }
        self
    }

    /// Sets the body: a text, or an array of request parameters.
    #[must_use]
    pub fn with_body(mut self, body: impl Into<Value>) -> Self {
        self.body = body.into();
        self
    }

    /// Sets a JSON body, or only the JSON headers for a null.
    #[must_use]
    pub fn as_json(mut self, body: impl Into<Value>) -> Self {
        self.json = match body.into() {
            Value::Null => JsonBody::Empty,
            body => JsonBody::Value(body),
        };
        self
    }

    /// Sets the header `X-Requested-With` that a JavaScript request has.
    #[must_use]
    pub const fn as_ajax(mut self) -> Self {
        self.ajax = true;
        self
    }

    /// `url` with the query parameters of these options.
    ///
    /// # Errors
    ///
    /// An `InvalidArgumentException` for a text that is not a URL.
    pub fn add_query_to_url(&self, url: &str) -> Result<String> {
        let parts = parse_url(url.as_bytes())
            .ok_or_else(|| invalid_argument(format!("Url \"{url}\" is invalid.")))?;
        let query = match &parts.query {
            Some(query) => parse_query(query, false, b"&")
                .map_err(|error| invalid_argument(error.to_string()))?,
            None => PhpArray::new(),
        };

        // merge query on url with the query option
        let query =
            http_build_query(&PhpArray::merge(&[&query, &self.query]), b"&").unwrap_or_default();

        let mut url = Vec::new();
        if let Some(scheme) = &parts.scheme {
            url.extend_from_slice(scheme);
            url.extend_from_slice(b"://");
        }
        let user = parts.user.as_deref().unwrap_or_default();
        url.extend_from_slice(user);
        if let Some(pass) = &parts.pass {
            url.push(b':');
            url.extend_from_slice(pass);
        }
        if parts.pass.is_some() || !matches!(user, b"" | b"0") {
            url.push(b'@');
        }
        url.extend_from_slice(parts.host.as_deref().unwrap_or_default());
        if let Some(port) = parts.port {
            url.extend_from_slice(format!(":{port}").as_bytes());
        }
        url.extend_from_slice(parts.path.as_deref().unwrap_or_default());
        if !matches!(query.as_slice(), b"" | b"0") {
            url.push(b'?');
            url.extend_from_slice(&query);
        }
        if let Some(fragment) = &parts.fragment {
            url.push(b'#');
            url.extend_from_slice(fragment);
        }

        Ok(String::from_utf8_lossy(&url).into_owned())
    }

    /// The request parameters: a body that is an array.
    pub fn parameters(&self) -> PhpArray {
        self.body.as_array().cloned().unwrap_or_default()
    }

    /// The files of the request.
    pub const fn files(&self) -> &PhpArray {
        &self.files
    }

    /// The server variables, with those of the headers.
    pub fn server(&self) -> PhpArray {
        let mut headers = PhpArray::new();
        for (name, value) in self.headers.iter() {
            let name = String::from_utf8_lossy(&name.bytes())
                .replace('-', "_")
                .to_uppercase();
            headers.insert(name.as_str(), value.clone());
        }
        let mut add = |name: &str, value: &str| {
            if !headers.contains_key(&Key::from(name)) {
                headers.insert(name, Value::string(value));
            }
        };
        if self.json != JsonBody::Unset {
            add("ACCEPT", "application/json");
            add("CONTENT_TYPE", "application/json");
        }
        if self.ajax {
            add("X_REQUESTED_WITH", "XMLHttpRequest");
        }

        let mut server = self.server.clone();
        for (name, value) in headers.iter() {
            let name = String::from_utf8_lossy(&name.bytes()).into_owned();
            // content type header cannot have HTTP_ prefix
            let name = if name == "CONTENT_TYPE" {
                name
            } else {
                format!("HTTP_{name}")
            };
            server.insert(name.as_str(), value.clone());
        }

        server
    }

    /// The body, if it is not an array.
    ///
    /// # Errors
    ///
    /// A `JsonException` for a value that JSON cannot have.
    pub fn body(&self) -> Result<Option<Value>> {
        if self.body.as_array().is_some() {
            // when body is array, it's used as the request parameters
            return Ok(None);
        }

        match &self.json {
            JsonBody::Unset => Ok((!self.body.is_null()).then(|| self.body.clone())),
            JsonBody::Empty => Ok(None),
            JsonBody::Value(value) => encode(value, JSON_THROW_ON_ERROR, 512)
                .map_err(encode_exception)
                .map(|encoded| encoded.json.map(Value::string)),
        }
    }
}
