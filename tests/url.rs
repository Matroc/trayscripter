//! The `trayscripter://` grammar, and the download the `src=` forms use.
//!
//! The download cases run against a loopback listener, so no test reaches the
//! public network and none needs TLS.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

use trayscripter::url::{
    self, Command, EphemeralBody, Notification, PluginSource, MAX_PLUGIN_BYTES,
};

#[test]
fn every_verb_parses() {
    assert_eq!(
        url::parse("trayscripter://refreshallplugins").map_err(|e| e.to_string()),
        Ok(Command::RefreshAllPlugins)
    );
    assert_eq!(
        url::parse("trayscripter://refreshplugin?name=demo").map_err(|e| e.to_string()),
        Ok(Command::RefreshPlugin {
            name: Some("demo".to_string()),
            index: None,
            env: BTreeMap::new(),
        })
    );
    assert_eq!(
        url::parse("trayscripter://enableplugin?name=demo").map_err(|e| e.to_string()),
        Ok(Command::SetPluginEnabled {
            name: "demo".to_string(),
            state: Some(true),
        })
    );
    assert_eq!(
        url::parse("trayscripter://disableplugin?name=demo").map_err(|e| e.to_string()),
        Ok(Command::SetPluginEnabled {
            name: "demo".to_string(),
            state: Some(false),
        })
    );
    assert_eq!(
        url::parse("trayscripter://toggleplugin?name=demo").map_err(|e| e.to_string()),
        Ok(Command::SetPluginEnabled {
            name: "demo".to_string(),
            state: None,
        })
    );
    assert_eq!(
        url::parse("trayscripter://addplugin?src=https://example.com/p.sh")
            .map_err(|e| e.to_string()),
        Ok(Command::AddPlugin {
            name: None,
            sources: url::PluginSources::Single(PluginSource::Url(
                "https://example.com/p.sh".to_string()
            )),
        })
    );
    assert_eq!(
        url::parse("trayscripter://addplugin?name=inline.1m.sh&content=echo%20hi")
            .map_err(|e| e.to_string()),
        Ok(Command::AddPlugin {
            name: Some("inline.1m.sh".to_string()),
            sources: url::PluginSources::Single(PluginSource::Content("echo hi".to_string())),
        })
    );
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=n&content=echo%20hi&exitafter=5")
            .map_err(|e| e.to_string()),
        Ok(Command::SetEphemeralPlugin {
            name: "n".to_string(),
            body: EphemeralBody::Content("echo hi".to_string()),
            exit_after: Some(5),
        })
    );
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=n&src=http://127.0.0.1:1/x.sh")
            .map_err(|e| e.to_string()),
        Ok(Command::SetEphemeralPlugin {
            name: "n".to_string(),
            body: EphemeralBody::Url("http://127.0.0.1:1/x.sh".to_string()),
            exit_after: None,
        })
    );
}

#[test]
fn the_scheme_and_verb_are_case_insensitive() {
    assert_eq!(
        url::parse("Trayscripter://RefreshAllPlugins").map_err(|e| e.to_string()),
        Ok(Command::RefreshAllPlugins)
    );
    assert_eq!(
        url::parse("TRAYSCRIPTER://notify").map_err(|e| e.to_string()),
        Ok(Command::Notify(Notification {
            title: "trayscripter".to_string(),
            subtitle: String::new(),
            body: String::new(),
            href: None,
            silent: false,
        }))
    );
}

#[test]
fn foreign_schemes_and_paths_are_refused() {
    assert_eq!(
        url::parse("https://example.com").unwrap_err().to_string(),
        "not a trayscripter:// url: https://example.com"
    );
    assert_eq!(
        url::parse("trayscripter://refresh/all")
            .unwrap_err()
            .to_string(),
        "not a trayscripter:// url: trayscripter://refresh/all"
    );
    assert_eq!(
        url::parse("trayscripter:refreshallplugins")
            .unwrap_err()
            .to_string(),
        "not a trayscripter:// url: trayscripter:refreshallplugins"
    );
    assert_eq!(
        url::parse("trayscripter://bogus").unwrap_err().to_string(),
        "unknown url command: bogus"
    );
}

#[test]
fn refreshplugin_accepts_an_index_and_exports_the_rest() {
    assert_eq!(
        url::parse("trayscripter://refreshplugin?index=2&foo=bar&baz%20qux=1")
            .map_err(|e| e.to_string()),
        Ok(Command::RefreshPlugin {
            name: None,
            index: Some(2),
            env: BTreeMap::from([
                ("BAZ_QUX".to_string(), "1".to_string()),
                ("FOO".to_string(), "bar".to_string()),
            ]),
        })
    );
    assert_eq!(
        url::parse("trayscripter://refreshplugin")
            .unwrap_err()
            .to_string(),
        "refreshplugin needs ?name= or ?index="
    );
    assert_eq!(
        url::parse("trayscripter://refreshplugin?index=two")
            .unwrap_err()
            .to_string(),
        "refreshplugin index is not a number: \"two\""
    );
}

#[test]
fn enable_and_toggle_need_a_name() {
    for verb in ["enableplugin", "disableplugin", "toggleplugin"] {
        assert_eq!(
            url::parse(&format!("trayscripter://{verb}"))
                .unwrap_err()
                .to_string(),
            format!("{verb} needs ?name=")
        );
    }
}

#[test]
fn addplugin_takes_exactly_one_source() {
    assert_eq!(
        url::parse("trayscripter://addplugin?src=http://x/a.sh&content=echo")
            .unwrap_err()
            .to_string(),
        "addplugin takes ?src= or ?name=&content=, not both"
    );
    assert_eq!(
        url::parse("trayscripter://addplugin?src=ftp://x/a.sh")
            .unwrap_err()
            .to_string(),
        "addplugin needs ?src=http(s)://…"
    );
    assert_eq!(
        url::parse("trayscripter://addplugin?content=echo%20hi")
            .unwrap_err()
            .to_string(),
        "addplugin with content needs ?name="
    );
    assert_eq!(
        url::parse("trayscripter://addplugin?name=../x&content=echo%20hi")
            .unwrap_err()
            .to_string(),
        "invalid plugin name \"../x\""
    );
    assert_eq!(
        url::parse("trayscripter://addplugin")
            .unwrap_err()
            .to_string(),
        "addplugin needs ?src=http(s)://… or ?name=&content="
    );
    // The scheme is compared case-insensitively, as a URL scheme is.
    assert!(url::parse("trayscripter://addplugin?src=HTTPS://example.com/p.sh").is_ok());
}

#[test]
fn addplugin_content_over_the_limit_is_refused() {
    let content = "a".repeat(MAX_PLUGIN_BYTES + 1);
    let url = format!("trayscripter://addplugin?name=big.sh&content={content}");
    assert_eq!(
        url::parse(&url).unwrap_err().to_string(),
        "content is larger than 1048576 bytes"
    );
}

#[test]
fn ephemeral_names_must_be_file_names() {
    for name in ["../x", "a/b", ".", ".."] {
        let url = format!("trayscripter://setephemeralplugin?name={name}&content=x");
        assert_eq!(
            url::parse(&url).unwrap_err().to_string(),
            format!("invalid ephemeral plugin name {name:?}"),
            "{url}"
        );
    }
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin")
            .unwrap_err()
            .to_string(),
        "setephemeralplugin needs ?name="
    );
    let long = "a".repeat(65);
    assert_eq!(
        url::parse(&format!(
            "trayscripter://setephemeralplugin?name={long}&content=x"
        ))
        .unwrap_err()
        .to_string(),
        format!("invalid ephemeral plugin name {long:?}")
    );
}

#[test]
fn ephemeral_content_and_src_are_exclusive() {
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=n&content=a&src=http://x/a.sh")
            .unwrap_err()
            .to_string(),
        "setephemeralplugin takes ?content= or ?src=, not both"
    );
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=n&src=")
            .unwrap_err()
            .to_string(),
        "setephemeralplugin needs ?src=http(s)://…"
    );
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=n&src=ftp://x/a.sh")
            .unwrap_err()
            .to_string(),
        "setephemeralplugin needs ?src=http(s)://…"
    );
}

#[test]
fn an_empty_ephemeral_body_removes_the_plugin() {
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=n").map_err(|e| e.to_string()),
        Ok(Command::SetEphemeralPlugin {
            name: "n".to_string(),
            body: EphemeralBody::Content(String::new()),
            exit_after: None,
        })
    );
}

#[test]
fn exit_after_needs_a_positive_number() {
    for value in ["0", "soon", ""] {
        assert_eq!(
            url::parse(&format!(
                "trayscripter://setephemeralplugin?name=n&content=x&exitafter={value}"
            ))
            .map_err(|e| e.to_string()),
            Ok(Command::SetEphemeralPlugin {
                name: "n".to_string(),
                body: EphemeralBody::Content("x".to_string()),
                exit_after: None,
            }),
            "{value:?}"
        );
    }
}

#[test]
fn notify_defaults_clamps_and_filters() {
    assert_eq!(url::parse(
            "trayscripter://notify?title=Hi&subtitle=Sub&body=Body&href=https://example.com&silent=TRUE"
        ).map_err(|e| e.to_string()), Ok(Command::Notify(Notification {
            title: "Hi".to_string(),
            subtitle: "Sub".to_string(),
            body: "Body".to_string(),
            href: Some("https://example.com".to_string()),
            silent: true,
        })));
    // A relative href cannot be opened, and `silent` is true only for `true`.
    assert_eq!(
        url::parse("trayscripter://notify?href=relative/path&silent=yes")
            .map_err(|e| e.to_string()),
        Ok(Command::Notify(Notification {
            title: "trayscripter".to_string(),
            subtitle: String::new(),
            body: String::new(),
            href: None,
            silent: false,
        }))
    );
    let long = "x".repeat(200);
    let parsed = url::parse(&format!("trayscripter://notify?title={long}&body={long}")).unwrap();
    match parsed {
        Command::Notify(notification) => {
            assert_eq!(notification.title.chars().count(), 128);
            // The 200-character body is under the 1024-character cap.
            assert_eq!(notification.body.chars().count(), 200);
        }
        other => panic!("{other:?}"),
    }
}

/// A link that cannot spell its value is refused with the escape named, rather
/// than run with a value the author never wrote.
/// A name Windows reserves for a device is refused everywhere: the same plugin
/// is installed on every platform, so a Linux-only "works here" is a defect.
#[test]
fn windows_device_names_are_refused() {
    for name in [
        "CON", "con.sh", "PRN", "AUX", "NUL", "COM1", "LPT9", " com1 ",
    ] {
        assert!(url::is_reserved_device_name(name), "{name:?}");
    }
    for name in ["console", "COM0", "COM10", "LPT", "weather.1m.sh"] {
        assert!(!url::is_reserved_device_name(name), "{name:?}");
    }
    assert!(
        url::parse("trayscripter://enableplugin?name=CON")
            .map_err(|e| e.to_string())
            .is_ok(),
        "the verb parses; the naming rule lives in the installer"
    );
}

#[test]
fn a_malformed_escape_is_a_parse_error() {
    // The offset is within the value, which is what the reader can see.
    let error = url::parse("trayscripter://enableplugin?name=my%2plugin")
        .expect_err("a short escape")
        .to_string();
    assert!(error.contains("%XX"), "{error}");
    assert!(error.contains("byte 2 of \"my%2plugin\""), "{error}");
    let error = url::parse("trayscripter://refreshplugin?name=%zz")
        .expect_err("a non-hex escape")
        .to_string();
    assert!(error.contains("byte 0"), "{error}");
}

#[test]
fn query_values_are_percent_decoded_and_last_key_wins() {
    assert_eq!(
        url::parse("trayscripter://enableplugin?name=my%20plugin&name=other")
            .map_err(|e| e.to_string()),
        Ok(Command::SetPluginEnabled {
            name: "other".to_string(),
            state: Some(true),
        })
    );
    // `+` is a literal plus: a query string is not form encoding.
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=n&content=a+b")
            .map_err(|e| e.to_string()),
        Ok(Command::SetEphemeralPlugin {
            name: "n".to_string(),
            body: EphemeralBody::Content("a+b".to_string()),
            exit_after: None,
        })
    );
    // A parameter with no `=` is a key with an empty value.
    assert_eq!(
        url::parse("trayscripter://refreshplugin?name=demo&flag").map_err(|e| e.to_string()),
        Ok(Command::RefreshPlugin {
            name: Some("demo".to_string()),
            index: None,
            env: BTreeMap::from([("FLAG".to_string(), String::new())]),
        })
    );
}

#[test]
fn a_nul_in_a_value_is_a_parse_error() {
    // An environment value cannot carry a NUL, so the link that names one is
    // refused where it is read, naming the key.
    let error = url::parse("trayscripter://notify?title=a%00b")
        .expect_err("a NUL in a value")
        .to_string();
    assert!(error.contains("title"), "{error}");
    assert!(error.contains("NUL"), "{error}");
}

/// The download cases must reach the loopback listener, not the session's
/// proxy: `ureq` reads `ALL_PROXY`/`HTTP(S)_PROXY` from the environment.
static NO_PROXY_SET: std::sync::LazyLock<()> = std::sync::LazyLock::new(|| {
    let existing = std::env::var("NO_PROXY").unwrap_or_default();
    let value = if existing.is_empty() {
        "127.0.0.1,localhost".to_string()
    } else {
        format!("{existing},127.0.0.1,localhost")
    };
    // Safety: set before the first download of this binary; the value never
    // changes afterwards.
    unsafe { std::env::set_var("NO_PROXY", value) };
});

/// Serve exactly one HTTP response and return the request line the client sent.
fn serve_once(response: Vec<u8>) -> (String, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let addr = listener.local_addr().expect("an address");
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a connection");
        let mut reader = BufReader::new(stream.try_clone().expect("a clone"));
        let mut request = String::new();
        reader.read_line(&mut request).expect("a request line");
        stream.write_all(&response).expect("a response");
        request.trim_end().to_string()
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn download_returns_the_body_verbatim() {
    let _no_proxy = &*NO_PROXY_SET;
    let body = b"#!/bin/sh\necho Hi\n---\necho Body\n";
    let mut response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend_from_slice(body);
    let (base, handle) = serve_once(response);
    let bytes = url::download(&format!("{base}/plugin.sh")).expect("a download");
    assert_eq!(bytes, body);
    assert_eq!(
        handle.join().expect("the server"),
        "GET /plugin.sh HTTP/1.1"
    );
}

#[test]
fn download_refuses_an_announced_oversized_body() {
    let _no_proxy = &*NO_PROXY_SET;
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\nshort",
        MAX_PLUGIN_BYTES + 1
    );
    let (base, handle) = serve_once(response.into_bytes());
    let error = url::download(&format!("{base}/big.sh")).unwrap_err();
    assert!(matches!(error, url::UrlError::Download(_)), "{error:?}");
    assert!(error.to_string().contains("larger than"), "{error}");
    let _ = handle.join();
}

#[test]
fn download_reports_a_missing_plugin() {
    let _no_proxy = &*NO_PROXY_SET;
    let response = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let (base, handle) = serve_once(response.to_vec());
    let src = format!("{base}/missing.sh");
    let error = url::download(&src).unwrap_err();
    let sentence = error.to_string();
    assert!(matches!(error, url::UrlError::Download(_)), "{error:?}");
    assert!(sentence.contains("cannot download"), "{sentence}");
    assert!(sentence.contains(&src), "{sentence}");
    let _ = handle.join();
}

#[test]
fn a_plugin_name_cannot_start_with_a_dot() {
    // Discovery skips dot names, so such a plugin would be reported as added
    // and never appear.
    for url in [
        "trayscripter://setephemeralplugin?name=.hidden&content=echo%20x",
        "trayscripter://addplugin?name=.hidden.1m.sh&content=echo%20x",
    ] {
        let error = url::parse(url).unwrap_err();
        assert!(error.to_string().contains("invalid"), "{url}: {error}");
    }
}

/// A body that announces no length must still be refused for its size, with
/// the size named rather than a read error.
#[test]
fn download_refuses_an_undeclared_oversized_body() {
    let _no_proxy = &*NO_PROXY_SET;
    let body = vec![b'x'; MAX_PLUGIN_BYTES + 100];
    let mut response = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
    response.extend_from_slice(&body);
    let (base, handle) = serve_once(response);
    let error = url::download(&format!("{base}/big.sh")).unwrap_err();
    assert!(error.to_string().contains("larger than"), "{error}");
    let _ = handle.join();
}

/// The links a person clicks in the manual page are the URLs this build
/// accepts: a fixture that would be refused fails here instead of in a browser
/// with no visible error. The attribute carries `&amp;` where the URL has `&`,
/// which is what the browser unescapes before invoking the handler.
#[test]
fn the_manual_page_links_parse() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/manual/url-links.html");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut links = 0;
    for part in text.split("href=\"").skip(1) {
        // A browser unescapes the attribute before it hands the URL over, so
        // `&amp;` is the query separator here.
        let href = part
            .split('"')
            .next()
            .unwrap_or_default()
            .replace("&amp;", "&");
        assert!(href.starts_with("trayscripter://"), "{href}");
        if let Err(e) = url::parse(&href) {
            panic!("{}: {e}", path.display());
        }
        links += 1;
    }
    assert_eq!(links, 4, "the page lost a link");
}

/// `src1`, `src2`, … are the files of one package, ordered by their number and
/// not by the order the query string happens to carry them.
#[test]
fn several_sources_are_one_package() {
    use trayscripter::url::PluginSources;
    let parsed = url::parse(
        "trayscripter://addplugin?name=weather.5m\
         &src2=https://example.com/a.png\
         &src1=https://example.com/plugin.sh",
    )
    .unwrap();
    match parsed {
        Command::AddPlugin { name, sources } => {
            assert_eq!(name.as_deref(), Some("weather.5m"));
            assert_eq!(
                sources,
                PluginSources::Files(vec![
                    "https://example.com/plugin.sh".to_string(),
                    "https://example.com/a.png".to_string(),
                ])
            );
        }
        other => panic!("expected an install, got {other:?}"),
    }
}

/// A `.zip` source installs a package, which is one source like any other.
#[test]
fn a_zip_is_a_single_source() {
    use trayscripter::url::PluginSources;
    match url::parse("trayscripter://addplugin?src=https://example.com/fx.zip").unwrap() {
        Command::AddPlugin { sources, .. } => {
            assert!(
                matches!(sources, PluginSources::Single(PluginSource::Url(_))),
                "{sources:?}"
            );
        }
        other => panic!("expected an install, got {other:?}"),
    }
}

/// An ephemeral plugin is one file, so a package has nowhere to go.
#[test]
fn an_ephemeral_plugin_refuses_a_package() {
    assert_eq!(
        url::parse("trayscripter://setephemeralplugin?name=e&src=https://example.com/fx.zip")
            .unwrap_err()
            .to_string(),
        "an ephemeral plugin is one file"
    );
    assert!(
        url::parse("trayscripter://setephemeralplugin?name=e&src=https://example.com/a.sh").is_ok()
    );
}

#[test]
fn mixed_and_oversized_source_lists_are_refused() {
    let refused = |link: &str| url::parse(link).unwrap_err().to_string();
    assert_eq!(
        refused(
            "trayscripter://addplugin?src=https://example.com/a.sh&src1=https://example.com/b.sh"
        ),
        "addplugin takes ?src= or ?src1…?srcN=, not all"
    );
    assert_eq!(
        refused("trayscripter://addplugin?src1=https://example.com/x&src2=https://example.com/x"),
        "two sources name the same file"
    );
    assert_eq!(
        refused("trayscripter://addplugin?src1=ftp://example.com/x"),
        "addplugin needs ?src=http(s)://…"
    );
    assert_eq!(
        refused("trayscripter://addplugin?content=echo%20hi&src1=https://example.com/x"),
        "addplugin takes ?content= or ?src1…?srcN=, not all"
    );
    let many: Vec<String> = (1..=33)
        .map(|index| format!("src{index}=https://example.com/f{index}.sh"))
        .collect();
    assert_eq!(
        refused(&format!("trayscripter://addplugin?{}", many.join("&"))),
        "addplugin takes at most 32 sources"
    );
}
