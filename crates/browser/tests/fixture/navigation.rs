//! Pages with everything that Turbo can do to a navigation. They are plain
//! HTML that also works without Turbo, except for frames and streams.
//!
//! Upstream: zenstruck/browser tests/Fixture/NavigationController.php tests/Fixture/InjectTurbo.php

use std::time::Duration;
use std::{result, thread};

use php2rs_compatibility_tools::value::html::htmlspecialchars;
use php2rs_compatibility_tools::value::numeric::int_cast;
use php2rs_compatibility_tools::value::url::http_build_query;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value, php_array};
use symfony_config::Error as ConfigError;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::input_bag::InputBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_routing::loader::configurator::{AddTrait as _, RouteTrait as _, RoutingConfigurator};

use super::kernel::{Action, action, http, inject_turbo, redirect, redirect_with, request_action};

const CLASS: &str = "Zenstruck\\Browser\\Tests\\Fixture\\NavigationController";

fn escaped(text: &PhpString) -> String {
    String::from_utf8_lossy(&htmlspecialchars(text.as_bytes())).into_owned()
}

/// `$bag->getString($name)`.
fn string(bag: &InputBag, name: &str) -> Action<PhpString> {
    bag.get_string(name, "").map_err(http)
}

fn is_post(request: &mut Request) -> bool {
    request.is_method("POST").unwrap_or_default()
}

/// `$session->get($name, $default)`.
fn session_value(request: &mut Request, name: &str, default: Value) -> Action<Value> {
    let session = request.get_session().map_err(http)?;

    session.get(name, default).map_err(http)
}

fn page_with(title: &str, body: &str, head: &str, status: i64) -> Action {
    let html = include_str!("../fixtures/files/nav_page.html")
        .replace("%title%", title)
        .replace("%head%", head)
        .replace("%body%", body);
    let headers = ResponseHeaderBag::new(None::<(&str, PhpString)>).map_err(http)?;

    Response::new(Some(inject_turbo(html.into(), None)), status, headers).map_err(http)
}

fn page(title: &str, body: &str) -> Action {
    page_with(title, body, "", 200)
}

fn index(error: &str, status: i64) -> Action {
    let body = include_str!("../fixtures/files/nav_index.html").replace("%error%", error);

    page_with("navigation index", &body, "", status)
}

/// `$path.'?'.http_build_query($query)`.
fn url(path: &str, query: &PhpArray) -> String {
    let query = http_build_query(query, b"&").unwrap_or_default();

    format!("{path}?{}", String::from_utf8_lossy(&query))
}

fn target(request: &mut Request) -> Action {
    let delay = request.query().get_int("delay", 0).map_err(http)?;
    thread::sleep(Duration::from_millis(delay.unsigned_abs()));
    let query = http_build_query(request.query().all(), b"&").unwrap_or_default();
    let query = escaped(&query.as_slice().into());

    page(
        "navigation target",
        &format!(
            "<p id=\"query\">{query}</p>\n<div style=\"height: 3000px\"></div>\n\
             <h2 id=\"section\">section</h2>"
        ),
    )
}

fn search(request: &mut Request) -> Action {
    let term = escaped(&string(request.query(), "q")?);

    page(
        "search results",
        &format!("<p id=\"results\">results for: {term}</p>"),
    )
}

fn create(request: &mut Request) -> Action {
    let title = string(request.request(), "title")?;
    if title.as_bytes().is_empty() {
        return index("<p id=\"error\">title is required</p>", 422);
    }

    redirect_with(&url("/nav/target", &php_array!["created" => title]), 303)
}

fn morph(request: &mut Request) -> Action {
    if is_post(request) {
        let name = string(request.request(), "name")?;
        let session = request.get_session().map_err(http)?;
        session
            .set("morph_name", Value::String(name))
            .map_err(http)?;

        // redirecting back to the same url is what makes Turbo refresh (and morph) the page
        return redirect_with("/nav/morph", 303);
    }
    let name = session_value(request, "morph_name", Value::string("(none)"))?;
    let name = escaped(&name.to_php_string().unwrap_or_default());

    page_with(
        "morph page",
        &include_str!("../fixtures/files/nav_morph.html").replace("%name%", &name),
        "<meta name=\"turbo-refresh-method\" content=\"morph\">",
        200,
    )
}

fn frame_content(request: &mut Request) -> Action {
    let title = escaped(&string(request.query(), "title")?);
    let frames = [
        "frame1",
        "advance-frame",
        "form-frame",
        "eager-frame",
        "lazy-frame",
    ]
    .map(|id| format!("<turbo-frame id=\"{id}\">{id} content loaded {title}</turbo-frame>"))
    .join("\n");

    page(
        "frame content",
        &format!("<p>outside of the frames</p>\n{frames}"),
    )
}

fn frame_form(request: &mut Request) -> Action {
    let title = string(request.request(), "title")?;

    redirect_with(
        &url("/nav/frames/content", &php_array!["title" => title]),
        303,
    )
}

fn streams(request: &mut Request) -> Action {
    if is_post(request) {
        return stream(request);
    }
    let refreshes = session_value(request, "stream_refreshes", Value::Int(0))?;
    let refreshes = refreshes.to_php_string().unwrap_or_default();

    page(
        "streams",
        &include_str!("../fixtures/files/nav_streams.html")
            .replace("%refreshes%", &refreshes.to_string_lossy()),
    )
}

fn stream(request: &mut Request) -> Action {
    let action = string(request.request(), "stream")?;
    if action.as_bytes() == b"refresh" {
        let refreshes = session_value(request, "stream_refreshes", Value::Int(0))?;
        let refreshes = int_cast(&refreshes) + 1;
        let session = request.get_session().map_err(http)?;
        session
            .set("stream_refreshes", Value::Int(refreshes))
            .map_err(http)?;
    }
    let (target, template) = match action.as_bytes() {
        b"append" => ("items", "<li>appended item</li>"),
        b"prepend" => ("items", "<li>prepended item</li>"),
        b"replace" => ("item-1", "<li id=\"item-1\">replaced item</li>"),
        b"update" => ("message", "updated message"),
        b"before" => ("item-1", "<li>before item</li>"),
        b"after" => ("item-1", "<li>after item</li>"),
        _ => ("item-2", ""),
    };
    let action = action.to_string_lossy();
    let stream = if action == "refresh" {
        "<turbo-stream action=\"refresh\"></turbo-stream>".to_owned()
    } else {
        format!(
            "<turbo-stream action=\"{action}\" target=\"{target}\"><template>{template}\
             </template></turbo-stream>"
        )
    };
    let headers = ResponseHeaderBag::new([(
        "Content-Type",
        PhpString::from("text/vnd.turbo-stream.html"),
    )])
    .map_err(http)?;

    Response::new(Some(PhpString::from(stream)), 200, headers).map_err(http)
}

/// The class of the controller.
pub fn controller() -> Class {
    Class::new(CLASS)
        .with_method(action(CLASS, "index", Vec::new(), |_| index("", 200)))
        .with_method(request_action(CLASS, "target", target))
        .with_method(action(CLASS, "redirect", Vec::new(), |_| {
            redirect("/nav/target?redirected=1")
        }))
        .with_method(request_action(CLASS, "search", search))
        .with_method(request_action(CLASS, "create", create))
        .with_method(action(CLASS, "reload", Vec::new(), |_| {
            page_with(
                "reloaded page",
                "",
                "<meta name=\"turbo-visit-control\" content=\"reload\">",
                200,
            )
        }))
        .with_method(action(CLASS, "delete", Vec::new(), |_| {
            redirect_with("/nav/target?deleted=1", 303)
        }))
        .with_method(request_action(CLASS, "morph", morph))
        .with_method(action(CLASS, "frames", Vec::new(), |_| {
            page("frames", include_str!("../fixtures/files/nav_frames.html"))
        }))
        .with_method(request_action(CLASS, "frameContent", frame_content))
        .with_method(request_action(CLASS, "frameForm", frame_form))
        .with_method(request_action(CLASS, "streams", streams))
}

/// The routes of the controller.
pub fn configure_routes(routes: &RoutingConfigurator) -> result::Result<(), ConfigError> {
    for (name, path, method, methods) in [
        ("nav", "/nav", "index", &[] as &[&str]),
        ("nav-target", "/nav/target", "target", &[]),
        ("nav-redirect", "/nav/redirect", "redirect", &[]),
        ("nav-search", "/nav/search", "search", &[]),
        ("nav-create", "/nav/create", "create", &["POST"]),
        ("nav-reload", "/nav/reload", "reload", &[]),
        ("nav-delete", "/nav/delete", "delete", &["DELETE"]),
        ("nav-morph", "/nav/morph", "morph", &[]),
        ("nav-frames", "/nav/frames", "frames", &[]),
        (
            "nav-frame-content",
            "/nav/frames/content",
            "frameContent",
            &[],
        ),
        ("nav-frame-form", "/nav/frames/form", "frameForm", &["POST"]),
        ("nav-streams", "/nav/streams", "streams", &[]),
    ] {
        routes
            .add(name, path)?
            .controller(format!("{CLASS}::{method}").as_str())?
            .methods(methods)?;
    }

    Ok(())
}
