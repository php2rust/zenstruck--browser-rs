//! The exception that a response shows.
//!
//! Upstream: none

use php2rs_compatibility_tools::regex::Pcre;
use symfony_dom_crawler::Crawler;

use crate::Result;
use crate::error::dom_crawler;

/// The class and the message of the exception on the page.
pub fn find(crawler: &Crawler, content: &str) -> Result<Option<(String, String)>> {
    let first = |crawler: &Crawler, selector: &str| -> Result<Crawler> {
        Ok(crawler.filter(selector).map_err(dom_crawler)?.first())
    };
    let text = |crawler: &Crawler| crawler.text(None, true).map_err(dom_crawler);

    let header = first(
        crawler,
        ".exceptions-header .exc-single, .exceptions-header .exc-item",
    )?;
    if header.count() > 0 {
        let node = first(&header, ".exc-subtitle abbr[title], .exc-item-class[title]")?;
        let class = if node.count() > 0 {
            node.attr("title", None)
                .map_err(dom_crawler)?
                .unwrap_or_default()
        } else {
            text(&first(&header, ".exc-subtitle, .exc-message")?)?
        };
        let node = first(&header, ".exc-subtitle + .exc-message, .exc-item-message")?;
        let message = if node.count() > 0 {
            text(&node)?
        } else {
            String::new()
        };
        return Ok(Some((class, message)));
    }

    // Symfony < 7.4 renders an html exception page
    let class = first(crawler, ".trace-details .trace-class")?;
    if class.count() > 0 {
        let node = first(crawler, ".exception-message-wrapper .exception-message")?;
        let message = if node.count() > 0 {
            text(&node)?
        } else {
            "unknown message".to_owned()
        };
        return Ok(Some((text(&class)?.split_whitespace().collect(), message)));
    }

    // 7.4+ dumps the exception with var-dumper, which is not html when rendered from the cli.
    let content = content.trim_start_matches([' ', '\t', '\n', '\r', '\0', '\x0B']);
    let group = |pattern: &[u8]| {
        let captures = Pcre::new(pattern)
            .ok()?
            .captures_from(content.as_bytes(), 0)
            .ok()??;
        let (start, end) = captures.get(1).copied().flatten()?;
        content.get(start..end).map(str::to_owned)
    };

    Ok(
        group(b"/^([A-Za-z_\\\\][\\w\\\\]*) \\{#\\d+/").map(|class| {
            let message = group(b"/#message: \"([^\"]*)\"/");
            (
                class,
                message.unwrap_or_else(|| "unknown message".to_owned()),
            )
        }),
    )
}

#[cfg(test)]
mod tests {
    //! Upstream's `tests/SessionTest.php`.

    use symfony_dom_crawler::Crawler;

    use super::find;

    const STACK: &str =
        "<div class=\"trace-details\"><span class=\"trace-class\">Kernel</span></div>";

    #[test]
    fn exception_page_diagnostics_identify_the_exception() {
        let pages = [
            (
                "legacy HTML",
                "<div class=\"trace-details\"><span class=\"trace-class\">App\\CustomException</span></div><div class=\"exception-message-wrapper\"><p class=\"exception-message\">exception thrown</p></div>".to_owned(),
                "App\\CustomException",
                "exception thrown",
            ),
            (
                "CLI dump",
                "App\\CustomException {#123\n  #message: \"exception thrown\"\n}".to_owned(),
                "App\\CustomException",
                "exception thrown",
            ),
            (
                "single namespaced exception",
                format!("<div class=\"exceptions-header\"><div class=\"exc-single\"><p class=\"exc-subtitle\"><abbr title=\"App\\CustomException\">CustomException</abbr></p><div class=\"exc-message\">exception thrown</div></div></div>{STACK}"),
                "App\\CustomException",
                "exception thrown",
            ),
            (
                "single global exception",
                format!("<div class=\"exceptions-header\"><div class=\"exc-single\"><p class=\"exc-subtitle\">RuntimeException</p><div class=\"exc-message\">exception thrown</div></div></div>{STACK}"),
                "RuntimeException",
                "exception thrown",
            ),
            (
                "single exception without a message",
                format!("<div class=\"exceptions-header\"><div class=\"exc-single\"><div class=\"exc-message\">App\\CustomException</div></div></div>{STACK}"),
                "App\\CustomException",
                "",
            ),
            (
                "exception chain",
                format!("<div class=\"exceptions-header\"><ol class=\"exception-chain\"><li class=\"exc-item\"><span class=\"exc-item-class\" title=\"App\\CustomException\">CustomException</span><span class=\"exc-item-message\">outer exception</span><div class=\"exc-message\">outer exception</div></li><li class=\"exc-item\"><span class=\"exc-item-class\" title=\"RuntimeException\">RuntimeException</span><span class=\"exc-item-message\">inner exception</span></li></ol></div>{STACK}"),
                "App\\CustomException",
                "outer exception",
            ),
            (
                "exception chain without an outer message",
                format!("<div class=\"exceptions-header\"><ol class=\"exception-chain\"><li class=\"exc-item\"><span class=\"exc-item-class\" title=\"App\\CustomException\">CustomException</span><div class=\"exc-message\">App\\CustomException</div></li><li class=\"exc-item\"><span class=\"exc-item-class\" title=\"RuntimeException\">RuntimeException</span><span class=\"exc-item-message\">inner exception</span></li></ol></div>{STACK}"),
                "App\\CustomException",
                "",
            ),
        ];
        for (name, content, class, message) in pages {
            let crawler = Crawler::new(Some(content.as_bytes().into()), None, None).unwrap();
            let found = find(&crawler, &content).unwrap();
            assert_eq!(
                found,
                Some((class.to_owned(), message.to_owned())),
                "{name}"
            );
        }
    }
}
