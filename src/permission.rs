//! Which `trayscripter://` commands may run without asking.
//!
//! Two things decide: the access ceiling (`url_access`, which gates whole
//! origins and the OS handler registration) and a list of remembered
//! decisions, one per plugin and command kind. Nothing else is remembered.
//!
//! The default is deliberate: a menu row's `href` is code the reader already
//! installed, so it runs; a link from a browser, a shortcut or another program
//! is code this machine may never have seen, so it asks. The exception is
//! `addplugin`, which always asks — it names a plugin that does not exist yet,
//! so a remembered answer would be about something else.

use crate::url::{Access, Command, Source};

/// What a link wants to do, as one thing the reader can remember.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    /// `refreshplugin` without variables.
    Run,
    /// `refreshplugin` carrying variables: the values reach the plugin's script.
    RunWithVariables,
    Enable,
    Disable,
    /// `toggleplugin` without a desired state.
    Toggle,
    /// `refreshallplugins`.
    RefreshAll,
    /// `notify`.
    Notify,
    /// `addplugin`: always asks, never remembered.
    Install,
    /// `setephemeralplugin`.
    Ephemeral,
}

impl RequestKind {
    /// The kind a command is. A caller that resolved `refreshplugin?index=` to a
    /// plugin passes the resolved name separately; this function never needs it.
    pub fn of(command: &Command) -> Self {
        match command {
            Command::RefreshAllPlugins => RequestKind::RefreshAll,
            Command::RefreshPlugin { env, .. } if !env.is_empty() => RequestKind::RunWithVariables,
            Command::RefreshPlugin { .. } => RequestKind::Run,
            Command::SetPluginEnabled {
                state: Some(true), ..
            } => RequestKind::Enable,
            Command::SetPluginEnabled {
                state: Some(false), ..
            } => RequestKind::Disable,
            Command::SetPluginEnabled { state: None, .. } => RequestKind::Toggle,
            Command::AddPlugin { .. } => RequestKind::Install,
            Command::Notify(_) => RequestKind::Notify,
            Command::SetEphemeralPlugin { .. } => RequestKind::Ephemeral,
        }
    }

    /// The name this kind has in the configuration file.
    pub fn as_str(self) -> &'static str {
        match self {
            RequestKind::Run => "run",
            RequestKind::RunWithVariables => "run_with_variables",
            RequestKind::Enable => "enable",
            RequestKind::Disable => "disable",
            RequestKind::Toggle => "toggle",
            RequestKind::RefreshAll => "refresh_all",
            RequestKind::Notify => "notify",
            RequestKind::Install => "install",
            RequestKind::Ephemeral => "ephemeral",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "run" => RequestKind::Run,
            "run_with_variables" => RequestKind::RunWithVariables,
            "enable" => RequestKind::Enable,
            "disable" => RequestKind::Disable,
            "toggle" => RequestKind::Toggle,
            "refresh_all" => RequestKind::RefreshAll,
            "notify" => RequestKind::Notify,
            "install" => RequestKind::Install,
            "ephemeral" => RequestKind::Ephemeral,
            _ => return None,
        })
    }

    /// Every kind, for documentation tables and the settings page.
    pub const ALL: [RequestKind; 9] = [
        RequestKind::Run,
        RequestKind::RunWithVariables,
        RequestKind::Enable,
        RequestKind::Disable,
        RequestKind::Toggle,
        RequestKind::RefreshAll,
        RequestKind::Notify,
        RequestKind::Install,
        RequestKind::Ephemeral,
    ];

    /// Whether a remembered answer may exist for this kind.
    ///
    /// `addplugin` may not: the name it installs does not exist yet, so a rule
    /// naming it would authorise whatever later link reuses that name.
    pub fn rememberable(self) -> bool {
        self != RequestKind::Install
    }
}

impl std::fmt::Display for RequestKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A remembered answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Deny => "deny",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "allow" => Decision::Allow,
            "deny" => Decision::Deny,
            _ => return None,
        })
    }
}

/// What to do with one command from one origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Allow,
    Ask,
    Deny,
}

/// One remembered decision: this kind, for this plugin (`None` for the kinds
/// that name no plugin), answered with `decision`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rule {
    /// The kind's configuration name; kept as text so a hand-edited file is
    /// repaired rather than rejected.
    pub kind: String,
    /// The plugin's name, case-insensitive; absent for kinds that name none
    /// (`refresh_all`, `notify`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    pub decision: String,
}

impl Rule {
    pub fn new(kind: RequestKind, plugin: Option<&str>, decision: Decision) -> Self {
        Rule {
            kind: kind.as_str().to_string(),
            plugin: plugin
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string),
            decision: decision.as_str().to_string(),
        }
    }

    /// The typed rule, or `None` when the text is not one this program knows.
    pub fn parsed(&self) -> Option<(RequestKind, Option<&str>, Decision)> {
        Some((
            RequestKind::parse(&self.kind)?,
            self.plugin.as_deref(),
            Decision::parse(&self.decision)?,
        ))
    }

    /// Whether two rules answer the same question — the same kind for the same
    /// plugin — so a new answer replaces the old one instead of piling up.
    pub fn same_target(left: &Rule, right: &Rule) -> bool {
        let name = |rule: &Rule| {
            rule.plugin
                .as_deref()
                .map(str::trim)
                .map(str::to_ascii_lowercase)
        };
        left.kind.trim().eq_ignore_ascii_case(right.kind.trim()) && name(left) == name(right)
    }

    /// The plugin name in the form rules compare: trimmed, control characters
    /// refused, bounded.
    pub fn clean_plugin(plugin: Option<&str>) -> Option<String> {
        let plugin = plugin?.trim();
        if plugin.is_empty() || plugin.chars().count() > 64 || plugin.chars().any(char::is_control)
        {
            return None;
        }
        Some(plugin.to_string())
    }
}

/// Whether `rule` answers `kind` for `plugin`.
///
/// A rule without a plugin answers every plugin of its kind; a rule with one
/// answers only that plugin, compared case-insensitively.
fn answers(rule: &Rule, kind: RequestKind, plugin: Option<&str>) -> bool {
    let Some((rule_kind, rule_plugin, _)) = rule.parsed() else {
        return false;
    };
    if rule_kind != kind {
        return false;
    }
    match rule_plugin {
        None => true,
        Some(name) => plugin.is_some_and(|asked| asked.eq_ignore_ascii_case(name)),
    }
}

/// What to do with `kind`, asked for `plugin`, from `source`.
///
/// The last matching rule wins, so a later deny can override an earlier allow
/// for the same plugin and kind. The ceiling is consulted first: a command the
/// access level refuses never reaches the prompt.
pub fn decide(
    access: Access,
    source: Source,
    kind: RequestKind,
    plugin: Option<&str>,
    rules: &[Rule],
) -> Outcome {
    if !access.allows(source) {
        return Outcome::Deny;
    }
    if kind == RequestKind::Install {
        return Outcome::Ask;
    }
    if source == Source::Internal {
        return Outcome::Allow;
    }
    for rule in rules.iter().rev() {
        if answers(rule, kind, plugin) {
            return match rule.parsed() {
                Some((_, _, Decision::Allow)) => Outcome::Allow,
                Some((_, _, Decision::Deny)) => Outcome::Deny,
                None => continue,
            };
        }
    }
    Outcome::Ask
}

/// The sentence a prompt shows: what the link wants to do, in the reader's
/// terms. `plugin` is the name the command names, when the caller resolved it.
pub fn intent(kind: RequestKind, plugin: Option<&str>, command: &Command) -> String {
    let name = plugin.unwrap_or("this plugin").to_string();
    match (kind, command) {
        (RequestKind::RefreshAll, _) => "Run every plugin now.".to_string(),
        (RequestKind::Run, _) => format!("Run the plugin \"{name}\" now."),
        (RequestKind::RunWithVariables, Command::RefreshPlugin { env, .. }) => {
            format!(
                "Run the plugin \"{name}\" now with {} variable(s) from the link.",
                env.len()
            )
        }
        (RequestKind::RunWithVariables, _) => {
            format!("Run the plugin \"{name}\" now with variables from the link.")
        }
        (RequestKind::Enable, _) => format!("Enable the plugin \"{name}\"."),
        (RequestKind::Disable, _) => format!("Disable the plugin \"{name}\"."),
        (RequestKind::Toggle, _) => {
            format!("Switch the plugin \"{name}\" between enabled and disabled.")
        }
        (RequestKind::Install, _) => format!("Install a plugin as \"{name}\"."),
        (RequestKind::Ephemeral, _) => {
            format!("Create an ephemeral plugin named \"{name}\".")
        }
        (RequestKind::Notify, Command::Notify(notification)) => {
            let title = notification.title.trim();
            let title = if title.is_empty() {
                "(no title)"
            } else {
                title
            };
            match notification.href.as_deref() {
                Some(href) => match href.split_once(':') {
                    Some(("http" | "https", _)) => format!(
                        "Post a notification titled \"{title}\" with a link."
                    ),
                    Some((scheme, _)) => format!(
                        "Post a notification titled \"{title}\", linking to a \"{scheme}:\" address. A browser link is not what it seems here."
                    ),
                    None => format!("Post a notification titled \"{title}\"."),
                },
                None => format!("Post a notification titled \"{title}\"."),
            }
        }
        (RequestKind::Notify, _) => "Post a notification.".to_string(),
    }
}

/// `Allow`, `Deny`, or `Ask` — the word the log and the prompt use.
impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Allow => "allow",
            Outcome::Ask => "ask",
            Outcome::Deny => "deny",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{decide, intent, Decision, Outcome, RequestKind, Rule};
    use crate::url::{Access, Source};

    fn rules() -> Vec<Rule> {
        vec![
            Rule::new(RequestKind::Notify, None, Decision::Allow),
            Rule::new(RequestKind::Run, Some("overview"), Decision::Deny),
        ]
    }

    /// The reader's own menu rows are code they installed: they run.
    #[test]
    fn an_internal_row_runs_without_a_rule() {
        for kind in RequestKind::ALL {
            let outcome = decide(Access::All, Source::Internal, kind, Some("p"), &[]);
            let expected = if kind == RequestKind::Install {
                // The name it installs does not exist yet.
                Outcome::Ask
            } else {
                Outcome::Allow
            };
            assert_eq!(outcome, expected, "{kind}");
        }
    }

    /// A link asks until the reader answers it once.
    #[test]
    fn an_external_link_asks_without_a_rule() {
        for kind in RequestKind::ALL {
            for source in [Source::Cli, Source::Handler] {
                assert_eq!(
                    decide(Access::All, source, kind, Some("p"), &[]),
                    Outcome::Ask,
                    "{kind} from {source:?}"
                );
            }
        }
    }

    #[test]
    fn install_always_asks_even_with_a_rule() {
        let rules = vec![Rule::new(RequestKind::Install, Some("p"), Decision::Allow)];
        assert_eq!(
            decide(
                Access::All,
                Source::Cli,
                RequestKind::Install,
                Some("p"),
                &rules
            ),
            Outcome::Ask
        );
        assert_eq!(
            decide(
                Access::All,
                Source::Internal,
                RequestKind::Install,
                Some("p"),
                &rules
            ),
            Outcome::Ask
        );
    }

    #[test]
    fn a_rule_answers_its_own_kind_and_plugin() {
        let rules = rules();
        assert_eq!(
            decide(
                Access::All,
                Source::Cli,
                RequestKind::Notify,
                Some("anything"),
                &rules
            ),
            Outcome::Allow // a rule without a plugin covers every plugin of its kind
        );
        assert_eq!(
            decide(
                Access::All,
                Source::Cli,
                RequestKind::Run,
                Some("overview"),
                &rules
            ),
            Outcome::Deny
        );
        assert_eq!(
            decide(
                Access::All,
                Source::Cli,
                RequestKind::Run,
                Some("styled"),
                &rules
            ),
            Outcome::Ask // a rule names one plugin
        );
        assert_eq!(
            decide(
                Access::All,
                Source::Cli,
                RequestKind::RefreshAll,
                None,
                &rules
            ),
            Outcome::Ask // a kind with no rule still asks
        );
    }

    #[test]
    fn a_plugin_name_is_compared_without_case() {
        let rules = vec![Rule::new(
            RequestKind::Run,
            Some("Overview"),
            Decision::Deny,
        )];
        assert_eq!(
            decide(
                Access::All,
                Source::Cli,
                RequestKind::Run,
                Some("overview"),
                &rules
            ),
            Outcome::Deny
        );
    }

    #[test]
    fn the_last_matching_rule_wins() {
        let rules = vec![
            Rule::new(RequestKind::Notify, None, Decision::Allow),
            Rule::new(RequestKind::Notify, None, Decision::Deny),
        ];
        assert_eq!(
            decide(Access::All, Source::Cli, RequestKind::Notify, None, &rules),
            Outcome::Deny
        );
    }

    #[test]
    fn the_ceiling_is_consulted_first() {
        assert_eq!(
            decide(
                Access::Off,
                Source::Internal,
                RequestKind::Run,
                Some("p"),
                &[]
            ),
            Outcome::Deny
        );
        assert_eq!(
            decide(
                Access::Internal,
                Source::Cli,
                RequestKind::Run,
                Some("p"),
                &[]
            ),
            Outcome::Deny
        );
        // A rule cannot widen the ceiling.
        let rules = vec![Rule::new(RequestKind::Run, None, Decision::Allow)];
        assert_eq!(
            decide(
                Access::Internal,
                Source::Cli,
                RequestKind::Run,
                Some("p"),
                &rules
            ),
            Outcome::Deny
        );
    }

    #[test]
    fn a_broken_rule_text_answers_nothing() {
        let rules = vec![
            Rule {
                kind: "teleport".to_string(),
                plugin: None,
                decision: "allow".to_string(),
            },
            Rule {
                kind: RequestKind::Run.as_str().to_string(),
                plugin: None,
                decision: "maybe".to_string(),
            },
        ];
        assert_eq!(
            decide(
                Access::All,
                Source::Cli,
                RequestKind::Run,
                Some("p"),
                &rules
            ),
            Outcome::Ask
        );
    }

    #[test]
    fn the_prompt_says_what_the_link_will_do() {
        use crate::url::{Command, PluginSource, PluginSources};
        let refresh = Command::RefreshPlugin {
            name: Some("overview".to_string()),
            index: None,
            env: Default::default(),
        };
        assert_eq!(
            intent(RequestKind::Run, Some("overview"), &refresh),
            "Run the plugin \"overview\" now."
        );
        let install = Command::AddPlugin {
            name: Some("new".to_string()),
            sources: PluginSources::Single(PluginSource::Url("https://x/y.sh".to_string())),
        };
        assert!(intent(RequestKind::Install, Some("new"), &install).contains("Install a plugin"));
        let notification = crate::url::Notification {
            title: "Update".to_string(),
            subtitle: String::new(),
            body: String::new(),
            href: Some("file:///etc/passwd".to_string()),
            silent: false,
        };
        let sentence = intent(RequestKind::Notify, None, &Command::Notify(notification));
        assert!(sentence.contains("\"file:\" address"), "{sentence}");
    }

    /// A remembered answer replaces the earlier one for the same target, so the
    /// list stays one row per plugin and kind.
    #[test]
    fn a_new_answer_replaces_the_old_one() {
        let allow = Rule::new(RequestKind::Run, Some("Overview"), Decision::Allow);
        let deny = Rule::new(RequestKind::Run, Some("overview"), Decision::Deny);
        assert!(Rule::same_target(&allow, &deny));
        assert!(!Rule::same_target(
            &allow,
            &Rule::new(RequestKind::Notify, Some("overview"), Decision::Allow)
        ));
        assert!(!Rule::same_target(
            &allow,
            &Rule::new(RequestKind::Run, None, Decision::Allow)
        ));
    }

    /// "Always deny" is a refusal that outlives the prompt.
    #[test]
    fn a_remembered_deny_refuses_the_next_request() {
        let rules = vec![Rule::new(RequestKind::Notify, None, Decision::Deny)];
        assert_eq!(
            decide(Access::All, Source::Cli, RequestKind::Notify, None, &rules),
            Outcome::Deny
        );
    }

    #[test]
    fn only_install_is_unrememberable() {
        for kind in RequestKind::ALL {
            assert_eq!(kind.rememberable(), kind != RequestKind::Install, "{kind}");
        }
    }
}
