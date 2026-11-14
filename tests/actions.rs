//! Which actions a row plans, in particular the `trayscripter://` href that is
//! run inside the tray instead of handed to the OS.

use trayscripter::menu::action::{self, Action};
use trayscripter::model::Params;

fn params(pairs: &[(&str, &str)]) -> Params {
    let mut params = Params::new();
    for (key, value) in pairs {
        params.insert(*key, *value);
    }
    params
}

#[test]
fn a_scheme_href_is_an_in_process_action() {
    assert_eq!(
        action::plan(&params(&[("href", "trayscripter://refreshallplugins")])),
        vec![Action::Scheme(
            "trayscripter://refreshallplugins".to_string()
        )]
    );
    // The scheme is compared case-insensitively, as URL schemes are.
    assert_eq!(
        action::plan(&params(&[("href", "TRAYSCRIPTER://notify?title=Hi")])),
        vec![Action::Scheme("TRAYSCRIPTER://notify?title=Hi".to_string())]
    );
}

#[test]
fn a_web_href_still_goes_to_the_opener() {
    assert_eq!(
        action::plan(&params(&[("href", "https://example.com")])),
        vec![Action::OpenUrl("https://example.com".to_string())]
    );
}

#[test]
fn an_empty_or_dot_href_plans_nothing() {
    assert!(action::plan(&params(&[("href", "")])).is_empty());
    assert!(action::plan(&params(&[("href", ".")])).is_empty());
}

#[test]
fn webview_keeps_its_precedence_for_a_url_it_can_load() {
    let planned = action::plan(&params(&[
        ("href", "https://example.com"),
        ("webview", "true"),
    ]));
    assert!(
        matches!(planned.as_slice(), [Action::WebView(_)]),
        "{planned:?}"
    );
    // A webview cannot load the app's own scheme, so a scheme href is still a
    // scheme action even with `webview=true`.
    let planned = action::plan(&params(&[
        ("href", "trayscripter://refreshallplugins"),
        ("webview", "true"),
    ]));
    assert!(
        matches!(planned.as_slice(), [Action::Scheme(_)]),
        "{planned:?}"
    );
}
