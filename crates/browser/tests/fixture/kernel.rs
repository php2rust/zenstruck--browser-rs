//! Upstream's test kernel, without the Playwright bundle, on the classes
//! PHP declared when `data/kernel.json` was recorded (`scripts/record.sh
//! kernel`), with the Rust constructors of the services.
//!
//! The kernel builds its container at each boot, in a directory of the test
//! case.
//!
//! Upstream: zenstruck/browser tests/Fixture/Kernel.php tests/Fixture/CustomException.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel API shares bundles, containers and the class registry (Arc)"
)]

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::{Arc, LazyLock, Once};
use std::{fs, result};

use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::{Handle, Key, PhpArray, PhpString, Value, json, php_array};
use serde_json::Value as Json;
use symfony_config::composer;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::class_metadata::{
    ClassRegistry, FunctionMetadata, Implementation,
};
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::kernel::{BundleClasses, BundleInterface};
use symfony_dependency_injection::loader::SharedContainer;
use symfony_dependency_injection::loader::configurator::ContainerConfigurator;
use symfony_dependency_injection::{closure, env_var_classes, recorded_classes, service_locator};
use symfony_framework_bundle::FrameworkBundle;
use symfony_framework_bundle::dependency_injection::configuration::Platform;
use symfony_framework_bundle::kernel::{MicroAppKernel, MicroKernelSubclass};
use symfony_http_foundation::exception::Error as HttpError;
use symfony_http_foundation::file_bag::uploaded_file;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::header_utils::make_disposition;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::request::{ContentValue, Request};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::{Controller, ControllerResult, Parameter, as_request};
use symfony_http_kernel::controller_resolver::{Class, ClassRegistry as Controllers, Method};
use symfony_http_kernel::exception::{PhpClass, PhpException, Throwable};
use symfony_http_kernel::program::{self, Program};
use symfony_http_kernel::user_exception::{ExceptionClass, ParentClass, UserException};
use symfony_routing::loader::configurator::{AddTrait as _, RouteTrait as _, RoutingConfigurator};
use symfony_security_bundle::services::object::ServiceObject;
use symfony_security_bundle::{Security, SecurityBundle};
use symfony_security_core::user::user_interface::PasswordAuthenticatedUserInterface;

use super::navigation;

pub const CLASS: &str = "Zenstruck\\Browser\\Tests\\Fixture\\Kernel";
pub const CUSTOM_EXCEPTION: &str = "Zenstruck\\Browser\\Tests\\Fixture\\CustomException";
const REQUEST: &str = "Symfony\\Component\\HttpFoundation\\Request";
const SECURITY: &str = "Symfony\\Bundle\\SecurityBundle\\Security";

/// `data/kernel.json`.
pub static DATA: LazyLock<Json> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/kernel.json")).expect("the recording")
});

/// `file_get_contents(__DIR__.'/files/'.$name)`.
pub fn file(name: &str) -> &'static str {
    match name {
        "page1.html" => include_str!("../fixtures/files/page1.html"),
        "login.html" => include_str!("../fixtures/files/login.html"),
        "javascript.html" => include_str!("../fixtures/files/javascript.html"),
        "xml.xml" => include_str!("../fixtures/files/xml.xml"),
        name => panic!("{name} is not a file of the kernel"),
    }
}

/// An empty ZIP archive. Upstream has a file; this repository has no binary
/// files.
pub const ZIP: &[u8] = b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";

fn strings(value: &Json) -> Vec<String> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

fn platform() -> Platform {
    Platform {
        extensions: strings(&DATA["platform"]["extensions"]),
    }
}

/// The recorded install, once in the process, and the controllers, which
/// each thread declares.
fn install() {
    thread_local! {
        static CONTROLLERS: Once = const { Once::new() };
    }
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let versions = recorded_classes::installed_versions(&DATA["versions"]);
        composer::set_installed_versions(
            versions
                .iter()
                .map(|(name, version)| (name.as_str(), version.as_deref())),
        );
        composer::set_dev_requirements(
            DATA["dev"]
                .as_array()
                .expect("dev")
                .iter()
                .filter_map(Json::as_str),
        );
    });
    CONTROLLERS.with(|once| once.call_once(|| program::declare(program())));
}

/// The classes PHP declared, with the Rust constructors of the services.
fn classes(root: &str) -> ClassRegistry {
    let mut registry = recorded_classes::registry(&DATA["classes"], root);
    registry.adopt_implementations(&symfony_framework_bundle::run_time_classes());
    registry.adopt_implementations(&symfony_security_bundle::run_time_classes());
    env_var_classes::register_classes(&mut registry);
    service_locator::register_classes(&mut registry);
    for name in strings(&DATA["functions"]) {
        if registry.function(&name).is_none() {
            registry.add_function(FunctionMetadata {
                name,
                ..FunctionMetadata::default()
            });
        }
    }
    // The factory of the entries of the argument locators that are not references.
    registry.add_function(FunctionMetadata {
        name: "current".to_owned(),
        implementation: Some(Implementation::new(|arguments| {
            Ok(match arguments.get(&Key::Int(0)) {
                Some(Value::Array(array)) => array
                    .iter()
                    .next()
                    .map_or(Value::Bool(false), |(_, value)| value.clone()),
                _ => Value::Null,
            })
        })),
        ..FunctionMetadata::default()
    });
    closure::register_classes(&mut registry);

    registry
}

pub(super) type Action<T = Response> = result::Result<T, Throwable>;

pub(super) fn http(error: HttpError) -> Throwable {
    Arc::new(error)
}

/// A public method of the kernel.
pub(super) fn action(
    class: &str,
    name: &str,
    parameters: Vec<Parameter>,
    body: impl Fn(&[Value]) -> Action + Send + Sync + 'static,
) -> Method {
    let full_name = format!("{class}::{name}");
    let message = format!("Non-static method {full_name}() cannot be called statically");
    let unbound = Controller::new(move |_| {
        Err(PhpException::new(PhpClass::Error, message.clone()).throwable())
    })
    .with_name(&full_name)
    .with_parameters(parameters);

    Method::new(name, unbound).with_this(move |_, arguments| {
        body(arguments).map(|response| ControllerResult::Response(Handle::new(response)))
    })
}

/// A public method of the kernel with the parameter `Request $request`.
pub(super) fn request_action(class: &str, name: &str, body: fn(&mut Request) -> Action) -> Method {
    action(
        class,
        name,
        vec![Parameter::new("request").typed(REQUEST)],
        move |arguments| {
            let request = arguments.first().and_then(as_request).expect("a request");
            request.with_mut(body)
        },
    )
}

fn respond(content: impl Into<PhpString>, content_type: Option<&str>) -> Action {
    let content = inject_turbo(content.into(), content_type);
    let headers = content_type.map(|content_type| ("Content-Type", PhpString::from(content_type)));
    let headers = ResponseHeaderBag::new(headers).map_err(http)?;

    Response::new(Some(content), 200, headers).map_err(http)
}

/// `InjectTurbo`: loads Turbo in the page, if the test wants it.
pub(super) fn inject_turbo(content: PhpString, content_type: Option<&str>) -> PhpString {
    if !TURBO.get() || content_type.is_some_and(|content_type| content_type != "text/html") {
        return content;
    }

    content
        .to_string_lossy()
        .replace("</head>", "<script src=\"/turbo.js\"></script></head>")
        .into()
}

pub(super) fn redirect(url: &str) -> Action {
    redirect_with(url, 302)
}

pub(super) fn redirect_with(url: &str, status: i64) -> Action {
    const NO_HEADERS: [(&str, PhpString); 0] = [];

    RedirectResponse::new(url, status, NO_HEADERS)
        .map(Response::from)
        .map_err(http)
}

fn json_response(data: Value, is_json: bool, content_type: Option<PhpString>) -> Action {
    let headers = content_type.map(|content_type| ("Content-Type", content_type));

    JsonResponse::new(data, 200, headers, is_json)
        .map(Response::from)
        .map_err(|error| Arc::new(error) as Throwable)
}

fn custom_exception() -> Throwable {
    static EXCEPTION: LazyLock<Arc<ExceptionClass>> = LazyLock::new(|| {
        Arc::new(
            ExceptionClass::new(CUSTOM_EXCEPTION)
                .extends(ParentClass::Builtin(PhpClass::RuntimeException)),
        )
    });

    UserException::new(Arc::clone(&EXCEPTION), "exception thrown").throwable()
}

fn page1(request: &mut Request) -> Action {
    if request.query().has("start-session") {
        let session = request.get_session().map_err(http)?;
        session.set("key", Value::string("value")).map_err(http)?;
    }

    let page = PAGE1.with_borrow(Clone::clone);

    respond(page.as_deref().unwrap_or_else(|| file("page1.html")), None)
}

fn read_session(request: &mut Request) -> Action {
    let session = request.get_session().map_err(http)?;
    let value = session.get("key", Value::Null).map_err(http)?;

    respond(
        value
            .to_php_string()
            .filter(|_| !value.is_null())
            .unwrap_or_else(|| "(none)".into()),
        None,
    )
}

fn original_name(file: &Value) -> Value {
    uploaded_file(file).map_or(Value::Null, |file| {
        Value::String(file.get_client_original_name().clone())
    })
}

fn submit_form(request: &mut Request) -> Action {
    let mut result = request.request().all().clone();
    match request
        .request()
        .get_string("submit_1", "")
        .map_err(http)?
        .as_bytes()
    {
        b"e" => return Err(PhpException::new(PhpClass::RuntimeException, "fail!").throwable()),
        b"r" => return redirect("/redirect1"),
        _ => {}
    }
    for (name, file) in request.files().all().iter() {
        let value = match file {
            Value::Array(files) => PhpArray::list(files.values().map(original_name)).into(),
            file => original_name(file),
        };
        if value.is_truthy() {
            result.insert(name.clone(), value);
        }
    }

    json_response(result.into(), false, None)
}

fn content(request: &mut Request) -> result::Result<PhpString, Throwable> {
    match request.get_content(false).map_err(http)? {
        ContentValue::String(content) => Ok(content),
        ContentValue::Resource(_) => Ok(PhpString::default()),
    }
}

fn http_method(request: &mut Request) -> Action {
    let content = content(request)?;
    let mut headers = PhpArray::new();
    for (name, values) in request.headers().all().iter() {
        let values = values
            .iter()
            .map(|value| value.clone().map_or(Value::Null, Value::String));
        headers.insert(name.clone(), Value::from(PhpArray::list(values)));
    }
    let data = php_array![
        "method" => request.get_method().map_err(http)?,
        "headers" => headers,
        "query" => request.query().all().clone(),
        "attributes" => request.attributes().all().clone(),
        "files" => request.files().all().clone(),
        "server" => request.server().all().clone(),
        "request" => request.request().all().clone(),
        "content" => json::decode_assoc(content.as_bytes(), 512, false).unwrap_or_default(),
        "ajax" => request.is_xml_http_request(),
    ];

    json_response(data.into(), false, None)
}

fn json(request: &mut Request) -> Action {
    let content_type = request
        .query()
        .get_string("content-type", "application/json")
        .map_err(http)?;

    json_response(Value::String(content(request)?), true, Some(content_type))
}

fn user(arguments: &[Value]) -> Action {
    let security = arguments
        .get(1)
        .and_then(ServiceObject::<Security>::of)
        .expect("Security");
    let Some(token) = security.get_token()? else {
        return respond("anon", None);
    };
    let user = token.get_user().expect("a user");
    let password = user
        .as_password_authenticated()
        .and_then(PasswordAuthenticatedUserInterface::get_password)
        .unwrap_or_default();

    respond(
        format!(
            "user: {}/{password}/{}",
            user.get_user_identifier(),
            token.class()
        ),
        None,
    )
}

fn zip() -> Action {
    let disposition = make_disposition(b"attachment", b"attachment.zip", b"").map_err(http)?;
    let headers = ResponseHeaderBag::new([
        ("Content-Disposition", disposition),
        ("Content-Type", PhpString::from("application/zip")),
    ])
    .map_err(http)?;

    Response::new(Some(PhpString::from(ZIP)), 200, headers).map_err(http)
}

thread_local! {
    static PAGE1: RefCell<Option<String>> = const { RefCell::new(None) };
    static TURBO: Cell<bool> = const { Cell::new(false) };
}

/// `$_SERVER['TURBO']`.
#[cfg(feature = "playwright")]
pub fn set_turbo(turbo: bool) {
    TURBO.set(turbo);
}

/// Runs `callback` with `html` as the page `/page1`, if there is one.
pub fn with_page1<R>(html: Option<&str>, callback: impl FnOnce() -> R) -> R {
    PAGE1.replace(html.map(str::to_owned));
    let result = callback();
    PAGE1.take();

    result
}

/// The controllers of the kernel.
fn program() -> Program {
    let optional = |name: &str, class: &str| {
        Parameter::new(name)
            .typed(class)
            .nullable()
            .with_default(Value::Null)
    };
    let mut classes = Controllers::new();
    classes
        .declare_class(
            Class::new(CLASS)
                .with_method(request_action(CLASS, "page1", page1))
                .with_method(action(CLASS, "page2", Vec::new(), |_| {
                    respond("success", None)
                }))
                .with_method(request_action(CLASS, "readSession", read_session))
                .with_method(action(CLASS, "text", Vec::new(), |_| {
                    respond("text content", Some("text/plain"))
                }))
                .with_method(action(CLASS, "javascript", Vec::new(), |_| {
                    respond(file("javascript.html"), None)
                }))
                .with_method(action(CLASS, "xml", Vec::new(), |_| {
                    respond(file("xml.xml"), Some("text/xml"))
                }))
                .with_method(request_action(CLASS, "submitForm", submit_form))
                .with_method(request_action(CLASS, "httpMethod", http_method))
                .with_method(request_action(CLASS, "json", json))
                .with_method(action(CLASS, "exception", Vec::new(), |_| {
                    Err(custom_exception())
                }))
                .with_method(action(CLASS, "redirect1", Vec::new(), |_| {
                    redirect("/redirect2")
                }))
                .with_method(action(CLASS, "redirect2", Vec::new(), |_| {
                    redirect("/redirect3")
                }))
                .with_method(action(CLASS, "redirect3", Vec::new(), |_| {
                    redirect("/page1")
                }))
                .with_method(action(
                    CLASS,
                    "user",
                    vec![
                        optional("container", "Psr\\Container\\ContainerInterface"),
                        optional("security", SECURITY),
                    ],
                    user,
                ))
                .with_method(action(CLASS, "login", Vec::new(), |_| {
                    respond(file("login.html"), None)
                }))
                .with_method(action(CLASS, "logout", Vec::new(), |_| respond("", None)))
                .with_method(action(CLASS, "zip", Vec::new(), |_| zip())),
        )
        .expect("the kernel's class");
    classes
        .declare_class(navigation::controller())
        .expect("the controller's class");
    for class in [
        Class::new("Exception"),
        Class::new("RuntimeException").extends("Exception"),
        Class::new(CUSTOM_EXCEPTION).extends("RuntimeException"),
    ] {
        classes.declare_class(class).expect("the exception's class");
    }

    Program::new(classes, Registry::default())
}

/// `final class Kernel extends BaseKernel { use MicroKernelTrait; }`.
pub struct Kernel {
    root: String,
    classes: Arc<ClassRegistry>,
}

impl Kernel {
    /// The kernel below `root`, a directory of the test case.
    pub fn new(root: &Path) -> Self {
        install();
        let root = root.to_string_lossy().into_owned();
        let classes = classes(&root);
        // FrameworkBundle lists these files and directories of the install.
        for directory in [
            "project/tests/Fixture",
            "vendor/symfony/validator/Constraints",
            "vendor/symfony/security-core/Resources/translations",
        ] {
            fs::create_dir_all(format!("{root}/{directory}")).expect("a directory");
        }

        Self {
            root,
            classes: Arc::new(classes),
        }
    }
}

impl MicroKernelSubclass for Kernel {
    fn class(&self) -> &str {
        CLASS
    }

    fn file_name(&self) -> Option<String> {
        Some(format!("{}/project/tests/Fixture/Kernel.php", self.root))
    }

    fn platform(&self) -> Platform {
        platform()
    }

    fn get_project_dir(&self, _kernel: &MicroAppKernel<Self>) -> Result<String> {
        Ok(format!("{}/project", self.root))
    }

    fn register_bundles(
        &self,
        _kernel: &MicroAppKernel<Self>,
    ) -> Result<Vec<Arc<dyn BundleInterface>>> {
        Ok(vec![
            Arc::new(FrameworkBundle::new(platform())),
            Arc::new(SecurityBundle::new()),
        ])
    }

    fn bundle_classes(&self) -> BundleClasses {
        BundleClasses::new().with(
            symfony_console_dependency_injection::CONSOLE_BUNDLE,
            symfony_console_dependency_injection::ConsoleBundle::required_bundles(),
            || Arc::new(symfony_console_dependency_injection::ConsoleBundle::bundle()),
        )
    }

    fn configure_container_type(&self) -> Option<&'static str> {
        Some("Symfony\\Component\\DependencyInjection\\ContainerBuilder")
    }

    fn configure_container(
        &self,
        _kernel: &MicroAppKernel<Self>,
        _container: &ContainerConfigurator,
        _loader: &Arc<dyn LoaderInterface>,
        builder: &SharedContainer,
    ) -> Result<()> {
        let mut container = builder.lock().expect("the container");
        container.load_from_extension(
            "framework",
            Some(php_array![
                "secret" => "S3CRET",
                "router" => php_array!["utf8" => true],
                "test" => true,
                "profiler" => php_array!["collect" => false],
                "session" => php_array![
                    "storage_factory_id" => "session.storage.factory.mock_file",
                ],
                "property_access" => true,
                "http_method_override" => false,
            ]),
        )?;
        container.load_from_extension(
            "security",
            Some(php_array![
                "password_hashers" => php_array![
                    "Symfony\\Component\\Security\\Core\\User\\InMemoryUser" => "plaintext",
                ],
                "providers" => php_array!["users" => php_array!["memory" => php_array![
                    "users" => php_array!["kevin" => php_array!["password" => "pass"]],
                ]]],
                "firewalls" => php_array!["main" => php_array![
                    "lazy" => true,
                    "provider" => "users",
                    "form_login" => php_array![
                        "check_path" => "/login",
                        "default_target_path" => "/page1",
                    ],
                    "logout" => true,
                    "remember_me" => php_array!["secret" => "%kernel.secret%"],
                ]],
            ]),
        )?;
        // disable logging
        container.register("logger", Some("Psr\\Log\\NullLogger"))?;
        drop(container);

        Ok(())
    }

    fn configure_routes(
        &self,
        _kernel: &MicroAppKernel<Self>,
        routes: &RoutingConfigurator,
    ) -> result::Result<(), symfony_config::Error> {
        for (name, path, method) in [
            ("page1", "/page1", "page1"),
            ("page2", "/page2", "page2"),
            ("read-session", "/read-session", "readSession"),
            ("text", "/text", "text"),
            ("submit-form", "/submit-form", "submitForm"),
            ("http-method", "/http-method", "httpMethod"),
            ("exception", "/exception", "exception"),
            ("redirect1", "/redirect1", "redirect1"),
            ("redirect2", "/redirect2", "redirect2"),
            ("redirect3", "/redirect3", "redirect3"),
            ("json", "/json", "json"),
            ("xml", "/xml", "xml"),
            ("javascript", "/javascript", "javascript"),
            ("user", "/user", "user"),
            ("login", "/login", "login"),
            ("logout", "/logout", "logout"),
            ("zip", "/zip", "zip"),
        ] {
            routes
                .add(name, path)?
                .controller(format!("kernel::{method}").as_str())?;
        }
        navigation::configure_routes(routes)?;

        Ok(())
    }

    fn class_registry(&self) -> Option<Arc<ClassRegistry>> {
        Some(Arc::clone(&self.classes))
    }
}
