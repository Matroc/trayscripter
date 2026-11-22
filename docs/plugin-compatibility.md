# Plugin compatibility with SwiftBar and xbar

## Summary

Two upstream plugin collections were pinned and read:

| corpus | commit | what it ships | scripts evaluated |
|---|---|---|---|
| `matryer/xbar-plugins` | `44180ccde9372a830db2702a57b32f03572e02b2` (2026-11-16) | the BitBar/xbar originals | 765 |
| `swiftbar/swiftbar-plugins` | `470682f64a712fa4c25ba1cd3356479f24ecc45c` | an index only: `repository.json` with 541 entries and no scripts | 539 |

`swiftbar-plugins` has shipped no plugin file since its last commit in 2020: `LICENSE`,
`README.md` and `repository.json`. Its 541 entries were therefore resolved onto the scripts they
name — 510 still exist in the xbar tree (424 at the indexed path, the rest moved by upstream
refactors) and 29 were removed from xbar since 2020 and were recovered from xbar's own git history
(`System/Day-Night Color Profile Selector.15s.sh` and the other 28 are marked as recovered in
§4.2). Two entries name a script another entry already names, so 541 entries cover 539 distinct
scripts. Every number below is a count of **scripts**, not of index entries.

All 794 rows are read from source text, never from a run (§Method, §2.1). 95 of those scripts
were then read independently by four agents and their verdicts reconciled against the scan (§7):
`features` agree on 94 of 95, platform on 90 of 95, the Linux and Windows guesses on 87 of
95.

**The six answers**

| question | answer | where |
|---|---|---|
| Do the plugins use features we lack? | Barely: 35 of 794 (4 %) use any surface we do not implement, and every one is the same two keys — `sfimage` (6) and the BitBar-era environment variables (`$BitBarDarkMode` 16, `$BitBar` 5, `$XBAR` 2, `$XBAR_PLUGINS_DIR` 3, `$OSTYPE`/`$OSVER`/`$BitBarVersion`, `$XBAR_DISABLE_SLEEP_DIR`). No metadata tag, no other parameter, no other environment variable is missing. | §5 |
| Would they install unchanged on the macOS build? | 759 of 794 (96 %) use only surfaces we implement; 35 do not, all for those two reasons. | §2.3 |
| Would they run unchanged on every platform? | 540 of 794 (68 %) are portable by source: 238 (30 %) call a macOS-only API or path. | §2.2 |
| Can a plugin repository entry be installed through `trayscripter://addplugin`? | Only when it is one regular file: 752 of 794 (95 %) qualify. The 32 that read a sibling file and the 10 with an unusable extension can only be placed by hand — the URL forms write exactly one file and cannot fetch siblings or create directories. | §4 |
| What external software do they call, and could they run on Linux and Windows? | 41 % call POSIX userland, 27 % a macOS API, 20 % network tools, 5 % third-party apps, 4 % a non-shell runtime. The guess (§3.3) is `likely` on Linux and Windows for 364, `unlikely` for 192, `no` for 238. No plugin calls a Windows-only tool. | §3 |
| Where can interoperability improve? | `sfimage`/`sfsize` with a portable substitution, the BitBar-era variables, `param0`, and one URL form that can place a bundle. | §8 |

**Two corpus facts worth knowing before reading further.** Nothing in either corpus uses
`<xbar.schedule>` (0 plugins), `<xbar.type>` (0) or `~~~` streaming frames (1), so the scheduler and
streaming support are unused surface; and 46 plugins hand-roll a schedule or a date calculation
inside the script instead. `<xbar.var>` (131 plugins) is the one SwiftBar-era metadata tag the corpus
does use, and we implement it.
## Method

No plugin was executed: every verdict here is read from the plugin's source text. Nothing was
installed, no URL a plugin prints was followed, and no corpus file was run — the scanner is a
regular-expression reader over file contents, and the read-through agents were given the same
constraint.

**Corpus.** Both collections were downloaded as tarballs of `main` and pinned by commit
(`xbar.sha`, `swiftbar.sha`). A *plugin file* is any file under either tree that is not an image, a
document, a lockfile or a dotfile config, and that either carries a shebang or has a script
extension (`sh bash zsh py rb js ts mjs pl php swift go lua rkt scpt R lisp space`). That yields
765 xbar scripts and, after resolving the SwiftBar index, 29 scripts that only the index still
lists — 794 rows. Nine files the independent count sees are deliberately not rows, because none of them can be a
plugin: three `.gitignore` files, `.jshintrc`, `.python-version`, a `.b64` image sidecar, a
`pyproject.toml` and two `LICENSE` files. 794 rows against 803 counted files, with that difference
accounted for, is verification 1 of the plan's checks.

**What a row records.** Metadata tags (`<xbar.KEY>`, `<swiftbar.KEY>`, `<trayscripter.KEY>`),
line parameters (`key=` on an output line: a line carrying `|`, a `printf`/`echo`/`print`
argument, or a heredoc body), environment variables from the `$SWIFTBAR*`/`$XBAR*`/`$BitBar*`/`$OS*`/
`$TRAYSCRIPTER*`/`$PACKAGE*` families (including `getenv("...")` and `process.env....` forms),
the commands it invokes, the interpreter its shebang names, whether it reads a sibling file (a `$(dirname …)`,
`${0%/*}`, `$BASH_SOURCE`, `./name.ext` or `$VAR/name.ext` reference, outside comments, whose target
is not the plugin itself), and whether one URL could install it.

**Verdicts.** `features: complete` means the source uses no line parameter, no *behavioural*
metadata tag and no environment variable outside the implemented surface (§1). A missing *cosmetic*
tag cannot make a plugin incomplete: an unknown tag is ignored outright, so it only leaves the
About panel unfilled. `platform: macos-only` means the source calls a macOS-only command or
references `/Applications/`, `~/Library/` or `.app/Contents`; otherwise `portable`.

**The `linux` and `windows` columns are a labelled guess, not a test.** They apply one ordered rule
table to the command list: a macOS marker means `no` on both; a Linux-only command means `likely`
on Linux and `unlikely` on Windows; a Windows-only command the reverse; a runtime other than a
POSIX shell or `python3` means `unlikely`; BSD-only flags (`date -v`, `sed -i ''`, `stat -f`,
`md5 -q`) mean `unlikely`; anything left is POSIX userland and reads `likely` on both. Windows
`likely` means "runs inside the configured POSIX environment" (Git-for-Windows bash, MSYS2 or WSL2),
never native Windows.

**Reason codes** keep the lists short, and each code is defined once here:

| code | meaning |
|---|---|
| `P:<param>` | a line parameter outside the implemented set |
| `T:<tag>` | a behavioural metadata tag outside the implemented set — the scan found none |
| `E:<env>` | an environment variable we do not set |
| `M:<command>` | needs a macOS-only API or command; not a gap of ours, the platform's |
| `R:<runtime>` | needs a runtime that is not there by default |

Only `P`, `T` and `E` affect the `features` verdict. `M` and `R` explain the `linux`/`windows` guess
and are carried in Appendix B's `why` column.

**What the scan cannot see.** Commands reached through a variable (`$oathtool`, `$lpass`), a
parameter built by concatenation (`addimage="image="$(cat …)`), a click action that names a
program without calling it at refresh time (`bash=open`), and anything an interpreter helper
library emits. §7.4 lists the cases the read-through found and what was corrected; the residual
misses are stated with the numbers they affect rather than patched with guesses.
## 1 What we implement

The three tables below are the surface the scan compares against; each was produced by running the
command over `src/`, not by reading documentation.

```sh
rg -o 'params\.(get|bool|int|args)\("[A-Za-z0-9]+"\)' src/ | sed 's/.*("\([A-Za-z0-9]*\)").*/\1/' | sort -u
```

The keys that command `params` rather than menu lines are URL-command and control parameters, not
line parameters: `title`, `subtitle`, `body`, `href`, `silent` on `notify`; `name`, `index`,
`src`, `content`, `exitafter` on the plugin verbs; `plugin`, `surface` on the control verbs
(`src/control.rs`); `dpr`, `w`, `zoom` on a webview (`src/webview.rs`). They are listed in §1.4.

### 1.1 Line parameters

| parameter | where it is read |
|---|---|
| `href`, `bash`/`shell`, `stdin`, `refresh`, `terminal`, `webview`, `webvieww`, `webviewh`, `zoom` | `src/menu/action.rs`, `src/menu/mod.rs`, `src/webview.rs` |
| `image`, `templateimage` | `src/menu/mod.rs:1207` (base64 data URI, `;base64,` decoded by `src/icons.rs:352`) |
| `color`, `sfcolor`, `font`, `size` | `src/menu/mod.rs` styling pass |
| `length`, `trim`, `md`, `ansi`, `emojize`, `symbolize`, `tooltip` | `src/parse.rs:312-353` (span rendering) |
| `dropdown`, `alternate`, `checked`, `fold`, `disabled`, `alwaysvisible`, `droptypes`, `badge`, `scale` | `src/menu/mod.rs:1022-1150` |
| `key` (menu accelerator), `shortcut` (global hotkey) | `src/menu/mod.rs:1062`, `1119`, `1242` |
| `sfconfig`, `sfvalue` | `src/menu/mod.rs:241-250` (`sfconfig` is base64 JSON) |
| `param1` … `paramN` | `src/model.rs:50-64`, passed to a `bash=` action in numeric order (`src/menu/action.rs:51`) |

Keys are lower-cased before lookup (`src/parse.rs:248`), so `templateImage=` and `templateimage=`
are the same key. That is also why a plugin from either collection works unchanged: SwiftBar
lower-cases too.

Not implemented: `sfimage`, `sfsize`, `param0`.

### 1.2 Metadata tags

| tag | effect |
|---|---|
| `title`, `version`, `author`, `author.github`, `desc`, `image`, `dependencies`, `abouturl` | About panel only |
| `hideabout`, `hideruninterminal`, `hidelastupdated`, `hidedisableplugin`, `hideswiftbar` | hides one of our own rows |
| `type` | `streamable` enables `~~~` frames (`src/stream.rs:3`, `312-356`) |
| `schedule` | `<swiftbar.schedule>` cron alternatives (`src/scheduler.rs:277`, `src/cron.rs`) |
| `environment` | variables exported for the run |
| `var` | declared user variables (`string`, `number`, `boolean`, `select`) |
| `runinbash`, `refreshonopen`, `refreshdelay`, `collapseonclose`, `persistentwebview`, `usetrailingstreamseparator`, `alwaysvisible`, `droptypes` | behaviour of the run, the window or the icon |

Unknown tags are ignored (`src/metadata.rs:155-159`).

### 1.3 Environment

`src/runner.rs:459-521` builds the environment: `SWIFTBAR`, `SWIFTBAR_VERSION`, `SWIFTBAR_BUILD`,
`SWIFTBAR_PLUGINS_PATH`, `SWIFTBAR_PLUGIN_PATH`, `SWIFTBAR_PLUGIN_CACHE_PATH`,
`SWIFTBAR_PLUGIN_DATA_PATH`, `SWIFTBAR_PLUGIN_REFRESH_REASON`, `SWIFTBAR_LAUNCH_TIME`,
`OS_APPEARANCE`, `OS_VERSION_MAJOR`, `OS_VERSION_MINOR`, `OS_VERSION_PATCH`, `OS_LAST_SLEEP_TIME`,
`OS_LAST_WAKE_TIME`, `XBARDarkMode`, `TRAYSCRIPTER`, `TRAYSCRIPTER_VERSION`, plus
`SWIFTBAR_PLUGIN_PACKAGE_PATH`, `PACKAGE_DIR`, `PACKAGE_LIB_DIR`, `PACKAGE_BIN_DIR`,
`PACKAGE_ASSETS_DIR` and `PACKAGE_RESOURCES_DIR` for a bundle.

### 1.4 URL commands

`addplugin`, `setephemeralplugin`, `refreshplugin`, `refreshallplugins`, `enableplugin`, `disableplugin`,
`toggleplugin`, `notify` (`src/url.rs:90-95`). Parameters: `name`, `index` (`refreshplugin`),
`src`, `content` (`addplugin`), `exitafter` (`setephemeralplugin`); on `notify` `title`, `subtitle`,
`body`, `href`, `silent`; on the control verbs `plugin`, `surface`; on a webview `dpr`, `w`,
`zoom`. `refreshplugin` also folds every other query key into the run's environment, upper-cased
(`src/url.rs:118-137`).
## 2 Compatibility

### 2.1 Matrix

| corpus | features | platform | URL install | plugins |
|---|---|---|---|---|
| `swiftbar` | complete | macos-only | yes | 4 |
| `swiftbar` | complete | portable | no | 1 |
| `swiftbar` | complete | portable | yes | 23 |
| `swiftbar` | incomplete | portable | yes | 1 |
| `xbar` | complete | macos-only | no | 18 |
| `xbar` | complete | macos-only | yes | 197 |
| `xbar` | complete | portable | no | 18 |
| `xbar` | complete | portable | yes | 498 |
| `xbar` | incomplete | macos-only | no | 4 |
| `xbar` | incomplete | macos-only | yes | 15 |
| `xbar` | incomplete | portable | no | 1 |
| `xbar` | incomplete | portable | yes | 14 |

Corpus rows: 765 scripts shipped in `xbar-plugins` plus 29 scripts that only SwiftBar's index still lists. 539 rows are listed by SwiftBar's `repository.json`.

### 2.2 Runs unchanged on every platform

Features complete and no macOS-only marker: nothing in the source uses a surface we lack, and nothing in it needs an Apple API.

| category | count | plugins |
|---|---:|---|
| (root) | 1 | `xbar-plugins-main/.test.py` |
| AI | 1 | `xbar-plugins-main/AI/001-openrouter-credits-tracker.10m.sh` |
| AWS | 8 | `xbar-plugins-main/AWS/asg-status.5m.sh`<br>`xbar-plugins-main/AWS/awsmonthcost.1h.sh`<br>`xbar-plugins-main/AWS/cloudformation-status.30s.py`<br>`xbar-plugins-main/AWS/cloudwatch-alarms.30s.py`<br>`xbar-plugins-main/AWS/ecs-cluster.10m.sh`<br>`xbar-plugins-main/AWS/elb.30s.sh`<br>`xbar-plugins-main/AWS/pipeline-status.1m.py`<br>`xbar-plugins-main/AWS/sqs-status.1m.sh` |
| Cloud | 2 | `xbar-plugins-main/Cloud/GCP/gcp-project-switcher.1d.sh`<br>`xbar-plugins-main/Cloud/scaleway.sh` |
| Cryptocurrency | 86 | `swiftbar-scripts/Cryptocurrency/Bitcoin/Bitcurex.10s.sh`<br>`swiftbar-scripts/Cryptocurrency/cryptocurrency-rates-uk.10m.py`<br>`xbar-plugins-main/Cryptocurrency/99-crypto.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitcoin.de/last.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_all.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_btcusd.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitoex.com/bitoex-buy-and-sell.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitstamp.net/last.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitx.co/buy-and-sell.1m.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/blocktime.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/btc.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/accounts.1h.rb`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/balance.1h.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/buy-and-sell.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/buy.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/sell.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/spot-buy-and-sell.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/spotrate.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinone.co.kr/coinone.15s.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/huobi.com/huobiprice.1s.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/mayer-multiple.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/mempool.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/tr-markets.1m.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/winkdex.com/winkdex.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Blackcoin/blk-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Blackcoin/blk-usd.py`<br>`xbar-plugins-main/Cryptocurrency/CoinbaseBuy.1m.rkt`<br>`xbar-plugins-main/Cryptocurrency/CoinbasePrices.sh`<br>`xbar-plugins-main/Cryptocurrency/CryptoPrices.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Dash/dash-coincap-binance.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Dash/dash-coincap-poloniex.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Dogecoin/doge-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Dogecoin/doge-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth-usd.1s.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth_all_in_one.5s.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth_basefee.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth_wallet_balances.1m.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethbtc.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ether-eur-kraken.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethgas.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethminer.5s.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethusd.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/gasnow.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/FlyingTulip/flyingtulip.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Helium/helium-hotspot-rewards.15m.js`<br>`xbar-plugins-main/Cryptocurrency/Lisk/lsk-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Lisk/lsk-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Lisk/lskbtc.sh`<br>`xbar-plugins-main/Cryptocurrency/Litecoin/ltc-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Litecoin/ltc-usd.1s.py`<br>`xbar-plugins-main/Cryptocurrency/Litecoin/ltc.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-btc-bitfinex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-btc-kraken.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-btc-poloniex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-cny-bter.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-usd-bitfinex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-usd-kraken.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-usd-poloniex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Polygon/polygon_gas_widget.10m.rb`<br>`xbar-plugins-main/Cryptocurrency/Ripple/xrp-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Ripple/xrp-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Ripple/xrpusd.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Solana/Solana_Price_Ticker.30s.py`<br>`xbar-plugins-main/Cryptocurrency/Vertcoin/vtc-btc-bittrex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/binance-ticker.6s.py`<br>`xbar-plugins-main/Cryptocurrency/bitso-btc-eth-xrp.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/bitso-prices.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/btcmarkets.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/c20.py`<br>`xbar-plugins-main/Cryptocurrency/cardano.10s.py`<br>`xbar-plugins-main/Cryptocurrency/coincap.1m.py`<br>`xbar-plugins-main/Cryptocurrency/coincaplite.1m.py`<br>`xbar-plugins-main/Cryptocurrency/coinmarketcap.30m.py`<br>`xbar-plugins-main/Cryptocurrency/cryptocompare-portfolio.1m.rb`<br>`xbar-plugins-main/Cryptocurrency/decred-btc-poloniex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/garlicoin.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/guild.1m.py`<br>`xbar-plugins-main/Cryptocurrency/mempool.space`<br>`xbar-plugins-main/Cryptocurrency/miner_stat_fetch.1m.py`<br>`xbar-plugins-main/Cryptocurrency/multichain_gas_widget.5s.rb`<br>`xbar-plugins-main/Cryptocurrency/nomics_bitbar.py`<br>`xbar-plugins-main/Cryptocurrency/okx_ticker.10s.py` |
| Dev | 120 | `swiftbar-scripts/Dev/AlexaRank/alexa_rank.1h.py`<br>`swiftbar-scripts/Dev/Emacs/emacs-package-updates.1d.sh`<br>`swiftbar-scripts/Dev/Gitlab/gitlab_merge_requests.js`<br>`swiftbar-scripts/Dev/Homebrew/brew-updates.1h.sh`<br>`swiftbar-scripts/Dev/Homebrew/homebrewcask.1d.sh`<br>`swiftbar-scripts/Dev/Pastebin/pastebin.1m.sh`<br>`xbar-plugins-main/Dev/Acquia/.acquia-includes.php`<br>`xbar-plugins-main/Dev/Acquia/001-acquia-list-apps.1h.php`<br>`xbar-plugins-main/Dev/Acquia/001-acquia-list-ides.1h.php`<br>`xbar-plugins-main/Dev/AzureDevOps/build-status.1m.js`<br>`xbar-plugins-main/Dev/Buildkite/buildkite.1m.sh`<br>`xbar-plugins-main/Dev/ClaudeUsage/claude_usage.15s.py`<br>`xbar-plugins-main/Dev/Codeship/codeship-single.30s.py`<br>`xbar-plugins-main/Dev/Codeship/codeship.1m.js`<br>`xbar-plugins-main/Dev/Codeship/codeship.1m.py`<br>`xbar-plugins-main/Dev/Docker/docker-disk.1m.sh`<br>`xbar-plugins-main/Dev/Docker/docker-stats.10s.sh`<br>`xbar-plugins-main/Dev/Docker/docker-status.1m.sh`<br>`xbar-plugins-main/Dev/Docker/docker-sync-status.1m.sh`<br>`xbar-plugins-main/Dev/Docker/numContainers.5s.sh`<br>`xbar-plugins-main/Dev/Git/daily-standup.sh`<br>`xbar-plugins-main/Dev/Git/get_pull_requests_bitbar.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/github-ci.1m.php`<br>`xbar-plugins-main/Dev/GitHub/github-contribution.10m.rb`<br>`xbar-plugins-main/Dev/GitHub/github-pr-buddy.30m.py`<br>`xbar-plugins-main/Dev/GitHub/github-pr-list.10m.ts`<br>`xbar-plugins-main/Dev/GitHub/github-release-buddy.30m.py`<br>`xbar-plugins-main/Dev/GitHub/github-review-requests-TS-5m.ts`<br>`xbar-plugins-main/Dev/GitHub/github-review-requests.5m.py`<br>`xbar-plugins-main/Dev/GitHub/github-trending.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/github_status.10m.py`<br>`xbar-plugins-main/Dev/GitHub/github_watch.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/github_work_list.1m.mjs`<br>`xbar-plugins-main/Dev/GitHub/merge-freeze.5m.rb`<br>`xbar-plugins-main/Dev/GitHub/notifications.30s.py`<br>`xbar-plugins-main/Dev/GitHub/prnotii.5m.js`<br>`xbar-plugins-main/Dev/GitHub/pull-requests.5m.js`<br>`xbar-plugins-main/Dev/GitHub/repo-issues.5m.js`<br>`xbar-plugins-main/Dev/GitHub/swift-trending.15m.swift`<br>`xbar-plugins-main/Dev/Gitlab/gitlab-ci-status.5s.sh`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_ci.1m.py`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_glance.15m.py`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_merge_requests.1m.js`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_pipeline_rag.30s.rb`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_projects.js`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_status.10m.sh`<br>`xbar-plugins-main/Dev/Homebrew/brew-services.10m.rb`<br>`xbar-plugins-main/Dev/Homebrew/brew-updates.1h.rb`<br>`xbar-plugins-main/Dev/Hosting/DigitalOcean/digitalocean.1h.js`<br>`xbar-plugins-main/Dev/Hosting/Heroku/heroku.1m.rb`<br>`xbar-plugins-main/Dev/Hosting/Heroku/herokuappserrors.1h.rb`<br>`xbar-plugins-main/Dev/Hosting/Heroku/listapps.5m.sh`<br>`xbar-plugins-main/Dev/Hosting/Linode/Linode.5m.php`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-all-jobs.status.1m.py`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-latest-build-status.1m.rb`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-multiple-projects-status.1m.sh`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-status.1m.sh`<br>`xbar-plugins-main/Dev/Jira/jira-issues.10m.py`<br>`xbar-plugins-main/Dev/Kaiten/kaiten-dashboard.5m.sh`<br>`xbar-plugins-main/Dev/Kubernetes/k-get-pods.30s.sh`<br>`xbar-plugins-main/Dev/Kubernetes/kubecontext.1s.py`<br>`xbar-plugins-main/Dev/Kubernetes/kubeswitcher.1m.sh`<br>`xbar-plugins-main/Dev/Kubernetes/minikube.5s.sh`<br>`xbar-plugins-main/Dev/Mise/mise-updates.1h.rb`<br>`xbar-plugins-main/Dev/Nagios/nagios.30s.sh`<br>`xbar-plugins-main/Dev/Nagios/thruk.py`<br>`xbar-plugins-main/Dev/Netlify/netlify-vimgym.1m.sh`<br>`xbar-plugins-main/Dev/NugetDownloadCount.5h.py`<br>`xbar-plugins-main/Dev/PID/pidkiller.sh`<br>`xbar-plugins-main/Dev/PhpStormXdebugStatus.3s.sh`<br>`xbar-plugins-main/Dev/Shell/run-fastlane.rb`<br>`xbar-plugins-main/Dev/SshMenu.sh`<br>`xbar-plugins-main/Dev/Tutorial/alternate_options.sh`<br>`xbar-plugins-main/Dev/Tutorial/ansi.sh`<br>`xbar-plugins-main/Dev/Tutorial/config.sh`<br>`xbar-plugins-main/Dev/Tutorial/cycle_text_and_detail.sh`<br>`xbar-plugins-main/Dev/Tutorial/emoji.sh`<br>`xbar-plugins-main/Dev/Tutorial/images.sh`<br>`xbar-plugins-main/Dev/Tutorial/submenus.sh`<br>`xbar-plugins-main/Dev/Vagrant/vagrant.2m.pl`<br>`xbar-plugins-main/Dev/Vagrant/vagrant.30s.pl`<br>`xbar-plugins-main/Dev/Wakatime/wakatime.1m.js`<br>`xbar-plugins-main/Dev/appcenter-status.1m.rb`<br>`xbar-plugins-main/Dev/average_app_store_review_times.1h.rb`<br>`xbar-plugins-main/Dev/backlog-show-my-task.1m.rb`<br>`xbar-plugins-main/Dev/bamboo_build_status.1m.sh`<br>`xbar-plugins-main/Dev/buildbot9_status.py`<br>`xbar-plugins-main/Dev/checkRedisMemory.sh`<br>`xbar-plugins-main/Dev/circleci-check.5m.py`<br>`xbar-plugins-main/Dev/cloudflare.1m.js`<br>`xbar-plugins-main/Dev/clubhouse.rb`<br>`xbar-plugins-main/Dev/colima-status.2s.sh`<br>`xbar-plugins-main/Dev/colima.10s.sh`<br>`xbar-plugins-main/Dev/drone-status.1m.sh`<br>`xbar-plugins-main/Dev/gerrit_incoming_crs.5m.py`<br>`xbar-plugins-main/Dev/getopenPRs.10m.sh`<br>`xbar-plugins-main/Dev/git_python.5m.py`<br>`xbar-plugins-main/Dev/gogs-issues.5m.js`<br>`xbar-plugins-main/Dev/gosquared-now.30s.py`<br>`xbar-plugins-main/Dev/gulpLauncher.1h.js`<br>`xbar-plugins-main/Dev/icinga2-status.py`<br>`xbar-plugins-main/Dev/icinga2.24m.py`<br>`xbar-plugins-main/Dev/jira-my-tasks.10m.sh`<br>`xbar-plugins-main/Dev/meta_package_manager.7h.py`<br>`xbar-plugins-main/Dev/noti.1m.py`<br>`xbar-plugins-main/Dev/ntl-site-status.1m.js`<br>`xbar-plugins-main/Dev/podman.5s.sh`<br>`xbar-plugins-main/Dev/poe_balance.30m.sh`<br>`xbar-plugins-main/Dev/process-monitoring.1s.sh`<br>`xbar-plugins-main/Dev/project-list.5m.js`<br>`xbar-plugins-main/Dev/rabbitmq-status.1m.php`<br>`xbar-plugins-main/Dev/sentry.5m.js`<br>`xbar-plugins-main/Dev/tail.5s.sh`<br>`xbar-plugins-main/Dev/travis-check.2m.py`<br>`xbar-plugins-main/Dev/uptimekuma.30s.py`<br>`xbar-plugins-main/Dev/utimerobot.30s.py`<br>`xbar-plugins-main/Dev/vigil-check.5m.js`<br>`xbar-plugins-main/Dev/virtualbox-running_vms.30s.rb`<br>`xbar-plugins-main/Dev/vso-pull-requests.1m.js`<br>`xbar-plugins-main/Dev/xcode-version.1h.sh` |
| E-Commerce | 2 | `xbar-plugins-main/E-Commerce/Shopibar.15m.js`<br>`xbar-plugins-main/E-Commerce/nvidia.3m.py` |
| Email | 7 | `xbar-plugins-main/Email/gmail-checker-improved.1m.pl`<br>`xbar-plugins-main/Email/gmail-checker.sh`<br>`xbar-plugins-main/Email/imap.1m.rb`<br>`xbar-plugins-main/Email/mu-email-checker.sh`<br>`xbar-plugins-main/Email/notmuch-mail-count.30s.rb`<br>`xbar-plugins-main/Email/simple-gmail-checker.sh`<br>`xbar-plugins-main/Email/simple-mail-checker.1m.py` |
| Environment | 8 | `xbar-plugins-main/Environment/CO2-Signal.10m.py`<br>`xbar-plugins-main/Environment/conda-envs.15m.py`<br>`xbar-plugins-main/Environment/corona.1h.sh`<br>`xbar-plugins-main/Environment/covid-19_stats.15m.sh`<br>`xbar-plugins-main/Environment/covid-19_today.15m.sh`<br>`xbar-plugins-main/Environment/electricitymaps.5m.py`<br>`xbar-plugins-main/Environment/quake.1m.sh`<br>`xbar-plugins-main/Environment/solaredge.5m.py` |
| Finance | 18 | `swiftbar-scripts/Finance/currency-rates.1h.py`<br>`swiftbar-scripts/Finance/currency-tracker.1h.py`<br>`xbar-plugins-main/Finance/001-options.1h.go`<br>`xbar-plugins-main/Finance/awin-sales.60s.py`<br>`xbar-plugins-main/Finance/dolar_blue.5m.py`<br>`xbar-plugins-main/Finance/exchange-rates.5m.sh`<br>`xbar-plugins-main/Finance/fxmacrodata.15m.py`<br>`xbar-plugins-main/Finance/hours.1m.py`<br>`xbar-plugins-main/Finance/mintable.1h.zsh`<br>`xbar-plugins-main/Finance/moex.1m.rb`<br>`xbar-plugins-main/Finance/precious-metals.1h.php`<br>`xbar-plugins-main/Finance/robinhood.1m.py`<br>`xbar-plugins-main/Finance/robinhood2.1m.py`<br>`xbar-plugins-main/Finance/shiller-pe.4h.sh`<br>`xbar-plugins-main/Finance/stock-ticker.30s.py`<br>`xbar-plugins-main/Finance/stock.5s.sh`<br>`xbar-plugins-main/Finance/teller-track-spending.1h.sh`<br>`xbar-plugins-main/Finance/transferwise-currency-tracker.1m.py` |
| Games | 5 | `xbar-plugins-main/Games/baj.2m.sh`<br>`xbar-plugins-main/Games/bgo.2m.sh`<br>`xbar-plugins-main/Games/jackpot.6h.py`<br>`xbar-plugins-main/Games/riggedCoinFlip.1h.sh`<br>`xbar-plugins-main/Games/steam-dashboard.1m.sh` |
| IoT | 3 | `xbar-plugins-main/IoT/BMWcharge.15m.py`<br>`xbar-plugins-main/IoT/tesla-battery.1m.sh`<br>`xbar-plugins-main/IoT/wled.1m.js` |
| Lifestyle | 41 | `swiftbar-scripts/Lifestyle/jawbone.10m.py`<br>`swiftbar-scripts/Lifestyle/life-percentage.12h.rb`<br>`xbar-plugins-main/Lifestyle/Dexcom_BG.1m.py`<br>`xbar-plugins-main/Lifestyle/Todo/NotePlan3.15m.rb`<br>`xbar-plugins-main/Lifestyle/Todo/todo.15m.rb`<br>`xbar-plugins-main/Lifestyle/Todo/todo.30s.sh`<br>`xbar-plugins-main/Lifestyle/Trello/trello_board.30s.py`<br>`xbar-plugins-main/Lifestyle/ZoomsToday/zooms-today.1h.sh`<br>`xbar-plugins-main/Lifestyle/bear-calls.sh`<br>`xbar-plugins-main/Lifestyle/brewfather-batch-status.15m.js`<br>`xbar-plugins-main/Lifestyle/church-liturgical-calendar.1h.sh`<br>`xbar-plugins-main/Lifestyle/current_task.1m.rb`<br>`xbar-plugins-main/Lifestyle/dadjokes.5m.sh`<br>`xbar-plugins-main/Lifestyle/deathTimer.5m.py`<br>`xbar-plugins-main/Lifestyle/digital-zeitgebers.30m.py`<br>`xbar-plugins-main/Lifestyle/fortune.5m.sh`<br>`xbar-plugins-main/Lifestyle/githubzen.1m.py`<br>`xbar-plugins-main/Lifestyle/glucose-monitor.1m.py`<br>`xbar-plugins-main/Lifestyle/habitica.1h.js`<br>`xbar-plugins-main/Lifestyle/iss.1m.sh`<br>`xbar-plugins-main/Lifestyle/librelinkup.1m.py`<br>`xbar-plugins-main/Lifestyle/memento_mori.py`<br>`xbar-plugins-main/Lifestyle/moon-phase.1h.js`<br>`xbar-plugins-main/Lifestyle/muezzin.5m.sh`<br>`xbar-plugins-main/Lifestyle/nightscout-graph.50s.sh`<br>`xbar-plugins-main/Lifestyle/nightscout.1m.sh`<br>`xbar-plugins-main/Lifestyle/nightscout_monitor.1m.py`<br>`xbar-plugins-main/Lifestyle/qurandaily.1d.py`<br>`xbar-plugins-main/Lifestyle/random_quotes.5m.sh`<br>`xbar-plugins-main/Lifestyle/sleepingtime.1m.sh`<br>`xbar-plugins-main/Lifestyle/syncthing.10s.sh`<br>`xbar-plugins-main/Lifestyle/taskpaper.10s.py`<br>`xbar-plugins-main/Lifestyle/taskpaper_current_task.29s.py`<br>`xbar-plugins-main/Lifestyle/taskwarrior.4m.py`<br>`xbar-plugins-main/Lifestyle/time_on_earth.10m.rb`<br>`xbar-plugins-main/Lifestyle/todoist.1m.py`<br>`xbar-plugins-main/Lifestyle/track-correios-packages.1h.js`<br>`xbar-plugins-main/Lifestyle/transmission.4m.py`<br>`xbar-plugins-main/Lifestyle/votd.1d.rb`<br>`xbar-plugins-main/Lifestyle/write-into-menubar-bitbar-plugin.1s.sh`<br>`xbar-plugins-main/Lifestyle/zoom_onair.15s.py` |
| Music | 9 | `xbar-plugins-main/Music/fip.1m.sh`<br>`xbar-plugins-main/Music/lastfm.10s.rb`<br>`xbar-plugins-main/Music/mpd-control.20s.sh`<br>`xbar-plugins-main/Music/pianobarctl.15s.sh`<br>`xbar-plugins-main/Music/plex-status-improved-30s.py`<br>`xbar-plugins-main/Music/plex-status.1m.sh`<br>`xbar-plugins-main/Music/songkick.1d.py`<br>`xbar-plugins-main/Music/sonosBar.py`<br>`xbar-plugins-main/Music/spotctl.10s.sh` |
| Network | 49 | `swiftbar-scripts/Network/pi-hole.1m.py`<br>`xbar-plugins-main/Network/001-bandwidth_KBps_MBps.1s.sh`<br>`xbar-plugins-main/Network/NetStatus_ChineseUser.1s.sh`<br>`xbar-plugins-main/Network/aria2.3s.py`<br>`xbar-plugins-main/Network/aria2.sh`<br>`xbar-plugins-main/Network/bandwidth-test-min.2h.sh`<br>`xbar-plugins-main/Network/bandwidth-test.2h.sh`<br>`xbar-plugins-main/Network/bandwidth.1s.py`<br>`xbar-plugins-main/Network/bandwidth.1s.sh`<br>`xbar-plugins-main/Network/bandwidth_all.1s.sh`<br>`xbar-plugins-main/Network/bandwidth_primary.1s.sh`<br>`xbar-plugins-main/Network/bandwidth_total.2s.lua`<br>`xbar-plugins-main/Network/bitping.10s.sh`<br>`xbar-plugins-main/Network/bluetooth_connection.5s.sh`<br>`xbar-plugins-main/Network/checkhosts.1m.go`<br>`xbar-plugins-main/Network/external-ip-1.0.1h.sh`<br>`xbar-plugins-main/Network/globalprotect-vpn.10m.sh`<br>`xbar-plugins-main/Network/got-internet.2s.sh`<br>`xbar-plugins-main/Network/iCloud-Private-Relay-Status.6m.sh`<br>`xbar-plugins-main/Network/internal-ip.1h.sh`<br>`xbar-plugins-main/Network/internet-status.2s.sh`<br>`xbar-plugins-main/Network/ip-flag.2m.rb`<br>`xbar-plugins-main/Network/isccond.5m.sh`<br>`xbar-plugins-main/Network/mullvad-vpn-status.5m.sh`<br>`xbar-plugins-main/Network/network-latency.5s.py`<br>`xbar-plugins-main/Network/nord-vpn-status.js`<br>`xbar-plugins-main/Network/openfortivpn.sh`<br>`xbar-plugins-main/Network/pi-hole.10m.py`<br>`xbar-plugins-main/Network/pia-vpn-status.5m.sh`<br>`xbar-plugins-main/Network/ping.10s.sh`<br>`xbar-plugins-main/Network/protonvpn.15m.py`<br>`xbar-plugins-main/Network/public-ip.1s.sh`<br>`xbar-plugins-main/Network/qBtStatus.1s.sh`<br>`xbar-plugins-main/Network/sbcdash-client.1h.py`<br>`xbar-plugins-main/Network/sent-received.1s.sh`<br>`xbar-plugins-main/Network/simple-latency.11s.sh`<br>`xbar-plugins-main/Network/ssh-status.10min.sh`<br>`xbar-plugins-main/Network/ssh-tunnel.1s.sh`<br>`xbar-plugins-main/Network/ssh.sh`<br>`xbar-plugins-main/Network/strongswan-toggle.1m.sh`<br>`xbar-plugins-main/Network/vnc_short.1d.sh`<br>`xbar-plugins-main/Network/vpn-check.3s.sh`<br>`xbar-plugins-main/Network/vpn-country-flag.js`<br>`xbar-plugins-main/Network/vpn_advanced.sh`<br>`xbar-plugins-main/Network/w06_transfer.10s.rb`<br>`xbar-plugins-main/Network/wakeonlan.sh`<br>`xbar-plugins-main/Network/website-status.sh`<br>`xbar-plugins-main/Network/wireguard.sh`<br>`xbar-plugins-main/Network/zerotier-status.1s.py` |
| Politics | 4 | `xbar-plugins-main/Politics/PredictIt.sh`<br>`xbar-plugins-main/Politics/congress.1h.R`<br>`xbar-plugins-main/Politics/five-thirty-eight.15m.rb`<br>`xbar-plugins-main/Politics/parliament.uk-count.5m.py` |
| Science | 6 | `swiftbar-scripts/Science/iss-overhead-check.60m.py`<br>`xbar-plugins-main/Science/apod.1h.py`<br>`xbar-plugins-main/Science/fah-score.1m.py`<br>`xbar-plugins-main/Science/open-access-pdf-search.1h.py`<br>`xbar-plugins-main/Science/people-in-space.6h.js`<br>`xbar-plugins-main/Science/pubmed.py` |
| Sports | 11 | `swiftbar-scripts/Sports/live_tennis.1m.py`<br>`xbar-plugins-main/Sports/F1.1s.py`<br>`xbar-plugins-main/Sports/bundesliga.1h.py`<br>`xbar-plugins-main/Sports/cricket_bar.1m.php`<br>`xbar-plugins-main/Sports/crossfit-regionals.1d.sh`<br>`xbar-plugins-main/Sports/fcbarcelona-dk.1h.py`<br>`xbar-plugins-main/Sports/live_cricket.2m.py`<br>`xbar-plugins-main/Sports/live_nba.1m.py`<br>`xbar-plugins-main/Sports/live_tennis.15m.py`<br>`xbar-plugins-main/Sports/worldcup.1m.php`<br>`xbar-plugins-main/Sports/your-team-soccer-matches.10m.js` |
| System | 33 | `swiftbar-scripts/System/Battery/battery-status.20s.py`<br>`swiftbar-scripts/System/Day-Night Color Profile Selector.15s.sh`<br>`swiftbar-scripts/System/adobe-flash-update-check.60m.py`<br>`xbar-plugins-main/System/Day-Night-Color-Profile-Selector.15s.sh`<br>`xbar-plugins-main/System/ad-pass-expiry.sh`<br>`xbar-plugins-main/System/adminCheck.1m.sh`<br>`xbar-plugins-main/System/app_use_cpu.1m.sh`<br>`xbar-plugins-main/System/arp-spoof-detector.sh`<br>`xbar-plugins-main/System/copy-to-clipboard.sh`<br>`xbar-plugins-main/System/cpu-high-usage.5s.py`<br>`xbar-plugins-main/System/cpu-load.5s.sh`<br>`xbar-plugins-main/System/cpu-usage-kill.5s.sh`<br>`xbar-plugins-main/System/deleteVSCodeTemp.sh`<br>`xbar-plugins-main/System/disk-read-write.1s.sh`<br>`xbar-plugins-main/System/firewall.10m.sh`<br>`xbar-plugins-main/System/infinit-drive.10s.py`<br>`xbar-plugins-main/System/keyboard-symbol.py`<br>`xbar-plugins-main/System/killdock.1d.sh`<br>`xbar-plugins-main/System/load_temp_fan.10s.sh`<br>`xbar-plugins-main/System/macosnightshift.1h.sh`<br>`xbar-plugins-main/System/mas.1d.sh`<br>`xbar-plugins-main/System/memory_pressure.20s.py`<br>`xbar-plugins-main/System/mysql-status.1m.sh`<br>`xbar-plugins-main/System/postgresql-status.1m.sh`<br>`xbar-plugins-main/System/real-cpu-usage-chart.10s.sh`<br>`xbar-plugins-main/System/redis-memcached.10s.sh`<br>`xbar-plugins-main/System/swap-usage.1m.sh`<br>`xbar-plugins-main/System/systeminfo.1s.sh`<br>`xbar-plugins-main/System/top5-memory-consuming-processes.sh`<br>`xbar-plugins-main/System/uptime.1m.sh`<br>`xbar-plugins-main/System/uptime.5m.sh`<br>`xbar-plugins-main/System/virtualbox-vms.5s.sh`<br>`xbar-plugins-main/System/webpack-status.1s.sh` |
| Time | 36 | `xbar-plugins-main/Time/CalendarLite.1m.sh`<br>`xbar-plugins-main/Time/DayAndNightClock.sh`<br>`xbar-plugins-main/Time/ProcessBarOfYear.1d.sh`<br>`xbar-plugins-main/Time/WorldTimeGrid.10s.py`<br>`xbar-plugins-main/Time/age-clock.py`<br>`xbar-plugins-main/Time/age-ticker.1s.py`<br>`xbar-plugins-main/Time/aideadlines.15m.py`<br>`xbar-plugins-main/Time/beats.1s.lisp`<br>`xbar-plugins-main/Time/cal.1d.sh`<br>`xbar-plugins-main/Time/countdown.1s.py`<br>`xbar-plugins-main/Time/countdown_timer.1s.rb`<br>`xbar-plugins-main/Time/ddate.30m.js`<br>`xbar-plugins-main/Time/epoch.60s.sh`<br>`xbar-plugins-main/Time/fuzzyclock.1s.py`<br>`xbar-plugins-main/Time/itstimeto.15m.py`<br>`xbar-plugins-main/Time/lapse.30m.sh`<br>`xbar-plugins-main/Time/persiandate.1m.sh`<br>`xbar-plugins-main/Time/prayer-time.1m.py`<br>`xbar-plugins-main/Time/productivitycountdowns.1h.sh`<br>`xbar-plugins-main/Time/progress-procrastination.15s.sh`<br>`xbar-plugins-main/Time/progress.1h.sh`<br>`xbar-plugins-main/Time/rescuetime-activities.3m.py`<br>`xbar-plugins-main/Time/solar-time.1s.py`<br>`xbar-plugins-main/Time/spent_time.1s.py`<br>`xbar-plugins-main/Time/stopwatch.1s.sh`<br>`xbar-plugins-main/Time/sunrise.4h.swift`<br>`xbar-plugins-main/Time/timetable.1m.py`<br>`xbar-plugins-main/Time/timezone-display.30s.py`<br>`xbar-plugins-main/Time/timezone.5s.sh`<br>`xbar-plugins-main/Time/timezonesplus.30s.sh`<br>`xbar-plugins-main/Time/toggl.10m.sh`<br>`xbar-plugins-main/Time/unixtime.5s.sh`<br>`xbar-plugins-main/Time/waketime.1m.sh`<br>`xbar-plugins-main/Time/watson.1m.sh`<br>`xbar-plugins-main/Time/weeknumber.1m.sh`<br>`xbar-plugins-main/Time/worldclock.1s.sh` |
| Tools | 20 | `xbar-plugins-main/Tools/BitBar/bitbar-plugin-installer.1d.php`<br>`xbar-plugins-main/Tools/PagerDuty/pagerDutyIncidents.30s.js`<br>`xbar-plugins-main/Tools/PagerDuty/pagerduty_incidents.1m.sh`<br>`xbar-plugins-main/Tools/Slack/slack-status.sh`<br>`xbar-plugins-main/Tools/Slack/slack-unread.1s.py`<br>`xbar-plugins-main/Tools/aggregator.5m.sh`<br>`xbar-plugins-main/Tools/bitbarDockerContainers.1m.py`<br>`xbar-plugins-main/Tools/chunkwm_skhd.1s.sh`<br>`xbar-plugins-main/Tools/desktop_cleaner.rb`<br>`xbar-plugins-main/Tools/octoprint.1m.sh`<br>`xbar-plugins-main/Tools/pass.sh`<br>`xbar-plugins-main/Tools/prusa_link.30s.rb`<br>`xbar-plugins-main/Tools/rsyncbackup.js`<br>`xbar-plugins-main/Tools/screen.2m.sh`<br>`xbar-plugins-main/Tools/statuspage.1m.rb`<br>`xbar-plugins-main/Tools/whos-home-unifi.1m.py`<br>`xbar-plugins-main/Tools/wol/wol-nas.10s.sh`<br>`xbar-plugins-main/Tools/yabai-viewer.1s.py`<br>`xbar-plugins-main/Tools/yabai.365d.sh`<br>`xbar-plugins-main/Tools/yabai_skhd.1s.sh` |
| Travel | 5 | `xbar-plugins-main/Travel/airspace.5m.py`<br>`xbar-plugins-main/Travel/gwr-wifi-status.1m.py`<br>`xbar-plugins-main/Travel/renaultze.10m.py`<br>`xbar-plugins-main/Travel/travel-time.5m.php`<br>`xbar-plugins-main/Travel/uk_next_train.5m.py` |
| Weather | 19 | `xbar-plugins-main/Weather/FlagoftheCharles.15m.rb`<br>`xbar-plugins-main/Weather/Foobot.10m.rb`<br>`xbar-plugins-main/Weather/GeoIPWeather.15m.rb`<br>`xbar-plugins-main/Weather/KRAL.metar.5m.php`<br>`xbar-plugins-main/Weather/aqi.15m.sh`<br>`xbar-plugins-main/Weather/emojiWeather.30m.js`<br>`xbar-plugins-main/Weather/homeassistant.py`<br>`xbar-plugins-main/Weather/metar.5m.rb`<br>`xbar-plugins-main/Weather/netatmo.5m.go`<br>`xbar-plugins-main/Weather/pirate_weather.15.py`<br>`xbar-plugins-main/Weather/sunrise-sunset/sun.1m.py`<br>`xbar-plugins-main/Weather/sunrise-sunset/test_sun.py`<br>`xbar-plugins-main/Weather/typerlc-weather.15m.sh`<br>`xbar-plugins-main/Weather/weather-alerts.1min.ts`<br>`xbar-plugins-main/Weather/weather.15m.py`<br>`xbar-plugins-main/Weather/weather.15m.sh`<br>`xbar-plugins-main/Weather/weather.1h.py`<br>`xbar-plugins-main/Weather/wttr-in.15m.sh`<br>`xbar-plugins-main/Weather/yahoo-weather.5m.py` |
| Web | 46 | `swiftbar-scripts/Web/HackerNews/hacker_news.1m.rb`<br>`swiftbar-scripts/Web/HackerNews/hn_front.120m.py`<br>`swiftbar-scripts/Web/Instagram/igs.10m.py`<br>`swiftbar-scripts/Web/Instagram/social_media_stats.1h.py`<br>`swiftbar-scripts/Web/ProductHunt/producthunt-posts-votes.1h.js`<br>`swiftbar-scripts/Web/ProductHunt/producthunt-tech-hunts.1d.py`<br>`xbar-plugins-main/Web/Reddit/reddit.1m.py`<br>`xbar-plugins-main/Web/Reddit/subreddit_links.rb`<br>`xbar-plugins-main/Web/Twitch/play-with-livestreamer.5m.js`<br>`xbar-plugins-main/Web/XKCD/new-xkcd.5m.js`<br>`xbar-plugins-main/Web/XKCD/xkcd.1h.sh`<br>`xbar-plugins-main/Web/YouTube/YouTubeTicker.1m.js`<br>`xbar-plugins-main/Web/YouTube/subgap.1s.py`<br>`xbar-plugins-main/Web/beeminder.10m.py`<br>`xbar-plugins-main/Web/beeminder_one_goal.1m.py`<br>`xbar-plugins-main/Web/bilibili.py`<br>`xbar-plugins-main/Web/bitbar-uptime_robot.py`<br>`xbar-plugins-main/Web/commitstrip.1h.sh`<br>`xbar-plugins-main/Web/cornify.1m.sh`<br>`xbar-plugins-main/Web/disqus_comments.rb`<br>`xbar-plugins-main/Web/edd.15m.py`<br>`xbar-plugins-main/Web/faith_in_humanity_score.6h.py`<br>`xbar-plugins-main/Web/fb-dns/001-fb_dns.5s.sh`<br>`xbar-plugins-main/Web/feedly.rb`<br>`xbar-plugins-main/Web/freshdesk.3m.rb`<br>`xbar-plugins-main/Web/git-repo-stars.1h.js`<br>`xbar-plugins-main/Web/hackernews.10m.py`<br>`xbar-plugins-main/Web/hololive.5m.rb`<br>`xbar-plugins-main/Web/isItUp.5s.js`<br>`xbar-plugins-main/Web/leetcode_reminder.5m.py`<br>`xbar-plugins-main/Web/mailchimp.10m.rb`<br>`xbar-plugins-main/Web/next_train.1m.sh`<br>`xbar-plugins-main/Web/nightscout.30s.js`<br>`xbar-plugins-main/Web/openui5ver.1h.sh`<br>`xbar-plugins-main/Web/plausible-stats.1m.js`<br>`xbar-plugins-main/Web/putio.5m.py`<br>`xbar-plugins-main/Web/reputationizer.5m.sh`<br>`xbar-plugins-main/Web/service-status.5s.js`<br>`xbar-plugins-main/Web/todays_tweets.30m.py`<br>`xbar-plugins-main/Web/twitter.1m.py`<br>`xbar-plugins-main/Web/waniKaniStats.5m.rb`<br>`xbar-plugins-main/Web/wanikani.15m.py`<br>`xbar-plugins-main/Web/weibo.1h.py`<br>`xbar-plugins-main/Web/whirlpool-watched.1m.rb`<br>`xbar-plugins-main/Web/wikipedia_on_this_day.12h.rb`<br>`xbar-plugins-main/Web/zendesk.2m.rb` |

Total: 540 plugins in 24 categories.

### 2.3 Runs unchanged on macOS

Features complete: every surface the source uses is implemented, so the macOS build runs it as SwiftBar would. Plugins listed here may still need Apple APIs, which the macOS build has.

| category | count | plugins |
|---|---:|---|
| (root) | 1 | `xbar-plugins-main/.test.py` |
| AI | 2 | `xbar-plugins-main/AI/001-openrouter-credits-tracker.10m.sh`<br>`xbar-plugins-main/AI/codex-reset.10m.sh` |
| AWS | 10 | `xbar-plugins-main/AWS/asg-status.5m.sh`<br>`xbar-plugins-main/AWS/awsmonthcost.1h.sh`<br>`xbar-plugins-main/AWS/cloudformation-status.30s.py`<br>`xbar-plugins-main/AWS/cloudwatch-alarms.30s.py`<br>`xbar-plugins-main/AWS/ec2-start-stop.1h.sh`<br>`xbar-plugins-main/AWS/ecs-cluster.10m.sh`<br>`xbar-plugins-main/AWS/elb.30s.sh`<br>`xbar-plugins-main/AWS/pipeline-status.1m.py`<br>`xbar-plugins-main/AWS/profile-changer.1s.sh`<br>`xbar-plugins-main/AWS/sqs-status.1m.sh` |
| Cloud | 2 | `xbar-plugins-main/Cloud/GCP/gcp-project-switcher.1d.sh`<br>`xbar-plugins-main/Cloud/scaleway.sh` |
| Cryptocurrency | 88 | `swiftbar-scripts/Cryptocurrency/Bitcoin/Bitcurex.10s.sh`<br>`swiftbar-scripts/Cryptocurrency/cryptocurrency-rates-uk.10m.py`<br>`xbar-plugins-main/Cryptocurrency/99-crypto.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitcoin.de/last.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_all.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_btcusd.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitoex.com/bitoex-buy-and-sell.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitstamp.net/last.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/bitx.co/buy-and-sell.1m.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/blocktime.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/btc.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/accounts.1h.rb`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/balance.1h.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/buy-and-sell.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/buy.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/sell.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/spot-buy-and-sell.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/spotrate.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinone.co.kr/coinone.15s.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/huobi.com/huobiprice.1s.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/mayer-multiple.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/mempool.sh`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/tr-markets.1m.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/winkdex.com/winkdex.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Blackcoin/blk-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Blackcoin/blk-usd.py`<br>`xbar-plugins-main/Cryptocurrency/CoinbaseBuy.1m.rkt`<br>`xbar-plugins-main/Cryptocurrency/CoinbasePrices.sh`<br>`xbar-plugins-main/Cryptocurrency/CryptoPrices.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Dash/dash-coincap-binance.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Dash/dash-coincap-poloniex.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Dogecoin/doge-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Dogecoin/doge-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth-usd.1s.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth_all_in_one.5s.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth_basefee.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/eth_wallet_balances.1m.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethbtc.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ether-eur-kraken.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethgas.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethminer.5s.py`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/ethusd.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Ethereum/gasnow.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/FlyingTulip/flyingtulip.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Helium/helium-hotspot-rewards.15m.js`<br>`xbar-plugins-main/Cryptocurrency/Lisk/lsk-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Lisk/lsk-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Lisk/lskbtc.sh`<br>`xbar-plugins-main/Cryptocurrency/Litecoin/ltc-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Litecoin/ltc-usd.1s.py`<br>`xbar-plugins-main/Cryptocurrency/Litecoin/ltc.5m.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-btc-bitfinex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-btc-kraken.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-btc-poloniex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-cny-bter.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-usd-bitfinex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-usd-kraken.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Monero/monero-usd-poloniex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/Polygon/polygon_gas_widget.10m.rb`<br>`xbar-plugins-main/Cryptocurrency/Ripple/xrp-gbp.py`<br>`xbar-plugins-main/Cryptocurrency/Ripple/xrp-usd.py`<br>`xbar-plugins-main/Cryptocurrency/Ripple/xrpusd.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/Solana/Solana_Price_Ticker.30s.py`<br>`xbar-plugins-main/Cryptocurrency/Vertcoin/vtc-btc-bittrex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/binance-ticker.6s.py`<br>`xbar-plugins-main/Cryptocurrency/bitso-btc-eth-xrp.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/bitso-prices.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/btcmarkets.10s.sh`<br>`xbar-plugins-main/Cryptocurrency/c20.py`<br>`xbar-plugins-main/Cryptocurrency/cardano.10s.py`<br>`xbar-plugins-main/Cryptocurrency/coin-alert.5s.sh`<br>`xbar-plugins-main/Cryptocurrency/coincap.1m.py`<br>`xbar-plugins-main/Cryptocurrency/coincaplite.1m.py`<br>`xbar-plugins-main/Cryptocurrency/coinmarketcap.30m.py`<br>`xbar-plugins-main/Cryptocurrency/cryptocompare-portfolio.1m.rb`<br>`xbar-plugins-main/Cryptocurrency/decred-btc-poloniex.30s.sh`<br>`xbar-plugins-main/Cryptocurrency/garlicoin.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/guild.1m.py`<br>`xbar-plugins-main/Cryptocurrency/mempool.space`<br>`xbar-plugins-main/Cryptocurrency/miner_stat_fetch.1m.py`<br>`xbar-plugins-main/Cryptocurrency/multichain_gas_widget.5s.rb`<br>`xbar-plugins-main/Cryptocurrency/nomics_bitbar.py`<br>`xbar-plugins-main/Cryptocurrency/okx_ticker.10s.py`<br>`xbar-plugins-main/Cryptocurrency/slushpool.5m.js` |
| Dev | 147 | `swiftbar-scripts/Dev/AlexaRank/alexa_rank.1h.py`<br>`swiftbar-scripts/Dev/Emacs/emacs-package-updates.1d.sh`<br>`swiftbar-scripts/Dev/Gitlab/gitlab_merge_requests.js`<br>`swiftbar-scripts/Dev/Homebrew/brew-updates.1h.sh`<br>`swiftbar-scripts/Dev/Homebrew/homebrewcask.1d.sh`<br>`swiftbar-scripts/Dev/Pastebin/pastebin.1m.sh`<br>`xbar-plugins-main/Dev/Acquia/.acquia-includes.php`<br>`xbar-plugins-main/Dev/Acquia/001-acquia-list-apps.1h.php`<br>`xbar-plugins-main/Dev/Acquia/001-acquia-list-ides.1h.php`<br>`xbar-plugins-main/Dev/AzureDevOps/build-status.1m.js`<br>`xbar-plugins-main/Dev/Buildkite/buildkite.1m.sh`<br>`xbar-plugins-main/Dev/ClaudeUsage/claude_usage.15s.py`<br>`xbar-plugins-main/Dev/Codeship/codeship-single.30s.py`<br>`xbar-plugins-main/Dev/Codeship/codeship.1m.js`<br>`xbar-plugins-main/Dev/Codeship/codeship.1m.py`<br>`xbar-plugins-main/Dev/Codex/codex-usage.1m.py`<br>`xbar-plugins-main/Dev/Docker/docker-disk.1m.sh`<br>`xbar-plugins-main/Dev/Docker/docker-stats.10s.sh`<br>`xbar-plugins-main/Dev/Docker/docker-status.1m.sh`<br>`xbar-plugins-main/Dev/Docker/docker-sync-status.1m.sh`<br>`xbar-plugins-main/Dev/Docker/numContainers.5s.sh`<br>`xbar-plugins-main/Dev/Git/DevStatus.10m.sh`<br>`xbar-plugins-main/Dev/Git/daily-standup.sh`<br>`xbar-plugins-main/Dev/Git/get_pull_requests_bitbar.1h.rb`<br>`xbar-plugins-main/Dev/Git/git-persona-bar.5s.sh`<br>`xbar-plugins-main/Dev/Git/gitfinderinfo.1s.sh`<br>`xbar-plugins-main/Dev/GitHub/gh.5m.js`<br>`xbar-plugins-main/Dev/GitHub/github-ci.1m.php`<br>`xbar-plugins-main/Dev/GitHub/github-contribution.10m.rb`<br>`xbar-plugins-main/Dev/GitHub/github-pr-buddy.30m.py`<br>`xbar-plugins-main/Dev/GitHub/github-pr-list.10m.ts`<br>`xbar-plugins-main/Dev/GitHub/github-release-buddy.30m.py`<br>`xbar-plugins-main/Dev/GitHub/github-review-requests-TS-5m.ts`<br>`xbar-plugins-main/Dev/GitHub/github-review-requests.5m.py`<br>`xbar-plugins-main/Dev/GitHub/github-trending.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/github_status.10m.py`<br>`xbar-plugins-main/Dev/GitHub/github_watch.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/github_work_list.1m.mjs`<br>`xbar-plugins-main/Dev/GitHub/merge-freeze.5m.rb`<br>`xbar-plugins-main/Dev/GitHub/notifications.30s.py`<br>`xbar-plugins-main/Dev/GitHub/prnotii.5m.js`<br>`xbar-plugins-main/Dev/GitHub/pull-requests.5m.js`<br>`xbar-plugins-main/Dev/GitHub/repo-issues.5m.js`<br>`xbar-plugins-main/Dev/GitHub/swift-trending.15m.swift`<br>`xbar-plugins-main/Dev/Gitlab/gitlab-ci-status.5s.sh`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_ci.1m.py`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_glance.15m.py`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_merge_requests.1m.js`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_pipeline_rag.30s.rb`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_projects.js`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_status.10m.sh`<br>`xbar-plugins-main/Dev/Homebrew/brew-services.10m.rb`<br>`xbar-plugins-main/Dev/Homebrew/brew-updates.1h.rb`<br>`xbar-plugins-main/Dev/Hosting/DigitalOcean/digitalocean.1h.js`<br>`xbar-plugins-main/Dev/Hosting/Heroku/heroku.1m.rb`<br>`xbar-plugins-main/Dev/Hosting/Heroku/herokuappserrors.1h.rb`<br>`xbar-plugins-main/Dev/Hosting/Heroku/listapps.5m.sh`<br>`xbar-plugins-main/Dev/Hosting/Linode/Linode.5m.php`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-agent-status.5m.sh`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-all-jobs.status.1m.py`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-latest-build-status.1m.rb`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-multiple-projects-status.1m.sh`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-status.1m.sh`<br>`xbar-plugins-main/Dev/Jira/jira-issues.10m.py`<br>`xbar-plugins-main/Dev/Jira/jira.1m.sh`<br>`xbar-plugins-main/Dev/Kaiten/kaiten-dashboard.5m.sh`<br>`xbar-plugins-main/Dev/Kubernetes/k-get-pods.30s.sh`<br>`xbar-plugins-main/Dev/Kubernetes/kubecontext.1s.py`<br>`xbar-plugins-main/Dev/Kubernetes/kubeswitcher.1m.sh`<br>`xbar-plugins-main/Dev/Kubernetes/minikube.5s.sh`<br>`xbar-plugins-main/Dev/Mise/mise-updates.1h.rb`<br>`xbar-plugins-main/Dev/Nagios/nagios.30s.sh`<br>`xbar-plugins-main/Dev/Nagios/thruk.py`<br>`xbar-plugins-main/Dev/Netlify/netlify-vimgym.1m.sh`<br>`xbar-plugins-main/Dev/NugetDownloadCount.5h.py`<br>`xbar-plugins-main/Dev/PID/pidkiller.sh`<br>`xbar-plugins-main/Dev/Pastebin/pastebin.3m.sh`<br>`xbar-plugins-main/Dev/PhpStormXdebugStatus.3s.sh`<br>`xbar-plugins-main/Dev/Shell/aka.1h.sh`<br>`xbar-plugins-main/Dev/Shell/run-fastlane.rb`<br>`xbar-plugins-main/Dev/SshMenu.sh`<br>`xbar-plugins-main/Dev/Tutorial/alternate_options.sh`<br>`xbar-plugins-main/Dev/Tutorial/ansi.sh`<br>`xbar-plugins-main/Dev/Tutorial/config.sh`<br>`xbar-plugins-main/Dev/Tutorial/cycle_text_and_detail.sh`<br>`xbar-plugins-main/Dev/Tutorial/emoji.sh`<br>`xbar-plugins-main/Dev/Tutorial/images.sh`<br>`xbar-plugins-main/Dev/Tutorial/refresh.sh`<br>`xbar-plugins-main/Dev/Tutorial/submenus.sh`<br>`xbar-plugins-main/Dev/Vagrant/vagrant.2m.pl`<br>`xbar-plugins-main/Dev/Vagrant/vagrant.30s.pl`<br>`xbar-plugins-main/Dev/Wakatime/wakatime.1m.js`<br>`xbar-plugins-main/Dev/appcenter-status.1m.rb`<br>`xbar-plugins-main/Dev/average_app_store_review_times.1h.rb`<br>`xbar-plugins-main/Dev/backlog-show-my-task.1m.rb`<br>`xbar-plugins-main/Dev/bamboo_build_status.1m.sh`<br>`xbar-plugins-main/Dev/buildbot9_status.py`<br>`xbar-plugins-main/Dev/checkRedisMemory.sh`<br>`xbar-plugins-main/Dev/checkman.10s.rb`<br>`xbar-plugins-main/Dev/circleci-check.5m.py`<br>`xbar-plugins-main/Dev/claude-pro-usage.1m.sh`<br>`xbar-plugins-main/Dev/claude-usage.1m.py`<br>`xbar-plugins-main/Dev/claude-usage.5m.sh`<br>`xbar-plugins-main/Dev/claude_code.5m.sh`<br>`xbar-plugins-main/Dev/clawdbar.5m.sh`<br>`xbar-plugins-main/Dev/cloudflare.1m.js`<br>`xbar-plugins-main/Dev/clubhouse.rb`<br>`xbar-plugins-main/Dev/colima-status.2s.sh`<br>`xbar-plugins-main/Dev/colima.10s.sh`<br>`xbar-plugins-main/Dev/drone-status.1m.sh`<br>`xbar-plugins-main/Dev/emacs-package-updates.1h.sh`<br>`xbar-plugins-main/Dev/gerrit_incoming_crs.5m.py`<br>`xbar-plugins-main/Dev/getopenPRs.10m.sh`<br>`xbar-plugins-main/Dev/git_python.5m.py`<br>`xbar-plugins-main/Dev/gogs-issues.5m.js`<br>`xbar-plugins-main/Dev/gosquared-now.30s.py`<br>`xbar-plugins-main/Dev/gulpLauncher.1h.js`<br>`xbar-plugins-main/Dev/icinga2-status.py`<br>`xbar-plugins-main/Dev/icinga2.24m.py`<br>`xbar-plugins-main/Dev/ips.30s.sh`<br>`xbar-plugins-main/Dev/jira-my-tasks.10m.sh`<br>`xbar-plugins-main/Dev/lightsalmon.12h.sh`<br>`xbar-plugins-main/Dev/mac-mux.sh`<br>`xbar-plugins-main/Dev/machinebox.1m.sh`<br>`xbar-plugins-main/Dev/meta_package_manager.7h.py`<br>`xbar-plugins-main/Dev/noti.1m.py`<br>`xbar-plugins-main/Dev/ntl-site-status.1m.js`<br>`xbar-plugins-main/Dev/openai.30m.sh`<br>`xbar-plugins-main/Dev/pantheon-list-sites.1h.php`<br>`xbar-plugins-main/Dev/podman.5s.sh`<br>`xbar-plugins-main/Dev/poe_balance.30m.sh`<br>`xbar-plugins-main/Dev/process-monitoring.1s.sh`<br>`xbar-plugins-main/Dev/project-list.5m.js`<br>`xbar-plugins-main/Dev/rabbitmq-status.1m.php`<br>`xbar-plugins-main/Dev/redmine-show-my-task.1m.rb`<br>`xbar-plugins-main/Dev/rescuetime.1h.py`<br>`xbar-plugins-main/Dev/sentry.5m.js`<br>`xbar-plugins-main/Dev/servicemonitor.1m.py`<br>`xbar-plugins-main/Dev/tail.5s.sh`<br>`xbar-plugins-main/Dev/totp.20s.sh`<br>`xbar-plugins-main/Dev/travis-check.2m.py`<br>`xbar-plugins-main/Dev/uptimekuma.30s.py`<br>`xbar-plugins-main/Dev/utimerobot.30s.py`<br>`xbar-plugins-main/Dev/vigil-check.5m.js`<br>`xbar-plugins-main/Dev/virtualbox-running_vms.30s.rb`<br>`xbar-plugins-main/Dev/vso-pull-requests.1m.js`<br>`xbar-plugins-main/Dev/xcode-version.1h.sh` |
| E-Commerce | 2 | `xbar-plugins-main/E-Commerce/Shopibar.15m.js`<br>`xbar-plugins-main/E-Commerce/nvidia.3m.py` |
| Email | 9 | `xbar-plugins-main/Email/gmail-checker-improved.1m.pl`<br>`xbar-plugins-main/Email/gmail-checker.sh`<br>`xbar-plugins-main/Email/imap.1m.rb`<br>`xbar-plugins-main/Email/mu-email-checker.sh`<br>`xbar-plugins-main/Email/notmuch-mail-count.30s.rb`<br>`xbar-plugins-main/Email/offlineimap-notification.1s.py`<br>`xbar-plugins-main/Email/simple-gmail-checker.sh`<br>`xbar-plugins-main/Email/simple-mail-checker.1m.py`<br>`xbar-plugins-main/Email/unread.1m.sh` |
| Environment | 8 | `xbar-plugins-main/Environment/CO2-Signal.10m.py`<br>`xbar-plugins-main/Environment/conda-envs.15m.py`<br>`xbar-plugins-main/Environment/corona.1h.sh`<br>`xbar-plugins-main/Environment/covid-19_stats.15m.sh`<br>`xbar-plugins-main/Environment/covid-19_today.15m.sh`<br>`xbar-plugins-main/Environment/electricitymaps.5m.py`<br>`xbar-plugins-main/Environment/quake.1m.sh`<br>`xbar-plugins-main/Environment/solaredge.5m.py` |
| Finance | 22 | `swiftbar-scripts/Finance/currency-rates.1h.py`<br>`swiftbar-scripts/Finance/currency-tracker.1h.py`<br>`xbar-plugins-main/Finance/001-options.1h.go`<br>`xbar-plugins-main/Finance/awin-sales.60s.py`<br>`xbar-plugins-main/Finance/dolar_blue.5m.py`<br>`xbar-plugins-main/Finance/exchange-rates.5m.sh`<br>`xbar-plugins-main/Finance/fxmacrodata.15m.py`<br>`xbar-plugins-main/Finance/ginmon.1d.sh`<br>`xbar-plugins-main/Finance/hours.1m.py`<br>`xbar-plugins-main/Finance/mintable.1h.zsh`<br>`xbar-plugins-main/Finance/moex.1m.rb`<br>`xbar-plugins-main/Finance/precious-metals.1h.php`<br>`xbar-plugins-main/Finance/rbc.10m.sh`<br>`xbar-plugins-main/Finance/robinhood.1m.py`<br>`xbar-plugins-main/Finance/robinhood2.1m.py`<br>`xbar-plugins-main/Finance/shiller-pe.4h.sh`<br>`xbar-plugins-main/Finance/stock-holder.5m.py`<br>`xbar-plugins-main/Finance/stock-ticker.30s.py`<br>`xbar-plugins-main/Finance/stock.5s.sh`<br>`xbar-plugins-main/Finance/teller-track-spending.1h.sh`<br>`xbar-plugins-main/Finance/transferwise-currency-tracker.1m.py`<br>`xbar-plugins-main/Finance/yahoo_stock_ticker.10m.py` |
| Games | 7 | `xbar-plugins-main/Games/baj.2m.sh`<br>`xbar-plugins-main/Games/bgo.2m.sh`<br>`xbar-plugins-main/Games/jackpot.6h.py`<br>`xbar-plugins-main/Games/minecraftplayers.1m.py`<br>`xbar-plugins-main/Games/riggedCoinFlip.1h.sh`<br>`xbar-plugins-main/Games/steam-dashboard.1m.sh`<br>`xbar-plugins-main/Games/wordle.py` |
| Google | 1 | `xbar-plugins-main/Google/gcloud-start-stop.10m.sh` |
| IoT | 5 | `xbar-plugins-main/IoT/BMWcharge.15m.py`<br>`xbar-plugins-main/IoT/evcc.10s.rb`<br>`xbar-plugins-main/IoT/homebridge.10s.py`<br>`xbar-plugins-main/IoT/tesla-battery.1m.sh`<br>`xbar-plugins-main/IoT/wled.1m.js` |
| Lifestyle | 61 | `swiftbar-scripts/Lifestyle/jawbone.10m.py`<br>`swiftbar-scripts/Lifestyle/life-percentage.12h.rb`<br>`xbar-plugins-main/Lifestyle/Dexcom_BG.1m.py`<br>`xbar-plugins-main/Lifestyle/SaveToLinkPack.1h.rb`<br>`xbar-plugins-main/Lifestyle/Things/thingsdoingnow.10s.sh`<br>`xbar-plugins-main/Lifestyle/Things/thingsinbox.6s.sh`<br>`xbar-plugins-main/Lifestyle/Things/thingstoday.6s.sh`<br>`xbar-plugins-main/Lifestyle/Todo/NotePlan3.15m.rb`<br>`xbar-plugins-main/Lifestyle/Todo/todo-md.30s.pl`<br>`xbar-plugins-main/Lifestyle/Todo/todo.15m.rb`<br>`xbar-plugins-main/Lifestyle/Todo/todo.30s.sh`<br>`xbar-plugins-main/Lifestyle/Todo/todoNotePlan.15m.rb`<br>`xbar-plugins-main/Lifestyle/Trello/trello_board.30s.py`<br>`xbar-plugins-main/Lifestyle/USCIS_CaseStatusUpdates.15m.sh`<br>`xbar-plugins-main/Lifestyle/ZoomsToday/open-zoom.sh`<br>`xbar-plugins-main/Lifestyle/ZoomsToday/zooms-today.1h.sh`<br>`xbar-plugins-main/Lifestyle/bear-calls.sh`<br>`xbar-plugins-main/Lifestyle/brewfather-batch-status.15m.js`<br>`xbar-plugins-main/Lifestyle/church-liturgical-calendar.1h.sh`<br>`xbar-plugins-main/Lifestyle/current_task.1m.rb`<br>`xbar-plugins-main/Lifestyle/dadjokes.5m.sh`<br>`xbar-plugins-main/Lifestyle/deathTimer.5m.py`<br>`xbar-plugins-main/Lifestyle/digital-zeitgebers.30m.py`<br>`xbar-plugins-main/Lifestyle/fortune.5m.sh`<br>`xbar-plugins-main/Lifestyle/githubzen.1m.py`<br>`xbar-plugins-main/Lifestyle/glucose-monitor.1m.py`<br>`xbar-plugins-main/Lifestyle/habitica.1h.js`<br>`xbar-plugins-main/Lifestyle/iss.1m.sh`<br>`xbar-plugins-main/Lifestyle/journal.sh`<br>`xbar-plugins-main/Lifestyle/librelinkup.1m.py`<br>`xbar-plugins-main/Lifestyle/memento_mori.py`<br>`xbar-plugins-main/Lifestyle/moon-phase.1h.js`<br>`xbar-plugins-main/Lifestyle/muezzin.5m.sh`<br>`xbar-plugins-main/Lifestyle/nightscout-graph.50s.sh`<br>`xbar-plugins-main/Lifestyle/nightscout.1m.sh`<br>`xbar-plugins-main/Lifestyle/nightscout_monitor.1m.py`<br>`xbar-plugins-main/Lifestyle/org-agenda.30m.rb`<br>`xbar-plugins-main/Lifestyle/qurandaily.1d.py`<br>`xbar-plugins-main/Lifestyle/random_quotes.5m.sh`<br>`xbar-plugins-main/Lifestyle/sleepingtime.1m.sh`<br>`xbar-plugins-main/Lifestyle/smile.12h.sh`<br>`xbar-plugins-main/Lifestyle/sureflap.15s.rb`<br>`xbar-plugins-main/Lifestyle/syncthing-conflicts.10m.py`<br>`xbar-plugins-main/Lifestyle/syncthing.10s.sh`<br>`xbar-plugins-main/Lifestyle/taskpaper.10s.py`<br>`xbar-plugins-main/Lifestyle/taskpaper_current_task.29s.py`<br>`xbar-plugins-main/Lifestyle/taskwarrior.4m.py`<br>`xbar-plugins-main/Lifestyle/tescomobileirl.1h.py`<br>`xbar-plugins-main/Lifestyle/text_on_menubar.1h.py`<br>`xbar-plugins-main/Lifestyle/time_on_earth.10m.rb`<br>`xbar-plugins-main/Lifestyle/todoist.1m.py`<br>`xbar-plugins-main/Lifestyle/track-correios-packages.1h.js`<br>`xbar-plugins-main/Lifestyle/transmission.4m.py`<br>`xbar-plugins-main/Lifestyle/unsplash-background.3h.sh`<br>`xbar-plugins-main/Lifestyle/votd.1d.rb`<br>`xbar-plugins-main/Lifestyle/wallpaperbing.1h.sh`<br>`xbar-plugins-main/Lifestyle/write-into-menubar-bitbar-plugin.1s.sh`<br>`xbar-plugins-main/Lifestyle/zoom-avs-status.1s.scpt`<br>`xbar-plugins-main/Lifestyle/zoom_mute.3s.sh`<br>`xbar-plugins-main/Lifestyle/zoom_onair.15s.py`<br>`xbar-plugins-main/Lifestyle/zoom_shortcuts.1d.sh` |
| Music | 23 | `xbar-plugins-main/Music/airconnect.1d.sh`<br>`xbar-plugins-main/Music/bbitunes.10s.sh`<br>`xbar-plugins-main/Music/check-lms.10s.pl`<br>`xbar-plugins-main/Music/cmus.10s.sh`<br>`xbar-plugins-main/Music/fip.1m.sh`<br>`xbar-plugins-main/Music/itunesRating.10s.sh`<br>`xbar-plugins-main/Music/ksing.1d.py`<br>`xbar-plugins-main/Music/lastfm.10s.rb`<br>`xbar-plugins-main/Music/mpd-control.20s.sh`<br>`xbar-plugins-main/Music/musicRating.10s.sh`<br>`xbar-plugins-main/Music/nowplaying.5s.sh`<br>`xbar-plugins-main/Music/pianobarctl.15s.sh`<br>`xbar-plugins-main/Music/plex-status-improved-30s.py`<br>`xbar-plugins-main/Music/plex-status.1m.sh`<br>`xbar-plugins-main/Music/quodlibet-control.1s.py`<br>`xbar-plugins-main/Music/songkick.1d.py`<br>`xbar-plugins-main/Music/sonosBar.py`<br>`xbar-plugins-main/Music/spotctl.10s.sh`<br>`xbar-plugins-main/Music/spotify-next.1d.sh`<br>`xbar-plugins-main/Music/spotify-pause.9999d.sh`<br>`xbar-plugins-main/Music/spotify.10s.sh`<br>`xbar-plugins-main/Music/swinsian.10s.sh`<br>`xbar-plugins-main/Music/vox.30s.sh` |
| Network | 76 | `swiftbar-scripts/Network/pi-hole.1m.py`<br>`xbar-plugins-main/Network/001-bandwidth_KBps_MBps.1s.sh`<br>`xbar-plugins-main/Network/NetStatus_ChineseUser.1s.sh`<br>`xbar-plugins-main/Network/SSH-Remotes.1d.sh`<br>`xbar-plugins-main/Network/TRIPPing.1h.sh`<br>`xbar-plugins-main/Network/aria2.3s.py`<br>`xbar-plugins-main/Network/aria2.sh`<br>`xbar-plugins-main/Network/bandwidth-test-min.2h.sh`<br>`xbar-plugins-main/Network/bandwidth-test.2h.sh`<br>`xbar-plugins-main/Network/bandwidth.1s.py`<br>`xbar-plugins-main/Network/bandwidth.1s.sh`<br>`xbar-plugins-main/Network/bandwidth_all.1s.sh`<br>`xbar-plugins-main/Network/bandwidth_primary.1s.sh`<br>`xbar-plugins-main/Network/bandwidth_total.2s.lua`<br>`xbar-plugins-main/Network/bitping.10s.sh`<br>`xbar-plugins-main/Network/bluetooth_connection.5s.sh`<br>`xbar-plugins-main/Network/checkhosts.1m.go`<br>`xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh`<br>`xbar-plugins-main/Network/dnsswitcher.1d.sh`<br>`xbar-plugins-main/Network/emoji-active-network-interface.sh`<br>`xbar-plugins-main/Network/external-ip-1.0.1h.sh`<br>`xbar-plugins-main/Network/external-ip.1h.sh`<br>`xbar-plugins-main/Network/globalprotect-vpn.10m.sh`<br>`xbar-plugins-main/Network/got-internet.2s.sh`<br>`xbar-plugins-main/Network/iCloud-Private-Relay-Status.6m.sh`<br>`xbar-plugins-main/Network/iTermSshMenu.sh`<br>`xbar-plugins-main/Network/internal-ip.1h.sh`<br>`xbar-plugins-main/Network/internet-status.2s.sh`<br>`xbar-plugins-main/Network/ip-flag.2m.rb`<br>`xbar-plugins-main/Network/isccond.5m.sh`<br>`xbar-plugins-main/Network/mrd-quick-connect.5s.js`<br>`xbar-plugins-main/Network/mullvad-vpn-status.5m.sh`<br>`xbar-plugins-main/Network/netinfo.60s.sh`<br>`xbar-plugins-main/Network/netstats.5s.sh`<br>`xbar-plugins-main/Network/network-latency.5s.py`<br>`xbar-plugins-main/Network/network-location.1h.sh`<br>`xbar-plugins-main/Network/network-toggler.sh`<br>`xbar-plugins-main/Network/nord-vpn-status.js`<br>`xbar-plugins-main/Network/openfortivpn.sh`<br>`xbar-plugins-main/Network/openvpn.5m.sh`<br>`xbar-plugins-main/Network/pi-hole.10m.py`<br>`xbar-plugins-main/Network/pia-vpn-status.5m.sh`<br>`xbar-plugins-main/Network/ping.10s.sh`<br>`xbar-plugins-main/Network/pivpn.1m.php`<br>`xbar-plugins-main/Network/protonvpn.15m.py`<br>`xbar-plugins-main/Network/proxy_status.5s.sh`<br>`xbar-plugins-main/Network/public-ip.1s.sh`<br>`xbar-plugins-main/Network/qBtStatus.1s.sh`<br>`xbar-plugins-main/Network/sbcdash-client.1h.py`<br>`xbar-plugins-main/Network/sent-received.1s.sh`<br>`xbar-plugins-main/Network/simple-latency.11s.sh`<br>`xbar-plugins-main/Network/ssh-status.10min.sh`<br>`xbar-plugins-main/Network/ssh-tunnel.1s.sh`<br>`xbar-plugins-main/Network/ssh.sh`<br>`xbar-plugins-main/Network/ssid_info.sh`<br>`xbar-plugins-main/Network/strongswan-toggle.1m.sh`<br>`xbar-plugins-main/Network/tor.2s.sh`<br>`xbar-plugins-main/Network/uRadMonitor2.30s.sh`<br>`xbar-plugins-main/Network/umbrella_status.15m.sh`<br>`xbar-plugins-main/Network/updatevpnbookpass.1d.sh`<br>`xbar-plugins-main/Network/viscosity-active-connection.1s.sh`<br>`xbar-plugins-main/Network/vnc_short.1d.sh`<br>`xbar-plugins-main/Network/vpn-check.3s.sh`<br>`xbar-plugins-main/Network/vpn-country-flag.js`<br>`xbar-plugins-main/Network/vpn-next.2s.sh`<br>`xbar-plugins-main/Network/vpn-openconnect-multi-profile.sh`<br>`xbar-plugins-main/Network/vpn_advanced.sh`<br>`xbar-plugins-main/Network/w06_transfer.10s.rb`<br>`xbar-plugins-main/Network/wakeonlan.sh`<br>`xbar-plugins-main/Network/website-status.sh`<br>`xbar-plugins-main/Network/wifi-toggle-by-lid.sh`<br>`xbar-plugins-main/Network/wifiname.sh`<br>`xbar-plugins-main/Network/wifisignal.sh`<br>`xbar-plugins-main/Network/wireguard.sh`<br>`xbar-plugins-main/Network/ya-dns-switcher.1m.sh`<br>`xbar-plugins-main/Network/zerotier-status.1s.py` |
| Politics | 4 | `xbar-plugins-main/Politics/PredictIt.sh`<br>`xbar-plugins-main/Politics/congress.1h.R`<br>`xbar-plugins-main/Politics/five-thirty-eight.15m.rb`<br>`xbar-plugins-main/Politics/parliament.uk-count.5m.py` |
| Science | 6 | `swiftbar-scripts/Science/iss-overhead-check.60m.py`<br>`xbar-plugins-main/Science/apod.1h.py`<br>`xbar-plugins-main/Science/fah-score.1m.py`<br>`xbar-plugins-main/Science/open-access-pdf-search.1h.py`<br>`xbar-plugins-main/Science/people-in-space.6h.js`<br>`xbar-plugins-main/Science/pubmed.py` |
| Sports | 11 | `swiftbar-scripts/Sports/live_tennis.1m.py`<br>`xbar-plugins-main/Sports/F1.1s.py`<br>`xbar-plugins-main/Sports/bundesliga.1h.py`<br>`xbar-plugins-main/Sports/cricket_bar.1m.php`<br>`xbar-plugins-main/Sports/crossfit-regionals.1d.sh`<br>`xbar-plugins-main/Sports/fcbarcelona-dk.1h.py`<br>`xbar-plugins-main/Sports/live_cricket.2m.py`<br>`xbar-plugins-main/Sports/live_nba.1m.py`<br>`xbar-plugins-main/Sports/live_tennis.15m.py`<br>`xbar-plugins-main/Sports/worldcup.1m.php`<br>`xbar-plugins-main/Sports/your-team-soccer-matches.10m.js` |
| System | 109 | `swiftbar-scripts/System/Battery/battery-status.20s.py`<br>`swiftbar-scripts/System/Battery/watt-meter.20s.py`<br>`swiftbar-scripts/System/Day-Night Color Profile Selector.15s.sh`<br>`swiftbar-scripts/System/active_gpu.1m.py`<br>`swiftbar-scripts/System/adobe-flash-update-check.60m.py`<br>`swiftbar-scripts/System/cpu-temperature.5s.sh`<br>`swiftbar-scripts/System/fan-speed.5s.sh`<br>`xbar-plugins-main/System/AirPodsPower.sh`<br>`xbar-plugins-main/System/Battery/battery-dot.1h.swift`<br>`xbar-plugins-main/System/Battery/battery_cycles.12h.sh`<br>`xbar-plugins-main/System/Battery/keyboard-system_profiler.1m.rb`<br>`xbar-plugins-main/System/Battery/keyboard.1m.sh`<br>`xbar-plugins-main/System/Battery/lowbatterymode.1h.sh`<br>`xbar-plugins-main/System/Battery/mAh.10s.sh`<br>`xbar-plugins-main/System/Battery/mouse.1m.sh`<br>`xbar-plugins-main/System/Battery/power_draw.2s.sh`<br>`xbar-plugins-main/System/Battery/trackpad-system_profiler.1m.rb`<br>`xbar-plugins-main/System/Battery/trackpad.1m.sh`<br>`xbar-plugins-main/System/ColorfulBatteryLevel.5s.sh`<br>`xbar-plugins-main/System/DarkModeToggle.sh`<br>`xbar-plugins-main/System/Day-Night-Color-Profile-Selector.15s.sh`<br>`xbar-plugins-main/System/DoNotDisturb.1s.py`<br>`xbar-plugins-main/System/HandoffToggle.1d.sh`<br>`xbar-plugins-main/System/MicToggle.1s.sh`<br>`xbar-plugins-main/System/Screenshotter.1d.sh`<br>`xbar-plugins-main/System/WhereAmI.48h.sh`<br>`xbar-plugins-main/System/Yubikey.30m.sh`<br>`xbar-plugins-main/System/ad-pass-expiry.sh`<br>`xbar-plugins-main/System/adminCheck.1m.sh`<br>`xbar-plugins-main/System/app_use_cpu.1m.sh`<br>`xbar-plugins-main/System/arp-spoof-detector.sh`<br>`xbar-plugins-main/System/battery_estimator.5s.sh`<br>`xbar-plugins-main/System/battery_health.2s.py`<br>`xbar-plugins-main/System/bluetooth_inspector.10m.rb`<br>`xbar-plugins-main/System/caffeinate.10h.sh`<br>`xbar-plugins-main/System/caffeinate.1h.sh`<br>`xbar-plugins-main/System/clipboard-base64-encoder.sh`<br>`xbar-plugins-main/System/clipboard-history.3s.sh`<br>`xbar-plugins-main/System/copy-ssh-keys.sh`<br>`xbar-plugins-main/System/copy-to-clipboard.sh`<br>`xbar-plugins-main/System/cpu-high-usage.5s.py`<br>`xbar-plugins-main/System/cpu-load.5s.sh`<br>`xbar-plugins-main/System/cpu-thermal-throttle.30s.sh`<br>`xbar-plugins-main/System/cpu-usage-kill.5s.sh`<br>`xbar-plugins-main/System/deleteVSCodeTemp.sh`<br>`xbar-plugins-main/System/disable-sleep/disable-sleep.10s.sh`<br>`xbar-plugins-main/System/disable-sleep/sudoers-setup.sh`<br>`xbar-plugins-main/System/disk-read-write.1s.sh`<br>`xbar-plugins-main/System/diskAvailable.sh`<br>`xbar-plugins-main/System/downloads.1h.sh`<br>`xbar-plugins-main/System/ejector.5s.sh`<br>`xbar-plugins-main/System/emacs.24h.sh`<br>`xbar-plugins-main/System/fan_speed.5s.js`<br>`xbar-plugins-main/System/firewall.10m.sh`<br>`xbar-plugins-main/System/firewall_status_indicator.10s.sh`<br>`xbar-plugins-main/System/getComputerInfo.sh`<br>`xbar-plugins-main/System/host-switcher.1d.sh`<br>`xbar-plugins-main/System/infinit-drive.10s.py`<br>`xbar-plugins-main/System/keyboard-symbol.py`<br>`xbar-plugins-main/System/killdock.1d.sh`<br>`xbar-plugins-main/System/lastpass.py`<br>`xbar-plugins-main/System/launch-agents.10s.sh`<br>`xbar-plugins-main/System/load_temp_fan.10s.sh`<br>`xbar-plugins-main/System/macos-proxy-switcher.1m.sh`<br>`xbar-plugins-main/System/macosnightshift.1h.sh`<br>`xbar-plugins-main/System/mas.1d.sh`<br>`xbar-plugins-main/System/mdf.1m.sh`<br>`xbar-plugins-main/System/memory_pressure.20s.py`<br>`xbar-plugins-main/System/memusage.5s.py`<br>`xbar-plugins-main/System/mfa-yubikey.1d.sh`<br>`xbar-plugins-main/System/microphone.sh`<br>`xbar-plugins-main/System/mtop.5s.sh`<br>`xbar-plugins-main/System/mysql-status.1m.sh`<br>`xbar-plugins-main/System/ntfs.1d.sh`<br>`xbar-plugins-main/System/pmset.5m.sh`<br>`xbar-plugins-main/System/postgresql-status.1m.sh`<br>`xbar-plugins-main/System/power-wattage-advanced.30m.sh`<br>`xbar-plugins-main/System/power_status.15s.sh`<br>`xbar-plugins-main/System/power_wattage.30s.sh`<br>`xbar-plugins-main/System/quickfolders.10m.sh`<br>`xbar-plugins-main/System/ram-load.5s.py`<br>`xbar-plugins-main/System/ram-usage.1m.sh`<br>`xbar-plugins-main/System/real-cpu-usage-chart.10s.sh`<br>`xbar-plugins-main/System/real-cpu-usage.10s.sh`<br>`xbar-plugins-main/System/rebootreminder.1h.sh`<br>`xbar-plugins-main/System/recent-apps.10s.py`<br>`xbar-plugins-main/System/redis-memcached.10s.sh`<br>`xbar-plugins-main/System/samplerate.sh`<br>`xbar-plugins-main/System/screenshot.1d.py`<br>`xbar-plugins-main/System/secure-totp.sh`<br>`xbar-plugins-main/System/show-hide-desktop-icons.1h.py`<br>`xbar-plugins-main/System/showdotfiles.2m.sh`<br>`xbar-plugins-main/System/showhide-files.1d.py`<br>`xbar-plugins-main/System/swap-usage.1m.sh`<br>`xbar-plugins-main/System/system-monitor.1m.sh`<br>`xbar-plugins-main/System/systeminfo.1s.sh`<br>`xbar-plugins-main/System/timemachine.2m.rb`<br>`xbar-plugins-main/System/top5-memory-consuming-processes.sh`<br>`xbar-plugins-main/System/totp.30s.sh`<br>`xbar-plugins-main/System/trackpad-dot.1h.swift`<br>`xbar-plugins-main/System/trash-collector.5s.sh`<br>`xbar-plugins-main/System/umbrella.5s.sh`<br>`xbar-plugins-main/System/unmount.10.js`<br>`xbar-plugins-main/System/uptime.1m.sh`<br>`xbar-plugins-main/System/uptime.5m.sh`<br>`xbar-plugins-main/System/usbInfo.10s.py`<br>`xbar-plugins-main/System/virtualbox-vms.5s.sh`<br>`xbar-plugins-main/System/webpack-status.1s.sh`<br>`xbar-plugins-main/System/wkma.5s.sh` |
| Time | 47 | `xbar-plugins-main/Time/CalendarLite.1m.sh`<br>`xbar-plugins-main/Time/DayAndNightClock.sh`<br>`xbar-plugins-main/Time/ProcessBarOfYear.1d.sh`<br>`xbar-plugins-main/Time/WorldTimeGrid.10s.py`<br>`xbar-plugins-main/Time/age-clock.py`<br>`xbar-plugins-main/Time/age-ticker.1s.py`<br>`xbar-plugins-main/Time/aideadlines.15m.py`<br>`xbar-plugins-main/Time/alarmclock.1s.sh`<br>`xbar-plugins-main/Time/beats.1s.lisp`<br>`xbar-plugins-main/Time/cal.1d.sh`<br>`xbar-plugins-main/Time/countdown.1s.py`<br>`xbar-plugins-main/Time/countdown_timer.1s.rb`<br>`xbar-plugins-main/Time/countdown_timer_2.1s.py`<br>`xbar-plugins-main/Time/date-picker.1m.sh`<br>`xbar-plugins-main/Time/ddate.30m.js`<br>`xbar-plugins-main/Time/epoch.60s.sh`<br>`xbar-plugins-main/Time/focus_tracker.10s.py`<br>`xbar-plugins-main/Time/fuzzyclock.1s.py`<br>`xbar-plugins-main/Time/itstimeto.15m.py`<br>`xbar-plugins-main/Time/lapse.30m.sh`<br>`xbar-plugins-main/Time/next-sholat.30s.py`<br>`xbar-plugins-main/Time/persiandate.1m.sh`<br>`xbar-plugins-main/Time/pomodoro.1s.sh`<br>`xbar-plugins-main/Time/pomodoro2.30s.sh`<br>`xbar-plugins-main/Time/prayer-time.1m.py`<br>`xbar-plugins-main/Time/productivitycountdowns.1h.sh`<br>`xbar-plugins-main/Time/progress-procrastination.15s.sh`<br>`xbar-plugins-main/Time/progress.1h.sh`<br>`xbar-plugins-main/Time/rescuetime-activities.3m.py`<br>`xbar-plugins-main/Time/solar-time.1s.py`<br>`xbar-plugins-main/Time/spent_time.1s.py`<br>`xbar-plugins-main/Time/stopwatch.1s.sh`<br>`xbar-plugins-main/Time/sunrise.4h.swift`<br>`xbar-plugins-main/Time/switchtimezones.5s.sh`<br>`xbar-plugins-main/Time/timetable.1m.py`<br>`xbar-plugins-main/Time/timezone-display.30s.py`<br>`xbar-plugins-main/Time/timezone.5s.sh`<br>`xbar-plugins-main/Time/timezonesplus.30s.sh`<br>`xbar-plugins-main/Time/toggl.10m.sh`<br>`xbar-plugins-main/Time/ts-convert.sh`<br>`xbar-plugins-main/Time/unixtime.5s.sh`<br>`xbar-plugins-main/Time/waketime.1m.sh`<br>`xbar-plugins-main/Time/watson.1m.sh`<br>`xbar-plugins-main/Time/weeknumber.1m.sh`<br>`xbar-plugins-main/Time/workday.1s.sh`<br>`xbar-plugins-main/Time/worktime-tracker.1s.rb`<br>`xbar-plugins-main/Time/worldclock.1s.sh` |
| Tools | 36 | `xbar-plugins-main/Tools/BitBar/bitbar-plugin-installer.1d.php`<br>`xbar-plugins-main/Tools/BitBar/version.12h.rb`<br>`xbar-plugins-main/Tools/JsonUtils.1d.sh`<br>`xbar-plugins-main/Tools/PagerDuty/pagerDutyIncidents.30s.js`<br>`xbar-plugins-main/Tools/PagerDuty/pagerduty_incidents.1m.sh`<br>`xbar-plugins-main/Tools/Slack/slack-multi-teams.1m.rb`<br>`xbar-plugins-main/Tools/Slack/slack-status.sh`<br>`xbar-plugins-main/Tools/Slack/slack-unread.1s.py`<br>`xbar-plugins-main/Tools/addnote.5s.py`<br>`xbar-plugins-main/Tools/aerospace-viewer.5s.sh`<br>`xbar-plugins-main/Tools/aggregator.5m.sh`<br>`xbar-plugins-main/Tools/bitbarDockerContainers.1m.py`<br>`xbar-plugins-main/Tools/catchpoint.m5.php`<br>`xbar-plugins-main/Tools/chunkwm_skhd.1s.sh`<br>`xbar-plugins-main/Tools/clipboard_bar.1d.php`<br>`xbar-plugins-main/Tools/cryptbar.5m.sh`<br>`xbar-plugins-main/Tools/desktop_cleaner.rb`<br>`xbar-plugins-main/Tools/dev-toolbox.1h.sh`<br>`xbar-plugins-main/Tools/keybase-encrypt.10m.rb`<br>`xbar-plugins-main/Tools/octoprint.1m.sh`<br>`xbar-plugins-main/Tools/pass.sh`<br>`xbar-plugins-main/Tools/password_bar.5m.php`<br>`xbar-plugins-main/Tools/prusa_link.30s.rb`<br>`xbar-plugins-main/Tools/rclone-mount.1m.sh`<br>`xbar-plugins-main/Tools/rsyncbackup.js`<br>`xbar-plugins-main/Tools/screen.2m.sh`<br>`xbar-plugins-main/Tools/sensibo.60s.sh`<br>`xbar-plugins-main/Tools/statuspage.1m.rb`<br>`xbar-plugins-main/Tools/todolist.2m.sh`<br>`xbar-plugins-main/Tools/todotxt.15s.sh`<br>`xbar-plugins-main/Tools/wallpaper_refresh.1h.sh`<br>`xbar-plugins-main/Tools/whos-home-unifi.1m.py`<br>`xbar-plugins-main/Tools/wol/wol-nas.10s.sh`<br>`xbar-plugins-main/Tools/yabai-viewer.1s.py`<br>`xbar-plugins-main/Tools/yabai.365d.sh`<br>`xbar-plugins-main/Tools/yabai_skhd.1s.sh` |
| Travel | 7 | `xbar-plugins-main/Travel/airspace.5m.py`<br>`xbar-plugins-main/Travel/commuter.365d.py`<br>`xbar-plugins-main/Travel/gwr-wifi-status.1m.py`<br>`xbar-plugins-main/Travel/leapcard.1h.py`<br>`xbar-plugins-main/Travel/renaultze.10m.py`<br>`xbar-plugins-main/Travel/travel-time.5m.php`<br>`xbar-plugins-main/Travel/uk_next_train.5m.py` |
| Weather | 20 | `xbar-plugins-main/Weather/FlagoftheCharles.15m.rb`<br>`xbar-plugins-main/Weather/Foobot.10m.rb`<br>`xbar-plugins-main/Weather/GeoIPWeather.15m.rb`<br>`xbar-plugins-main/Weather/KRAL.metar.5m.php`<br>`xbar-plugins-main/Weather/ambient-weather.1m.py`<br>`xbar-plugins-main/Weather/aqi.15m.sh`<br>`xbar-plugins-main/Weather/emojiWeather.30m.js`<br>`xbar-plugins-main/Weather/homeassistant.py`<br>`xbar-plugins-main/Weather/metar.5m.rb`<br>`xbar-plugins-main/Weather/netatmo.5m.go`<br>`xbar-plugins-main/Weather/pirate_weather.15.py`<br>`xbar-plugins-main/Weather/sunrise-sunset/sun.1m.py`<br>`xbar-plugins-main/Weather/sunrise-sunset/test_sun.py`<br>`xbar-plugins-main/Weather/typerlc-weather.15m.sh`<br>`xbar-plugins-main/Weather/weather-alerts.1min.ts`<br>`xbar-plugins-main/Weather/weather.15m.py`<br>`xbar-plugins-main/Weather/weather.15m.sh`<br>`xbar-plugins-main/Weather/weather.1h.py`<br>`xbar-plugins-main/Weather/wttr-in.15m.sh`<br>`xbar-plugins-main/Weather/yahoo-weather.5m.py` |
| Web | 54 | `swiftbar-scripts/Web/HackerNews/hacker_news.1m.rb`<br>`swiftbar-scripts/Web/HackerNews/hn_front.120m.py`<br>`swiftbar-scripts/Web/Instagram/igs.10m.py`<br>`swiftbar-scripts/Web/Instagram/social_media_stats.1h.py`<br>`swiftbar-scripts/Web/ProductHunt/producthunt-posts-votes.1h.js`<br>`swiftbar-scripts/Web/ProductHunt/producthunt-tech-hunts.1d.py`<br>`xbar-plugins-main/Web/Reddit/reddit.1m.py`<br>`xbar-plugins-main/Web/Reddit/redditnotify.30s.py`<br>`xbar-plugins-main/Web/Reddit/subreddit_links.rb`<br>`xbar-plugins-main/Web/Twitch/livestreamer-now-playing.5m.js`<br>`xbar-plugins-main/Web/Twitch/play-with-livestreamer.5m.js`<br>`xbar-plugins-main/Web/XKCD/new-xkcd.5m.js`<br>`xbar-plugins-main/Web/XKCD/xkcd.1h.sh`<br>`xbar-plugins-main/Web/YouTube/YouTubeTicker.1m.js`<br>`xbar-plugins-main/Web/YouTube/subgap.1s.py`<br>`xbar-plugins-main/Web/beeminder.10m.py`<br>`xbar-plugins-main/Web/beeminder_one_goal.1m.py`<br>`xbar-plugins-main/Web/bilibili.py`<br>`xbar-plugins-main/Web/bitbar-uptime_robot.py`<br>`xbar-plugins-main/Web/bookmarks.1d.sh`<br>`xbar-plugins-main/Web/commitstrip.1h.sh`<br>`xbar-plugins-main/Web/cornify.1m.sh`<br>`xbar-plugins-main/Web/counttabs.5m.sh`<br>`xbar-plugins-main/Web/disqus_comments.rb`<br>`xbar-plugins-main/Web/edd.15m.py`<br>`xbar-plugins-main/Web/faith_in_humanity_score.6h.py`<br>`xbar-plugins-main/Web/fb-dns/001-fb_dns.5s.sh`<br>`xbar-plugins-main/Web/feedly.rb`<br>`xbar-plugins-main/Web/freshdesk.3m.rb`<br>`xbar-plugins-main/Web/git-repo-stars.1h.js`<br>`xbar-plugins-main/Web/googleapps.sh`<br>`xbar-plugins-main/Web/hackernews.10m.py`<br>`xbar-plugins-main/Web/hololive.5m.rb`<br>`xbar-plugins-main/Web/isItUp.5s.js`<br>`xbar-plugins-main/Web/leetcode_reminder.5m.py`<br>`xbar-plugins-main/Web/mailchimp.10m.rb`<br>`xbar-plugins-main/Web/next_train.1m.sh`<br>`xbar-plugins-main/Web/nightscout.30s.js`<br>`xbar-plugins-main/Web/openui5ver.1h.sh`<br>`xbar-plugins-main/Web/plausible-stats.1m.js`<br>`xbar-plugins-main/Web/pocket.10m.py`<br>`xbar-plugins-main/Web/putio.5m.py`<br>`xbar-plugins-main/Web/reputationizer.5m.sh`<br>`xbar-plugins-main/Web/rss.15m.php`<br>`xbar-plugins-main/Web/service-status.5s.js`<br>`xbar-plugins-main/Web/todays_tweets.30m.py`<br>`xbar-plugins-main/Web/toggl.1m.js`<br>`xbar-plugins-main/Web/twitter.1m.py`<br>`xbar-plugins-main/Web/waniKaniStats.5m.rb`<br>`xbar-plugins-main/Web/wanikani.15m.py`<br>`xbar-plugins-main/Web/weibo.1h.py`<br>`xbar-plugins-main/Web/whirlpool-watched.1m.rb`<br>`xbar-plugins-main/Web/wikipedia_on_this_day.12h.rb`<br>`xbar-plugins-main/Web/zendesk.2m.rb` |
| personal | 1 | `xbar-plugins-main/personal/homecoming.1d.sh` |

Total: 759 plugins in 26 categories.
### 2.4 Blocked plugins by reason

| code | meaning | plugins |
|---|---|---:|
| `P:` | Line parameters we do not implement | 6 |
| `T:` | Behavioural metadata tags we do not implement | 0 |
| `E:` | Environment variables we do not set | 30 |
| `M:` | macOS-only API or command | 343 |
| `R:` | Runtime not present by default | 226 |

A plugin can carry several codes; the per-code counts therefore add up to more than the number of blocked plugins.

#### `P:` — Line parameters we do not implement

| code | plugins | paths |
|---|---:|---|
| `P:sfimage` | 6 | `xbar-plugins-main/AI/claude-usage-monitor.5m.py`<br>`xbar-plugins-main/Dev/clickup-my-tasks.5m.py`<br>`xbar-plugins-main/Dev/treeswitch.10s.sh`<br>`xbar-plugins-main/Network/NetProfiles.1m.sh`<br>`xbar-plugins-main/Network/nfs.30s.sh`<br>`xbar-plugins-main/System/mactemp.30s.sh` |

#### `T:` — Behavioural metadata tags we do not implement

None.

#### `E:` — Environment variables we do not set

| code | plugins | paths |
|---|---:|---|
| `E:BitBar` | 5 | `xbar-plugins-main/Dev/Tutorial/is_bitbar.sh`<br>`xbar-plugins-main/Dev/stash-pull-requests.2m.rb`<br>`xbar-plugins-main/Games/xboxfeed.10m.js`<br>`xbar-plugins-main/Lifestyle/Trello/trello_notifications.15m.sh`<br>`xbar-plugins-main/Time/googlecal.30m.js` |
| `E:BitBarDarkMode` | 16 | `swiftbar-scripts/Time/shiftstats.30s.py`<br>`xbar-plugins-main/Cryptocurrency/SurBTC-Ticker.10m.sh`<br>`xbar-plugins-main/Cryptocurrency/Vertcoin/vtc-btc-bittrex_detail.30s.sh`<br>`xbar-plugins-main/Dev/Tutorial/is_darkmode.sh`<br>`xbar-plugins-main/Music/itunes.10s.sh`<br>`xbar-plugins-main/Music/music-controls-info.10s.sh`<br>`xbar-plugins-main/Music/music-controls-like.10s.sh`<br>`xbar-plugins-main/Music/music-controls-next.10s.sh`<br>`xbar-plugins-main/Music/music-controls-playpause.10s.sh`<br>`xbar-plugins-main/Music/music-controls-previous.10s.sh`<br>`xbar-plugins-main/Music/music.10s.sh`<br>`xbar-plugins-main/Sports/SpursBar.6h.rb`<br>`xbar-plugins-main/System/appearance-options.1d.sh`<br>`xbar-plugins-main/Tools/PagerDuty/pagerDutyOnCall.30s.js`<br>`xbar-plugins-main/Tools/PagerDuty/pagerduty.30s.rb`<br>`xbar-plugins-main/Tools/Slack/slack-team-notifications.1m.js` |
| `E:BitBarVersion` | 1 | `xbar-plugins-main/System/currentFiles.1h.rb` |
| `E:OSTYPE` | 1 | `xbar-plugins-main/Dev/ark-usage.5m.sh` |
| `E:OSVER` | 1 | `xbar-plugins-main/System/lock-screen.10h.sh` |
| `E:XBAR` | 2 | `xbar-plugins-main/Environment/carbon-intensity.15m.js`<br>`xbar-plugins-main/Environment/carbon-intensity.1h.js` |
| `E:XBAR_DISABLE_SLEEP_DIR` | 1 | `xbar-plugins-main/System/disable-sleep/uninstall.sh` |
| `E:XBAR_PLUGINS_DIR` | 3 | `xbar-plugins-main/System/disable-sleep/install.sh`<br>`xbar-plugins-main/System/disable-sleep/setup.sh`<br>`xbar-plugins-main/System/disable-sleep/uninstall.sh` |

#### `M:` — macOS-only API or command

| code | plugins | paths |
|---|---:|---|
| `M:.app/Contents` | 8 | `swiftbar-scripts/System/cpu-temperature.5s.sh`<br>`swiftbar-scripts/System/fan-speed.5s.sh`<br>`xbar-plugins-main/Dev/emacs-package-updates.1h.sh`<br>`xbar-plugins-main/Lifestyle/Todo/todo-md.30s.pl`<br>`xbar-plugins-main/Network/updatevpnbookpass.1d.sh`<br>`xbar-plugins-main/System/Yubikey.30m.sh`<br>`xbar-plugins-main/System/currentFiles.1h.rb`<br>`xbar-plugins-main/System/fan_speed.5s.js` |
| `M:/Applications/` | 11 | `xbar-plugins-main/Dev/emacs-package-updates.1h.sh`<br>`xbar-plugins-main/Finance/rbc.10m.sh`<br>`xbar-plugins-main/Lifestyle/Todo/todo-md.30s.pl`<br>`xbar-plugins-main/Lifestyle/zoom-avs-status.1s.scpt`<br>`xbar-plugins-main/Music/airconnect.1d.sh`<br>`xbar-plugins-main/Network/updatevpnbookpass.1d.sh`<br>`xbar-plugins-main/System/Yubikey.30m.sh`<br>`xbar-plugins-main/System/currentFiles.1h.rb`<br>`xbar-plugins-main/System/fan_speed.5s.js`<br>`xbar-plugins-main/System/usbInfo.10s.py`<br>`xbar-plugins-main/Web/googleapps.sh` |
| `M:PlistBuddy` | 1 | `xbar-plugins-main/System/timemachine.2m.rb` |
| `M:afplay` | 4 | `xbar-plugins-main/Network/openvpn.5m.sh`<br>`xbar-plugins-main/System/DoNotDisturb.1s.py`<br>`xbar-plugins-main/System/Screenshotter.1d.sh`<br>`xbar-plugins-main/Time/alarmclock.1s.sh` |
| `M:airport` | 5 | `xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh`<br>`xbar-plugins-main/Network/netstats.5s.sh`<br>`xbar-plugins-main/Network/ssid_info.sh`<br>`xbar-plugins-main/Network/wifiname.sh`<br>`xbar-plugins-main/Network/wifisignal.sh` |
| `M:caffeinate` | 4 | `xbar-plugins-main/System/caffeinate.10h.sh`<br>`xbar-plugins-main/System/caffeinate.1h.sh`<br>`xbar-plugins-main/System/pmset.5m.sh`<br>`xbar-plugins-main/Time/workday.1s.sh` |
| `M:chflags` | 1 | `xbar-plugins-main/System/Screenshotter.1d.sh` |
| `M:defaults` | 19 | `xbar-plugins-main/Cryptocurrency/slushpool.5m.js`<br>`xbar-plugins-main/Dev/GitHub/gh.5m.js`<br>`xbar-plugins-main/Dev/checkman.10s.rb`<br>`xbar-plugins-main/Dev/redmine-show-my-task.1m.rb`<br>`xbar-plugins-main/Lifestyle/journal.sh`<br>`xbar-plugins-main/Lifestyle/tescomobileirl.1h.py`<br>`xbar-plugins-main/Lifestyle/wallpaperbing.1h.sh`<br>`xbar-plugins-main/Music/check-lms.10s.pl`<br>`xbar-plugins-main/System/HandoffToggle.1d.sh`<br>`xbar-plugins-main/System/WhereAmI.48h.sh`<br>`xbar-plugins-main/System/Yubikey.30m.sh`<br>`xbar-plugins-main/System/firewall_status_indicator.10s.sh`<br>`xbar-plugins-main/System/launch-agents.10s.sh`<br>`xbar-plugins-main/System/show-hide-desktop-icons.1h.py`<br>`xbar-plugins-main/System/showdotfiles.2m.sh`<br>`xbar-plugins-main/System/showhide-files.1d.py`<br>`xbar-plugins-main/System/timemachine.2m.rb`<br>`xbar-plugins-main/Tools/cryptbar.5m.sh`<br>`xbar-plugins-main/Travel/leapcard.1h.py` |
| `M:diskutil` | 7 | `xbar-plugins-main/System/WhereAmI.48h.sh`<br>`xbar-plugins-main/System/diskAvailable.sh`<br>`xbar-plugins-main/System/ejector.5s.sh`<br>`xbar-plugins-main/System/mdf.1m.sh`<br>`xbar-plugins-main/System/ntfs.1d.sh`<br>`xbar-plugins-main/System/unmount.10.js`<br>`xbar-plugins-main/Tools/rclone-mount.1m.sh` |
| `M:dscacheutil` | 4 | `xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh`<br>`xbar-plugins-main/Network/openvpn.5m.sh`<br>`xbar-plugins-main/Network/ya-dns-switcher.1m.sh`<br>`xbar-plugins-main/System/host-switcher.1d.sh` |
| `M:ioreg` | 9 | `xbar-plugins-main/Network/wifi-toggle-by-lid.sh`<br>`xbar-plugins-main/System/Battery/battery-dot.1h.swift`<br>`xbar-plugins-main/System/Battery/keyboard.1m.sh`<br>`xbar-plugins-main/System/Battery/mouse.1m.sh`<br>`xbar-plugins-main/System/Battery/power_draw.2s.sh`<br>`xbar-plugins-main/System/Battery/trackpad.1m.sh`<br>`xbar-plugins-main/System/battery_health.2s.py`<br>`xbar-plugins-main/System/power-wattage-advanced.30m.sh`<br>`xbar-plugins-main/System/trackpad-dot.1h.swift` |
| `M:launchctl` | 2 | `xbar-plugins-main/System/launch-agents.10s.sh`<br>`xbar-plugins-main/System/umbrella.5s.sh` |
| `M:networksetup` | 12 | `xbar-plugins-main/Network/NetProfiles.1m.sh`<br>`xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh`<br>`xbar-plugins-main/Network/dnsswitcher.1d.sh`<br>`xbar-plugins-main/Network/emoji-active-network-interface.sh`<br>`xbar-plugins-main/Network/network-location.1h.sh`<br>`xbar-plugins-main/Network/network-toggler.sh`<br>`xbar-plugins-main/Network/openvpn.5m.sh`<br>`xbar-plugins-main/Network/proxy_status.5s.sh`<br>`xbar-plugins-main/Network/tor.2s.sh`<br>`xbar-plugins-main/Network/wifi-toggle-by-lid.sh`<br>`xbar-plugins-main/Network/ya-dns-switcher.1m.sh`<br>`xbar-plugins-main/System/macos-proxy-switcher.1m.sh` |
| `M:open` | 60 | `xbar-plugins-main/Dev/Codex/codex-usage.1m.py`<br>`xbar-plugins-main/Dev/Git/DevStatus.10m.sh`<br>`xbar-plugins-main/Dev/Git/git-persona-bar.5s.sh`<br>`xbar-plugins-main/Dev/Jira/jira.1m.sh`<br>`xbar-plugins-main/Dev/Pastebin/pastebin.3m.sh`<br>`xbar-plugins-main/Dev/checkman.10s.rb`<br>`xbar-plugins-main/Dev/machinebox.1m.sh`<br>`xbar-plugins-main/Dev/pantheon-list-sites.1h.php`<br>`xbar-plugins-main/Dev/treeswitch.10s.sh`<br>`xbar-plugins-main/Finance/stock-holder.5m.py`<br>`xbar-plugins-main/Games/minecraftplayers.1m.py`<br>`xbar-plugins-main/IoT/evcc.10s.rb`<br>`xbar-plugins-main/IoT/homebridge.10s.py`<br>`xbar-plugins-main/Lifestyle/SaveToLinkPack.1h.rb`<br>`xbar-plugins-main/Lifestyle/ZoomsToday/open-zoom.sh`<br>`xbar-plugins-main/Lifestyle/journal.sh`<br>`xbar-plugins-main/Lifestyle/org-agenda.30m.rb`<br>`xbar-plugins-main/Lifestyle/syncthing-conflicts.10m.py`<br>`xbar-plugins-main/Lifestyle/text_on_menubar.1h.py`<br>`xbar-plugins-main/Lifestyle/zoom_shortcuts.1d.sh`<br>`xbar-plugins-main/Music/bbitunes.10s.sh`<br>`xbar-plugins-main/Music/check-lms.10s.pl`<br>`xbar-plugins-main/Music/ksing.1d.py`<br>`xbar-plugins-main/Music/quodlibet-control.1s.py`<br>`xbar-plugins-main/Music/spotify.10s.sh`<br>`xbar-plugins-main/Network/NetProfiles.1m.sh`<br>`xbar-plugins-main/Network/SSH-Remotes.1d.sh`<br>`xbar-plugins-main/Network/network-toggler.sh`<br>`xbar-plugins-main/Network/openvpn.5m.sh`<br>`xbar-plugins-main/Network/pivpn.1m.php`<br>`xbar-plugins-main/Network/uRadMonitor2.30s.sh`<br>`xbar-plugins-main/System/Screenshotter.1d.sh`<br>`xbar-plugins-main/System/currentFiles.1h.rb`<br>`xbar-plugins-main/System/disable-sleep/install.sh`<br>`xbar-plugins-main/System/disable-sleep/uninstall.sh`<br>`xbar-plugins-main/System/downloads.1h.sh`<br>`xbar-plugins-main/System/emacs.24h.sh`<br>`xbar-plugins-main/System/host-switcher.1d.sh`<br>`xbar-plugins-main/System/lastpass.py`<br>`xbar-plugins-main/System/launch-agents.10s.sh`<br>`xbar-plugins-main/System/macos-proxy-switcher.1m.sh`<br>`xbar-plugins-main/System/mactemp.30s.sh`<br>`xbar-plugins-main/System/ntfs.1d.sh`<br>`xbar-plugins-main/System/pmset.5m.sh`<br>`xbar-plugins-main/System/quickfolders.10m.sh`<br>`xbar-plugins-main/System/real-cpu-usage.10s.sh`<br>`xbar-plugins-main/System/recent-apps.10s.py`<br>`xbar-plugins-main/System/screenshot.1d.py`<br>`xbar-plugins-main/System/trash-collector.5s.sh`<br>`xbar-plugins-main/System/usbInfo.10s.py`<br>`xbar-plugins-main/Time/workday.1s.sh`<br>`xbar-plugins-main/Tools/Slack/slack-multi-teams.1m.rb`<br>`xbar-plugins-main/Tools/aerospace-viewer.5s.sh`<br>`xbar-plugins-main/Tools/cryptbar.5m.sh`<br>`xbar-plugins-main/Weather/ambient-weather.1m.py`<br>`xbar-plugins-main/Web/Reddit/redditnotify.30s.py`<br>`xbar-plugins-main/Web/bookmarks.1d.sh`<br>`xbar-plugins-main/Web/googleapps.sh`<br>`xbar-plugins-main/Web/pocket.10m.py`<br>`xbar-plugins-main/Web/rss.15m.php` |
| `M:osascript` | 107 | `xbar-plugins-main/AWS/ec2-start-stop.1h.sh`<br>`xbar-plugins-main/AWS/profile-changer.1s.sh`<br>`xbar-plugins-main/Cryptocurrency/coin-alert.5s.sh`<br>`xbar-plugins-main/Dev/Codex/codex-usage.1m.py`<br>`xbar-plugins-main/Dev/Git/git-persona-bar.5s.sh`<br>`xbar-plugins-main/Dev/Git/gitfinderinfo.1s.sh`<br>`xbar-plugins-main/Dev/Tutorial/refresh.sh`<br>`xbar-plugins-main/Dev/claude-usage.1m.py`<br>`xbar-plugins-main/Dev/ips.30s.sh`<br>`xbar-plugins-main/Dev/lightsalmon.12h.sh`<br>`xbar-plugins-main/Dev/mac-mux.sh`<br>`xbar-plugins-main/Dev/machinebox.1m.sh`<br>`xbar-plugins-main/Dev/servicemonitor.1m.py`<br>`xbar-plugins-main/Dev/treeswitch.10s.sh`<br>`xbar-plugins-main/Email/offlineimap-notification.1s.py`<br>`xbar-plugins-main/Email/unread.1m.sh`<br>`xbar-plugins-main/Finance/yahoo_stock_ticker.10m.py`<br>`xbar-plugins-main/Games/wordle.py`<br>`xbar-plugins-main/Google/gcloud-start-stop.10m.sh`<br>`xbar-plugins-main/Lifestyle/SaveToLinkPack.1h.rb`<br>`xbar-plugins-main/Lifestyle/Things/thingsdoingnow.10s.sh`<br>`xbar-plugins-main/Lifestyle/Things/thingsinbox.6s.sh`<br>`xbar-plugins-main/Lifestyle/Things/thingstoday.6s.sh`<br>`xbar-plugins-main/Lifestyle/journal.sh`<br>`xbar-plugins-main/Lifestyle/smile.12h.sh`<br>`xbar-plugins-main/Lifestyle/sureflap.15s.rb`<br>`xbar-plugins-main/Lifestyle/wallpaperbing.1h.sh`<br>`xbar-plugins-main/Lifestyle/zoom_mute.3s.sh`<br>`xbar-plugins-main/Music/bbitunes.10s.sh`<br>`xbar-plugins-main/Music/cmus.10s.sh`<br>`xbar-plugins-main/Music/itunes.10s.sh`<br>`xbar-plugins-main/Music/itunesRating.10s.sh`<br>`xbar-plugins-main/Music/ksing.1d.py`<br>`xbar-plugins-main/Music/music-controls-info.10s.sh`<br>`xbar-plugins-main/Music/music-controls-like.10s.sh`<br>`xbar-plugins-main/Music/music-controls-next.10s.sh`<br>`xbar-plugins-main/Music/music-controls-playpause.10s.sh`<br>`xbar-plugins-main/Music/music-controls-previous.10s.sh`<br>`xbar-plugins-main/Music/music.10s.sh`<br>`xbar-plugins-main/Music/musicRating.10s.sh`<br>`xbar-plugins-main/Music/nowplaying.5s.sh`<br>`xbar-plugins-main/Music/spotify-next.1d.sh`<br>`xbar-plugins-main/Music/spotify-pause.9999d.sh`<br>`xbar-plugins-main/Music/spotify.10s.sh`<br>`xbar-plugins-main/Music/swinsian.10s.sh`<br>`xbar-plugins-main/Music/vox.30s.sh`<br>`xbar-plugins-main/Network/NetProfiles.1m.sh`<br>`xbar-plugins-main/Network/TRIPPing.1h.sh`<br>`xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh`<br>`xbar-plugins-main/Network/iTermSshMenu.sh`<br>`xbar-plugins-main/Network/mrd-quick-connect.5s.js`<br>`xbar-plugins-main/Network/netinfo.60s.sh`<br>`xbar-plugins-main/Network/nfs.30s.sh`<br>`xbar-plugins-main/Network/openvpn.5m.sh`<br>`xbar-plugins-main/Network/umbrella_status.15m.sh`<br>`xbar-plugins-main/Network/viscosity-active-connection.1s.sh`<br>`xbar-plugins-main/Network/vpn-openconnect-multi-profile.sh`<br>`xbar-plugins-main/System/DarkModeToggle.sh`<br>`xbar-plugins-main/System/DoNotDisturb.1s.py`<br>`xbar-plugins-main/System/MicToggle.1s.sh`<br>`xbar-plugins-main/System/Screenshotter.1d.sh`<br>`xbar-plugins-main/System/Yubikey.30m.sh`<br>`xbar-plugins-main/System/appearance-options.1d.sh`<br>`xbar-plugins-main/System/battery_health.2s.py`<br>`xbar-plugins-main/System/clipboard-base64-encoder.sh`<br>`xbar-plugins-main/System/clipboard-history.3s.sh`<br>`xbar-plugins-main/System/disable-sleep/disable-sleep.10s.sh`<br>`xbar-plugins-main/System/disable-sleep/sudoers-setup.sh`<br>`xbar-plugins-main/System/ejector.5s.sh`<br>`xbar-plugins-main/System/host-switcher.1d.sh`<br>`xbar-plugins-main/System/lastpass.py`<br>`xbar-plugins-main/System/lock-screen.10h.sh`<br>`xbar-plugins-main/System/mdf.1m.sh`<br>`xbar-plugins-main/System/microphone.sh`<br>`xbar-plugins-main/System/mtop.5s.sh`<br>`xbar-plugins-main/System/ntfs.1d.sh`<br>`xbar-plugins-main/System/pmset.5m.sh`<br>`xbar-plugins-main/System/rebootreminder.1h.sh`<br>`xbar-plugins-main/System/screenshot.1d.py`<br>`xbar-plugins-main/System/secure-totp.sh`<br>`xbar-plugins-main/System/totp.30s.sh`<br>`xbar-plugins-main/System/trash-collector.5s.sh`<br>`xbar-plugins-main/System/wkma.5s.sh`<br>`xbar-plugins-main/Time/alarmclock.1s.sh`<br>`xbar-plugins-main/Time/countdown_timer_2.1s.py`<br>`xbar-plugins-main/Time/focus_tracker.10s.py`<br>`xbar-plugins-main/Time/next-sholat.30s.py`<br>`xbar-plugins-main/Time/pomodoro.1s.sh`<br>`xbar-plugins-main/Time/pomodoro2.30s.sh`<br>`xbar-plugins-main/Time/ts-convert.sh`<br>`xbar-plugins-main/Time/workday.1s.sh`<br>`xbar-plugins-main/Time/worktime-tracker.1s.rb`<br>`xbar-plugins-main/Tools/BitBar/version.12h.rb`<br>`xbar-plugins-main/Tools/JsonUtils.1d.sh`<br>`xbar-plugins-main/Tools/addnote.5s.py`<br>`xbar-plugins-main/Tools/catchpoint.m5.php`<br>`xbar-plugins-main/Tools/cryptbar.5m.sh`<br>`xbar-plugins-main/Tools/password_bar.5m.php`<br>`xbar-plugins-main/Tools/sensibo.60s.sh`<br>`xbar-plugins-main/Tools/todolist.2m.sh`<br>`xbar-plugins-main/Tools/todotxt.15s.sh`<br>`xbar-plugins-main/Tools/wallpaper_refresh.1h.sh`<br>`xbar-plugins-main/Travel/commuter.365d.py`<br>`xbar-plugins-main/Web/Twitch/livestreamer-now-playing.5m.js`<br>`xbar-plugins-main/Web/bookmarks.1d.sh`<br>`xbar-plugins-main/Web/counttabs.5m.sh`<br>`xbar-plugins-main/personal/homecoming.1d.sh` |
| `M:pbcopy` | 20 | `xbar-plugins-main/Dev/Shell/aka.1h.sh`<br>`xbar-plugins-main/Dev/ips.30s.sh`<br>`xbar-plugins-main/Dev/lightsalmon.12h.sh`<br>`xbar-plugins-main/Dev/totp.20s.sh`<br>`xbar-plugins-main/Lifestyle/smile.12h.sh`<br>`xbar-plugins-main/Network/external-ip.1h.sh`<br>`xbar-plugins-main/Network/netinfo.60s.sh`<br>`xbar-plugins-main/System/Yubikey.30m.sh`<br>`xbar-plugins-main/System/clipboard-base64-encoder.sh`<br>`xbar-plugins-main/System/clipboard-history.3s.sh`<br>`xbar-plugins-main/System/copy-ssh-keys.sh`<br>`xbar-plugins-main/System/mfa-yubikey.1d.sh`<br>`xbar-plugins-main/System/ram-load.5s.py`<br>`xbar-plugins-main/System/screenshot.1d.py`<br>`xbar-plugins-main/System/secure-totp.sh`<br>`xbar-plugins-main/System/totp.30s.sh`<br>`xbar-plugins-main/Time/date-picker.1m.sh`<br>`xbar-plugins-main/Time/switchtimezones.5s.sh`<br>`xbar-plugins-main/Time/ts-convert.sh`<br>`xbar-plugins-main/Tools/JsonUtils.1d.sh` |
| `M:pbpaste` | 7 | `xbar-plugins-main/System/Screenshotter.1d.sh`<br>`xbar-plugins-main/System/clipboard-history.3s.sh`<br>`xbar-plugins-main/Tools/JsonUtils.1d.sh`<br>`xbar-plugins-main/Tools/clipboard_bar.1d.php`<br>`xbar-plugins-main/Tools/dev-toolbox.1h.sh`<br>`xbar-plugins-main/Tools/keybase-encrypt.10m.rb`<br>`xbar-plugins-main/Web/toggl.1m.js` |
| `M:plutil` | 1 | `xbar-plugins-main/AI/codex-reset.10m.sh` |
| `M:pmset` | 11 | `xbar-plugins-main/Network/wifi-toggle-by-lid.sh`<br>`xbar-plugins-main/System/Battery/lowbatterymode.1h.sh`<br>`xbar-plugins-main/System/Battery/power_draw.2s.sh`<br>`xbar-plugins-main/System/ColorfulBatteryLevel.5s.sh`<br>`xbar-plugins-main/System/battery_estimator.5s.sh`<br>`xbar-plugins-main/System/cpu-thermal-throttle.30s.sh`<br>`xbar-plugins-main/System/disable-sleep/disable-sleep.10s.sh`<br>`xbar-plugins-main/System/disable-sleep/install.sh`<br>`xbar-plugins-main/System/pmset.5m.sh`<br>`xbar-plugins-main/System/power_status.15s.sh`<br>`xbar-plugins-main/System/wkma.5s.sh` |
| `M:say` | 1 | `xbar-plugins-main/Lifestyle/USCIS_CaseStatusUpdates.15m.sh` |
| `M:screencapture` | 2 | `xbar-plugins-main/System/Screenshotter.1d.sh`<br>`xbar-plugins-main/System/screenshot.1d.py` |
| `M:scutil` | 5 | `xbar-plugins-main/Dev/clawdbar.5m.sh`<br>`xbar-plugins-main/Network/openvpn.5m.sh`<br>`xbar-plugins-main/Network/vpn-next.2s.sh`<br>`xbar-plugins-main/System/getComputerInfo.sh`<br>`xbar-plugins-main/System/macos-proxy-switcher.1m.sh` |
| `M:security` | 9 | `xbar-plugins-main/AI/claude-usage-monitor.5m.py`<br>`xbar-plugins-main/Dev/claude-usage.5m.sh`<br>`xbar-plugins-main/Dev/claude_code.5m.sh`<br>`xbar-plugins-main/Dev/clawdbar.5m.sh`<br>`xbar-plugins-main/Dev/clickup-my-tasks.5m.py`<br>`xbar-plugins-main/Dev/openai.30m.sh`<br>`xbar-plugins-main/Finance/ginmon.1d.sh`<br>`xbar-plugins-main/Network/updatevpnbookpass.1d.sh`<br>`xbar-plugins-main/Network/vpn-openconnect-multi-profile.sh` |
| `M:sw_vers` | 6 | `xbar-plugins-main/Music/musicRating.10s.sh`<br>`xbar-plugins-main/Music/nowplaying.5s.sh`<br>`xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh`<br>`xbar-plugins-main/System/lock-screen.10h.sh`<br>`xbar-plugins-main/System/mdf.1m.sh`<br>`xbar-plugins-main/System/mtop.5s.sh` |
| `M:system_profiler` | 14 | `swiftbar-scripts/System/Battery/watt-meter.20s.py`<br>`swiftbar-scripts/System/active_gpu.1m.py`<br>`xbar-plugins-main/System/AirPodsPower.sh`<br>`xbar-plugins-main/System/Battery/battery-dot.1h.swift`<br>`xbar-plugins-main/System/Battery/battery_cycles.12h.sh`<br>`xbar-plugins-main/System/Battery/keyboard-system_profiler.1m.rb`<br>`xbar-plugins-main/System/Battery/mAh.10s.sh`<br>`xbar-plugins-main/System/Battery/trackpad-system_profiler.1m.rb`<br>`xbar-plugins-main/System/ColorfulBatteryLevel.5s.sh`<br>`xbar-plugins-main/System/bluetooth_inspector.10m.rb`<br>`xbar-plugins-main/System/getComputerInfo.sh`<br>`xbar-plugins-main/System/power_wattage.30s.sh`<br>`xbar-plugins-main/System/samplerate.sh`<br>`xbar-plugins-main/System/usbInfo.10s.py` |
| `M:vm_stat` | 3 | `xbar-plugins-main/System/memusage.5s.py`<br>`xbar-plugins-main/System/ram-usage.1m.sh`<br>`xbar-plugins-main/System/system-monitor.1m.sh` |
| `M:~/Library/` | 10 | `xbar-plugins-main/Dev/Jenkins/jenkins-agent-status.5m.sh`<br>`xbar-plugins-main/Dev/claude-pro-usage.1m.sh`<br>`xbar-plugins-main/Dev/rescuetime.1h.py`<br>`xbar-plugins-main/Lifestyle/Todo/todoNotePlan.15m.rb`<br>`xbar-plugins-main/Lifestyle/unsplash-background.3h.sh`<br>`xbar-plugins-main/System/disable-sleep/install.sh`<br>`xbar-plugins-main/System/disable-sleep/setup.sh`<br>`xbar-plugins-main/System/disable-sleep/uninstall.sh`<br>`xbar-plugins-main/System/mactemp.30s.sh`<br>`xbar-plugins-main/Web/pocket.10m.py` |

#### `R:` — Runtime not present by default

| code | plugins | paths |
|---|---:|---|
| `R:R` | 1 | `xbar-plugins-main/Politics/congress.1h.R` |
| `R:deno` | 3 | `xbar-plugins-main/Dev/GitHub/github-pr-list.10m.ts`<br>`xbar-plugins-main/Dev/GitHub/github-review-requests-TS-5m.ts`<br>`xbar-plugins-main/Weather/weather-alerts.1min.ts` |
| `R:go` | 3 | `xbar-plugins-main/Finance/001-options.1h.go`<br>`xbar-plugins-main/Network/checkhosts.1m.go`<br>`xbar-plugins-main/Weather/netatmo.5m.go` |
| `R:ksh` | 1 | `xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh` |
| `R:lisp` | 1 | `xbar-plugins-main/Time/beats.1s.lisp` |
| `R:lua` | 1 | `xbar-plugins-main/Network/bandwidth_total.2s.lua` |
| `R:node` | 56 | `swiftbar-scripts/Dev/Gitlab/gitlab_merge_requests.js`<br>`swiftbar-scripts/Web/ProductHunt/producthunt-posts-votes.1h.js`<br>`xbar-plugins-main/Cryptocurrency/Helium/helium-hotspot-rewards.15m.js`<br>`xbar-plugins-main/Cryptocurrency/slushpool.5m.js`<br>`xbar-plugins-main/Dev/AzureDevOps/build-status.1m.js`<br>`xbar-plugins-main/Dev/Codeship/codeship.1m.js`<br>`xbar-plugins-main/Dev/GitHub/gh.5m.js`<br>`xbar-plugins-main/Dev/GitHub/github_work_list.1m.mjs`<br>`xbar-plugins-main/Dev/GitHub/prnotii.5m.js`<br>`xbar-plugins-main/Dev/GitHub/pull-requests.5m.js`<br>`xbar-plugins-main/Dev/GitHub/repo-issues.5m.js`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_merge_requests.1m.js`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_projects.js`<br>`xbar-plugins-main/Dev/Hosting/DigitalOcean/digitalocean.1h.js`<br>`xbar-plugins-main/Dev/Wakatime/wakatime.1m.js`<br>`xbar-plugins-main/Dev/cloudflare.1m.js`<br>`xbar-plugins-main/Dev/gogs-issues.5m.js`<br>`xbar-plugins-main/Dev/gulpLauncher.1h.js`<br>`xbar-plugins-main/Dev/ntl-site-status.1m.js`<br>`xbar-plugins-main/Dev/project-list.5m.js`<br>`xbar-plugins-main/Dev/sentry.5m.js`<br>`xbar-plugins-main/Dev/vigil-check.5m.js`<br>`xbar-plugins-main/Dev/vso-pull-requests.1m.js`<br>`xbar-plugins-main/E-Commerce/Shopibar.15m.js`<br>`xbar-plugins-main/Environment/carbon-intensity.15m.js`<br>`xbar-plugins-main/Environment/carbon-intensity.1h.js`<br>`xbar-plugins-main/Games/xboxfeed.10m.js`<br>`xbar-plugins-main/IoT/wled.1m.js`<br>`xbar-plugins-main/Lifestyle/brewfather-batch-status.15m.js`<br>`xbar-plugins-main/Lifestyle/habitica.1h.js`<br>`xbar-plugins-main/Lifestyle/moon-phase.1h.js`<br>`xbar-plugins-main/Lifestyle/track-correios-packages.1h.js`<br>`xbar-plugins-main/Network/mrd-quick-connect.5s.js`<br>`xbar-plugins-main/Network/nord-vpn-status.js`<br>`xbar-plugins-main/Network/vpn-country-flag.js`<br>`xbar-plugins-main/Science/people-in-space.6h.js`<br>`xbar-plugins-main/Sports/your-team-soccer-matches.10m.js`<br>`xbar-plugins-main/System/fan_speed.5s.js`<br>`xbar-plugins-main/System/unmount.10.js`<br>`xbar-plugins-main/Time/ddate.30m.js`<br>`xbar-plugins-main/Time/googlecal.30m.js`<br>`xbar-plugins-main/Tools/PagerDuty/pagerDutyIncidents.30s.js`<br>`xbar-plugins-main/Tools/PagerDuty/pagerDutyOnCall.30s.js`<br>`xbar-plugins-main/Tools/Slack/slack-team-notifications.1m.js`<br>`xbar-plugins-main/Tools/rsyncbackup.js`<br>`xbar-plugins-main/Weather/emojiWeather.30m.js`<br>`xbar-plugins-main/Web/Twitch/livestreamer-now-playing.5m.js`<br>`xbar-plugins-main/Web/Twitch/play-with-livestreamer.5m.js`<br>`xbar-plugins-main/Web/XKCD/new-xkcd.5m.js`<br>`xbar-plugins-main/Web/YouTube/YouTubeTicker.1m.js`<br>`xbar-plugins-main/Web/git-repo-stars.1h.js`<br>`xbar-plugins-main/Web/isItUp.5s.js`<br>`xbar-plugins-main/Web/nightscout.30s.js`<br>`xbar-plugins-main/Web/plausible-stats.1m.js`<br>`xbar-plugins-main/Web/service-status.5s.js`<br>`xbar-plugins-main/Web/toggl.1m.js` |
| `R:osascript` | 1 | `xbar-plugins-main/Lifestyle/zoom-avs-status.1s.scpt` |
| `R:perl` | 13 | `swiftbar-scripts/System/cpu-temperature.5s.sh`<br>`xbar-plugins-main/Dev/Vagrant/vagrant.2m.pl`<br>`xbar-plugins-main/Dev/Vagrant/vagrant.30s.pl`<br>`xbar-plugins-main/Dev/treeswitch.10s.sh`<br>`xbar-plugins-main/Email/gmail-checker-improved.1m.pl`<br>`xbar-plugins-main/Lifestyle/Todo/todo-md.30s.pl`<br>`xbar-plugins-main/Music/check-lms.10s.pl`<br>`xbar-plugins-main/Music/music-controls-info.10s.sh`<br>`xbar-plugins-main/Network/nfs.30s.sh`<br>`xbar-plugins-main/System/Yubikey.30m.sh`<br>`xbar-plugins-main/System/postgresql-status.1m.sh`<br>`xbar-plugins-main/Time/CalendarLite.1m.sh`<br>`xbar-plugins-main/Time/DayAndNightClock.sh` |
| `R:php` | 18 | `xbar-plugins-main/Dev/Acquia/.acquia-includes.php`<br>`xbar-plugins-main/Dev/Acquia/001-acquia-list-apps.1h.php`<br>`xbar-plugins-main/Dev/Acquia/001-acquia-list-ides.1h.php`<br>`xbar-plugins-main/Dev/GitHub/github-ci.1m.php`<br>`xbar-plugins-main/Dev/Hosting/Linode/Linode.5m.php`<br>`xbar-plugins-main/Dev/pantheon-list-sites.1h.php`<br>`xbar-plugins-main/Dev/rabbitmq-status.1m.php`<br>`xbar-plugins-main/Finance/precious-metals.1h.php`<br>`xbar-plugins-main/Network/pivpn.1m.php`<br>`xbar-plugins-main/Sports/cricket_bar.1m.php`<br>`xbar-plugins-main/Sports/worldcup.1m.php`<br>`xbar-plugins-main/Tools/BitBar/bitbar-plugin-installer.1d.php`<br>`xbar-plugins-main/Tools/catchpoint.m5.php`<br>`xbar-plugins-main/Tools/clipboard_bar.1d.php`<br>`xbar-plugins-main/Tools/password_bar.5m.php`<br>`xbar-plugins-main/Travel/travel-time.5m.php`<br>`xbar-plugins-main/Weather/KRAL.metar.5m.php`<br>`xbar-plugins-main/Web/rss.15m.php` |
| `R:python` | 49 | `swiftbar-scripts/Cryptocurrency/cryptocurrency-rates-uk.10m.py`<br>`swiftbar-scripts/Dev/AlexaRank/alexa_rank.1h.py`<br>`swiftbar-scripts/Finance/currency-rates.1h.py`<br>`swiftbar-scripts/Finance/currency-tracker.1h.py`<br>`swiftbar-scripts/Lifestyle/jawbone.10m.py`<br>`swiftbar-scripts/Network/pi-hole.1m.py`<br>`swiftbar-scripts/Science/iss-overhead-check.60m.py`<br>`swiftbar-scripts/System/active_gpu.1m.py`<br>`swiftbar-scripts/System/adobe-flash-update-check.60m.py`<br>`swiftbar-scripts/Time/shiftstats.30s.py`<br>`swiftbar-scripts/Web/Instagram/igs.10m.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/huobi.com/huobiprice.1s.py`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/winkdex.com/winkdex.1m.sh`<br>`xbar-plugins-main/Cryptocurrency/CoinbasePrices.sh`<br>`xbar-plugins-main/Cryptocurrency/c20.py`<br>`xbar-plugins-main/Dev/Codeship/codeship-single.30s.py`<br>`xbar-plugins-main/Dev/Codeship/codeship.1m.py`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_ci.1m.py`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-all-jobs.status.1m.py`<br>`xbar-plugins-main/Dev/Kubernetes/kubecontext.1s.py`<br>`xbar-plugins-main/Dev/buildbot9_status.py`<br>`xbar-plugins-main/Dev/gerrit_incoming_crs.5m.py`<br>`xbar-plugins-main/Dev/git_python.5m.py`<br>`xbar-plugins-main/Dev/icinga2.24m.py`<br>`xbar-plugins-main/Dev/travis-check.2m.py`<br>`xbar-plugins-main/Dev/uptimekuma.30s.py`<br>`xbar-plugins-main/Dev/utimerobot.30s.py`<br>`xbar-plugins-main/Email/offlineimap-notification.1s.py`<br>`xbar-plugins-main/Finance/robinhood.1m.py`<br>`xbar-plugins-main/Games/minecraftplayers.1m.py`<br>`xbar-plugins-main/Lifestyle/Trello/trello_board.30s.py`<br>`xbar-plugins-main/Lifestyle/taskpaper.10s.py`<br>`xbar-plugins-main/Lifestyle/taskpaper_current_task.29s.py`<br>`xbar-plugins-main/Lifestyle/tescomobileirl.1h.py`<br>`xbar-plugins-main/Lifestyle/transmission.4m.py`<br>`xbar-plugins-main/Network/sbcdash-client.1h.py`<br>`xbar-plugins-main/Science/pubmed.py`<br>`xbar-plugins-main/Sports/F1.1s.py`<br>`xbar-plugins-main/Tools/Slack/slack-unread.1s.py`<br>`xbar-plugins-main/Travel/gwr-wifi-status.1m.py`<br>`xbar-plugins-main/Travel/leapcard.1h.py`<br>`xbar-plugins-main/Travel/renaultze.10m.py`<br>`xbar-plugins-main/Weather/homeassistant.py`<br>`xbar-plugins-main/Weather/weather.1h.py`<br>`xbar-plugins-main/Web/Reddit/redditnotify.30s.py`<br>`xbar-plugins-main/Web/beeminder.10m.py`<br>`xbar-plugins-main/Web/edd.15m.py`<br>`xbar-plugins-main/Web/faith_in_humanity_score.6h.py`<br>`xbar-plugins-main/Web/twitter.1m.py` |
| `R:racket` | 1 | `xbar-plugins-main/Cryptocurrency/CoinbaseBuy.1m.rkt` |
| `R:ruby` | 73 | `swiftbar-scripts/Lifestyle/life-percentage.12h.rb`<br>`swiftbar-scripts/Web/HackerNews/hacker_news.1m.rb`<br>`xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/accounts.1h.rb`<br>`xbar-plugins-main/Cryptocurrency/Polygon/polygon_gas_widget.10m.rb`<br>`xbar-plugins-main/Cryptocurrency/cryptocompare-portfolio.1m.rb`<br>`xbar-plugins-main/Cryptocurrency/multichain_gas_widget.5s.rb`<br>`xbar-plugins-main/Dev/Git/get_pull_requests_bitbar.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/github-contribution.10m.rb`<br>`xbar-plugins-main/Dev/GitHub/github-trending.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/github_watch.1h.rb`<br>`xbar-plugins-main/Dev/GitHub/merge-freeze.5m.rb`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_pipeline_rag.30s.rb`<br>`xbar-plugins-main/Dev/Homebrew/brew-services.10m.rb`<br>`xbar-plugins-main/Dev/Homebrew/brew-updates.1h.rb`<br>`xbar-plugins-main/Dev/Hosting/Heroku/heroku.1m.rb`<br>`xbar-plugins-main/Dev/Hosting/Heroku/herokuappserrors.1h.rb`<br>`xbar-plugins-main/Dev/Jenkins/jenkins-latest-build-status.1m.rb`<br>`xbar-plugins-main/Dev/Mise/mise-updates.1h.rb`<br>`xbar-plugins-main/Dev/Shell/run-fastlane.rb`<br>`xbar-plugins-main/Dev/appcenter-status.1m.rb`<br>`xbar-plugins-main/Dev/average_app_store_review_times.1h.rb`<br>`xbar-plugins-main/Dev/backlog-show-my-task.1m.rb`<br>`xbar-plugins-main/Dev/checkman.10s.rb`<br>`xbar-plugins-main/Dev/clubhouse.rb`<br>`xbar-plugins-main/Dev/redmine-show-my-task.1m.rb`<br>`xbar-plugins-main/Dev/stash-pull-requests.2m.rb`<br>`xbar-plugins-main/Dev/virtualbox-running_vms.30s.rb`<br>`xbar-plugins-main/Email/imap.1m.rb`<br>`xbar-plugins-main/Email/notmuch-mail-count.30s.rb`<br>`xbar-plugins-main/Finance/moex.1m.rb`<br>`xbar-plugins-main/IoT/evcc.10s.rb`<br>`xbar-plugins-main/Lifestyle/SaveToLinkPack.1h.rb`<br>`xbar-plugins-main/Lifestyle/Todo/NotePlan3.15m.rb`<br>`xbar-plugins-main/Lifestyle/Todo/todo.15m.rb`<br>`xbar-plugins-main/Lifestyle/Todo/todoNotePlan.15m.rb`<br>`xbar-plugins-main/Lifestyle/current_task.1m.rb`<br>`xbar-plugins-main/Lifestyle/org-agenda.30m.rb`<br>`xbar-plugins-main/Lifestyle/sureflap.15s.rb`<br>`xbar-plugins-main/Lifestyle/time_on_earth.10m.rb`<br>`xbar-plugins-main/Lifestyle/votd.1d.rb`<br>`xbar-plugins-main/Music/lastfm.10s.rb`<br>`xbar-plugins-main/Network/ip-flag.2m.rb`<br>`xbar-plugins-main/Network/w06_transfer.10s.rb`<br>`xbar-plugins-main/Politics/five-thirty-eight.15m.rb`<br>`xbar-plugins-main/Sports/SpursBar.6h.rb`<br>`xbar-plugins-main/System/Battery/keyboard-system_profiler.1m.rb`<br>`xbar-plugins-main/System/Battery/trackpad-system_profiler.1m.rb`<br>`xbar-plugins-main/System/bluetooth_inspector.10m.rb`<br>`xbar-plugins-main/System/currentFiles.1h.rb`<br>`xbar-plugins-main/System/timemachine.2m.rb`<br>`xbar-plugins-main/Time/countdown_timer.1s.rb`<br>`xbar-plugins-main/Time/worktime-tracker.1s.rb`<br>`xbar-plugins-main/Tools/BitBar/version.12h.rb`<br>`xbar-plugins-main/Tools/PagerDuty/pagerduty.30s.rb`<br>`xbar-plugins-main/Tools/Slack/slack-multi-teams.1m.rb`<br>`xbar-plugins-main/Tools/desktop_cleaner.rb`<br>`xbar-plugins-main/Tools/keybase-encrypt.10m.rb`<br>`xbar-plugins-main/Tools/prusa_link.30s.rb`<br>`xbar-plugins-main/Tools/statuspage.1m.rb`<br>`xbar-plugins-main/Weather/FlagoftheCharles.15m.rb`<br>`xbar-plugins-main/Weather/Foobot.10m.rb`<br>`xbar-plugins-main/Weather/GeoIPWeather.15m.rb`<br>`xbar-plugins-main/Weather/metar.5m.rb`<br>`xbar-plugins-main/Web/Reddit/subreddit_links.rb`<br>`xbar-plugins-main/Web/disqus_comments.rb`<br>`xbar-plugins-main/Web/feedly.rb`<br>`xbar-plugins-main/Web/freshdesk.3m.rb`<br>`xbar-plugins-main/Web/hololive.5m.rb`<br>`xbar-plugins-main/Web/mailchimp.10m.rb`<br>`xbar-plugins-main/Web/waniKaniStats.5m.rb`<br>`xbar-plugins-main/Web/whirlpool-watched.1m.rb`<br>`xbar-plugins-main/Web/wikipedia_on_this_day.12h.rb`<br>`xbar-plugins-main/Web/zendesk.2m.rb` |
| `R:swift` | 1 | `xbar-plugins-main/Dev/GitHub/swift-trending.15m.swift` |
| `R:uv` | 1 | `xbar-plugins-main/Weather/sunrise-sunset/test_sun.py` |
| `R:xcrun` | 3 | `xbar-plugins-main/System/Battery/battery-dot.1h.swift`<br>`xbar-plugins-main/System/trackpad-dot.1h.swift`<br>`xbar-plugins-main/Time/sunrise.4h.swift` |
## 3 Dependencies and platform outlook

### 3.1 What the corpus calls

Counts are plugins, not invocations: a plugin that calls `curl` twenty times counts once. A plugin that calls tools of two classes counts in both.

| class | plugins | share of all plugins |
|---|---:|---:|
| posix | 323 | 41% |
| network | 159 | 20% |
| app | 37 | 5% |
| runtime | 29 | 4% |
| macos | 211 | 27% |
| other | 216 | 27% |
| linux | 1 | 0% |
| windows | 0 | 0% |

#### Commands outside the classification table

| command | plugins |
|---|---:|
| `pgrep` | 13 |
| `killall` | 12 |
| `ps` | 11 |
| `ioreg` | 9 |
| `mktemp` | 8 |
| `sysctl` | 7 |
| `ifconfig` | 6 |
| `uname` | 6 |
| `seq` | 5 |
| `scutil` | 5 |
| `top` | 5 |
| `cmus-remote` | 5 |
| `mkfifo` | 5 |
| `airport` | 5 |
| `lsof` | 4 |
| `install` | 4 |
| `pwd` | 4 |
| `utf8` | 4 |
| `ifstat` | 4 |
| `dscacheutil` | 4 |
| `df` | 4 |
| `afplay` | 4 |
| `utf-8` | 4 |
| `uptime` | 4 |
| `pip` | 3 |
| `empty` | 3 |
| `show` | 3 |
| `next` | 3 |
| `ff` | 3 |
| `route` | 3 |
| `netstat` | 3 |
| `mount` | 3 |
| `smc` | 3 |
| `vm_stat` | 3 |
| `cal` | 3 |
| `ignore` | 2 |
| `colima` | 2 |
| `body` | 2 |
| `start` | 2 |
| `whoami` | 2 |
| `xmllint` | 2 |
| `en-GB` | 2 |
| `JavaScript` | 2 |
| `com.matryer.BitBar` | 2 |
| `screen` | 2 |
| `previous` | 2 |
| `playpause` | 2 |
| `ipconfig` | 2 |
| `pkill` | 2 |
| `realpath` | 2 |
| `ykman` | 2 |
| `ccusage` | 1 |
| `delete-generic-password` | 1 |
| `gzcat` | 1 |
| `FALSE` | 1 |
| `TRUE` | 1 |
| `online` | 1 |
| `arkcli` | 1 |
| `bin` | 1 |
| `tee` | 1 |
| `claude` | 1 |
| `tmux` | 1 |
| `MPM_MIN_VERSION` | 1 |
| `PATH` | 1 |
| `SWIFTBAR` | 1 |
| `VAR_MPM_OPTIONS` | 1 |
| `added` | 1 |
| `call.` | 1 |
| `folder` | 1 |
| `font` | 1 |
| `getenv_str` | 1 |
| `mpm` | 1 |
| `mpm_options` | 1 |
| `of` | 1 |
| `on` | 1 |
| `print_menu` | 1 |
| `release` | 1 |
| `size` | 1 |
| `to` | 1 |
| `typed` | 1 |
| `uv` | 1 |
| `when` | 1 |
| `xbar.var` | 1 |
| `Blob` | 1 |
| `File` | 1 |
| `body-timeout` | 1 |
| `content` | 1 |
| `invalid` | 1 |
| `invalid-json` | 1 |
| `max-redirect` | 1 |
| `max-size` | 1 |
| `maximum` | 1 |
| `network` | 1 |
| `no-redirect` | 1 |
| `object` | 1 |
| `request` | 1 |
| `request-timeout` | 1 |
| `system` | 1 |
| `uri` | 1 |
| `requests` | 1 |
| `get-totp` | 1 |
| `travis` | 1 |
| `addrepo` | 1 |
| `branch` | 1 |
| `editrepo` | 1 |
| `main` | 1 |
| `ng` | 1 |
| `openlog` | 1 |
| `prsync` | 1 |
| `rcount` | 1 |
| `resetmain` | 1 |
| `restart` | 1 |
| `stop` | 1 |
| `stopall` | 1 |
| `worktree` | 1 |
| `xcodebuild` | 1 |
| `dlite` | 1 |
| `docker-machine` | 1 |
| `git-standup` | 1 |
| `ssh-add` | 1 |
| `no-milestone` | 1 |
| `token` | 1 |
| `bearer` | 1 |
| `requested` | 1 |
| `username` | 1 |
| `linode-cli` | 1 |
| `minikube` | 1 |
| `down` | 1 |
| `building` | 1 |
| `enqueued` | 1 |
| `failed` | 1 |
| `new` | 1 |
| `preparing` | 1 |
| `processing` | 1 |
| `uploaded` | 1 |
| `uploading` | 1 |
| `vagrant` | 1 |
| `notmuch` | 1 |
| `mintable` | 1 |
| `pup` | 1 |
| `pcregrep` | 1 |
| `teller` | 1 |
| `WLED` | 1 |
| `Safari` | 1 |
| `http` | 1 |
| `fx` | 1 |
| `gnuplot` | 1 |
| `jot` | 1 |
| `column` | 1 |
| `tac` | 1 |
| `ascii` | 1 |
| `task` | 1 |
| `which` | 1 |
| `sqlite3` | 1 |
| `icalBuddy` | 1 |
| `osacompile` | 1 |
| `EN` | 1 |
| `expr` | 1 |
| `mogrify` | 1 |
| `pause` | 1 |
| `play` | 1 |
| `prev` | 1 |
| `spotctl` | 1 |
| `discoveryutil` | 1 |
| `openconnect` | 1 |
| `whois` | 1 |
| `expect` | 1 |
| `gsed` | 1 |
| `client` | 1 |
| `dlspeed` | 1 |
| `kb_s` | 1 |
| `mb_s` | 1 |
| `progress` | 1 |
| `remaining` | 1 |
| `remaining_str` | 1 |
| `torrents` | 1 |
| `upspeed` | 1 |
| `ipsec` | 1 |
| `tor` | 1 |
| `color` | 1 |
| `link` | 1 |
| `list` | 1 |
| `text` | 1 |
| `wakeonlan` | 1 |
| `xpath` | 1 |
| `alerter` | 1 |
| `chflags` | 1 |
| `imgur_uploader` | 1 |
| `seleep` | 1 |
| `dscl` | 1 |
| `id` | 1 |
| `dseditgroup` | 1 |
| `arp` | 1 |
| `AppleSmartBattery` | 1 |
| `Blow` | 1 |
| `paste` | 1 |
| `iostat` | 1 |
| `rev` | 1 |
| `mapfile` | 1 |
| `emacsclient` | 1 |
| `socketfilterfw` | 1 |
| `login` | 1 |
| `status` | 1 |
| `compgen` | 1 |
| `istats` | 1 |
| `nightlight` | 1 |
| `swiftc` | 1 |
| `mas` | 1 |
| `memory_pressure` | 1 |
| `mysqladmin` | 1 |
| `rmdir` | 1 |
| `psql` | 1 |
| `memcached` | 1 |
| `redis-cli` | 1 |
| `redis-server` | 1 |
| `LANG` | 1 |
| `en_US.UTF-8` | 1 |
| `oathtool` | 1 |
| `batterygraph` | 1 |
| `batteryinfo` | 1 |
| `cpugraph` | 1 |
| `cpupercent` | 1 |
| `diskio` | 1 |
| `diskreadbytes` | 1 |
| `diskreadgraph` | 1 |
| `diskwritebytes` | 1 |
| `diskwritegraph` | 1 |
| `memgraph` | 1 |
| `mempercent` | 1 |
| `netio` | 1 |
| `netreceivedbytes` | 1 |
| `netreceivedgraph` | 1 |
| `netsentbytes` | 1 |
| `netsentgraph` | 1 |
| `previousstats` | 1 |
| `timeleft` | 1 |
| `with` | 1 |
| `tmutil` | 1 |
| `du` | 1 |
| `SPUSBDataType` | 1 |
| `col` | 1 |
| `man` | 1 |
| `yes` | 1 |
| `visudo` | 1 |
| `year` | 1 |
| `jdate` | 1 |
| `tdiff` | 1 |
| `stopwatch-print-clock` | 1 |
| `stopwatch-print-splits` | 1 |
| `watson` | 1 |
| `array` | 1 |
| `aerospace` | 1 |
| `chunkc` | 1 |
| `umount` | 1 |
| `zip` | 1 |
| `uuidgen` | 1 |
| `gpg` | 1 |
| `BitBar` | 1 |
| `maintenance` | 1 |
| `TextEdit` | 1 |
| `CO2` | 1 |
| `Humidity` | 1 |
| `Noise` | 1 |
| `Pressure` | 1 |
| `Temperature` | 1 |
| `access_token` | 1 |
| `dashboard_data` | 1 |
| `devices` | 1 |
| `expires_in` | 1 |
| `module_name` | 1 |
| `modules` | 1 |
| `pressure_trend` | 1 |
| `refresh_token` | 1 |
| `scope` | 1 |
| `temp_trend` | 1 |
| `ca` | 1 |
| `celsius` | 1 |
| `fahrenheit` | 1 |
| `fog` | 1 |
| `si` | 1 |
| `sleet` | 1 |
| `weather` | 1 |
| `hours` | 1 |
| `left` | 1 |
| `percentage` | 1 |
| `relative` | 1 |
| `Ping` | 1 |
| `VOD` | 1 |
| `livestream` | 1 |
| `fold` | 1 |
| `emacs` | 1 |
| `comm` | 1 |
| `SPDisplaysDataType` | 1 |
| `batt` | 1 |

#### Per-class command frequency

**macos** — `osascript` (107), `open` (60), `pbcopy` (20), `defaults` (19), `system_profiler` (14), `networksetup` (12), `pmset` (11), `security` (9), `diskutil` (7), `pbpaste` (7), `sw_vers` (6), `caffeinate` (4), `launchctl` (2), `screencapture` (2), `PlistBuddy` (1), `plutil` (1), `say` (1)

**runtime** — `python3` (9), `bash` (8), `perl` (8), `python` (3), `node` (1)

**app** — `brew` (10), `aws` (6), `git` (6), `docker` (5), `speedtest-cli` (3), `gcloud` (2), `kubectl` (2), `yabai` (2), `blueutil` (1), `gh` (1), `mpc` (1), `podman` (1)

**network** — `curl` (133), `jq` (44), `ping` (11), `dig` (4), `openssl` (4), `host` (2), `nc` (2), `traceroute` (1)

**linux** — `notify-send` (1)

**posix** — `grep` (114), `sed` (101), `awk` (100), `date` (64), `tail` (48), `tr` (45), `cut` (40), `cat` (39), `bc` (33), `rm` (32), `head` (28), `egrep` (24), `base64` (21), `sleep` (18), `basename` (17), `mkdir` (17), `wc` (14), `touch` (12), `dirname` (10), `find` (10), `sort` (8), `ls` (7), `mv` (7), `ssh` (6), `stat` (6), `cp` (5), `fgrep` (4), `chmod` (3), `readlink` (3), `uniq` (3), `diff` (2), `ln` (2), `env` (1), `md5sum` (1), `xxd` (1)

### 3.2 Per-plugin dependencies

Runtime means the interpreter the file needs before its first line runs. App means third-party software the plugin calls and that a user has to install.

| category | plugins | dependencies |
|---|---:|---|
| (root) | 1 | `xbar-plugins-main/.test.py` — `git` |
| AI | 1 | `xbar-plugins-main/AI/claude-usage-monitor.5m.py` — `ccusage` |
| AWS | 6 | `xbar-plugins-main/AWS/asg-status.5m.sh` — `aws`<br>`xbar-plugins-main/AWS/awsmonthcost.1h.sh` — `aws`<br>`xbar-plugins-main/AWS/ec2-start-stop.1h.sh` — `aws`<br>`xbar-plugins-main/AWS/ecs-cluster.10m.sh` — `aws`<br>`xbar-plugins-main/AWS/elb.30s.sh` — `aws`<br>`xbar-plugins-main/AWS/sqs-status.1m.sh` — `aws` |
| Cloud | 1 | `xbar-plugins-main/Cloud/GCP/gcp-project-switcher.1d.sh` — `gcloud` |
| Dev | 14 | `swiftbar-scripts/Dev/Homebrew/homebrewcask.1d.sh` — `brew`<br>`xbar-plugins-main/Dev/Docker/docker-disk.1m.sh` — `docker`<br>`xbar-plugins-main/Dev/Docker/docker-status.1m.sh` — `docker`<br>`xbar-plugins-main/Dev/Docker/numContainers.5s.sh` — `docker`<br>`xbar-plugins-main/Dev/Git/DevStatus.10m.sh` — `git`<br>`xbar-plugins-main/Dev/Git/git-persona-bar.5s.sh` — `git`<br>`xbar-plugins-main/Dev/Git/gitfinderinfo.1s.sh` — `git`<br>`xbar-plugins-main/Dev/Homebrew/brew-updates.1h.rb` — `brew`<br>`xbar-plugins-main/Dev/Kubernetes/k-get-pods.30s.sh` — `kubectl`<br>`xbar-plugins-main/Dev/Kubernetes/kubeswitcher.1m.sh` — `kubectl`<br>`xbar-plugins-main/Dev/colima.10s.sh` — `docker`<br>`xbar-plugins-main/Dev/machinebox.1m.sh` — `docker`<br>`xbar-plugins-main/Dev/podman.5s.sh` — `podman`<br>`xbar-plugins-main/Dev/treeswitch.10s.sh` — `gh`, `git` |
| Google | 1 | `xbar-plugins-main/Google/gcloud-start-stop.10m.sh` — `gcloud` |
| Lifestyle | 4 | `xbar-plugins-main/Lifestyle/ZoomsToday/zooms-today.1h.sh` — `icalBuddy`<br>`xbar-plugins-main/Lifestyle/taskwarrior.4m.py` — `brew`<br>`xbar-plugins-main/Lifestyle/transmission.4m.py` — `brew`<br>`xbar-plugins-main/Lifestyle/wallpaperbing.1h.sh` — `brew` |
| Music | 1 | `xbar-plugins-main/Music/mpd-control.20s.sh` — `mpc` |
| Network | 9 | `xbar-plugins-main/Network/001-bandwidth_KBps_MBps.1s.sh` — `ifstat`<br>`xbar-plugins-main/Network/bandwidth-test-min.2h.sh` — `speedtest-cli`<br>`xbar-plugins-main/Network/bandwidth-test.2h.sh` — `speedtest-cli`<br>`xbar-plugins-main/Network/bandwidth.1s.sh` — `ifstat`<br>`xbar-plugins-main/Network/bandwidth_all.1s.sh` — `ifstat`<br>`xbar-plugins-main/Network/bandwidth_primary.1s.sh` — `ifstat`<br>`xbar-plugins-main/Network/bandwidth_total.2s.lua` — `brew`<br>`xbar-plugins-main/Network/bluetooth_connection.5s.sh` — `blueutil`<br>`xbar-plugins-main/Network/netinfo.60s.sh` — `speedtest-cli` |
| System | 5 | `swiftbar-scripts/System/cpu-temperature.5s.sh` — `smc`<br>`swiftbar-scripts/System/fan-speed.5s.sh` — `smc`<br>`xbar-plugins-main/System/disable-sleep/install.sh` — `brew`, `git`<br>`xbar-plugins-main/System/fan_speed.5s.js` — `smc`<br>`xbar-plugins-main/System/secure-totp.sh` — `oathtool` |
| Time | 1 | `xbar-plugins-main/Time/ddate.30m.js` — `brew` |
| Tools | 3 | `xbar-plugins-main/Tools/chunkwm_skhd.1s.sh` — `brew`<br>`xbar-plugins-main/Tools/yabai.365d.sh` — `yabai`<br>`xbar-plugins-main/Tools/yabai_skhd.1s.sh` — `brew`, `yabai` |

### 3.3 The Linux and Windows guess

**linux**

| corpus | likely | unlikely | no |
|---|---:|---:|---:|
| `xbar` | 353 | 178 | 234 |
| `swiftbar` | 11 | 14 | 4 |

**windows**

| corpus | likely | unlikely | no |
|---|---:|---:|---:|
| `xbar` | 353 | 178 | 234 |
| `swiftbar` | 11 | 14 | 4 |

By category:

| category | plugins | linux likely | linux unlikely | linux no | windows likely | windows unlikely | windows no |
|---|---:|---|---:|---|---:|---|---:|
| (root) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| AI | 3 | 1 | 0 | 2 | 1 | 0 | 2 |
| AWS | 10 | 7 | 1 | 2 | 7 | 1 | 2 |
| Cloud | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| Cryptocurrency | 90 | 77 | 11 | 2 | 77 | 11 | 2 |
| Dev | 153 | 58 | 66 | 29 | 58 | 66 | 29 |
| E-Commerce | 2 | 1 | 1 | 0 | 1 | 1 | 0 |
| Email | 9 | 4 | 3 | 2 | 4 | 3 | 2 |
| Environment | 10 | 8 | 2 | 0 | 8 | 2 | 0 |
| Finance | 22 | 12 | 6 | 4 | 12 | 6 | 4 |
| Games | 8 | 4 | 2 | 2 | 4 | 2 | 2 |
| Google | 1 | 0 | 0 | 1 | 0 | 0 | 1 |
| IoT | 5 | 2 | 1 | 2 | 2 | 1 | 2 |
| Lifestyle | 62 | 26 | 16 | 20 | 26 | 16 | 20 |
| Music | 30 | 8 | 1 | 21 | 8 | 1 | 21 |
| Network | 78 | 41 | 8 | 29 | 41 | 8 | 29 |
| Politics | 4 | 2 | 2 | 0 | 2 | 2 | 0 |
| Science | 6 | 3 | 3 | 0 | 3 | 3 | 0 |
| Sports | 12 | 7 | 5 | 0 | 7 | 5 | 0 |
| System | 116 | 31 | 2 | 83 | 31 | 2 | 83 |
| Time | 49 | 25 | 13 | 11 | 25 | 13 | 11 |
| Tools | 39 | 13 | 10 | 16 | 13 | 10 | 16 |
| Travel | 7 | 2 | 3 | 2 | 2 | 3 | 2 |
| Weather | 20 | 8 | 11 | 1 | 8 | 11 | 1 |
| Web | 54 | 21 | 25 | 8 | 21 | 25 | 8 |
| personal | 1 | 0 | 0 | 1 | 0 | 0 | 1 |
## 4 URL installation

### 4.1 What a URL install can and cannot do

| Operation | Accepts | Refuses |
|---|---|---|
| `addplugin?src=` | one `http`/`https` URL of at most 1 MiB; the file name is the last path segment | `file:`/`data:` sources; a URL plus `name=`; a body over 1 MiB; a segment that is not a valid plugin name (installs as `plugin.1m.sh`) |
| `addplugin?name=&content=` | one percent-encoded script body of at most 1 MiB | `src` in the same URL; a scoped or empty name |
| `setephemeralplugin?name=&src=` | one URL of at most 1 MiB, written under the session directory | `content` and `src` together |

Neither form can install a bundle (a directory with a `plugin.*` entry), cannot fetch sibling files a plugin reads, and cannot create a directory: the writer puts exactly one regular file into the first plugin directory. The add action in the plugins window rejects a directory for the same reason.

### 4.2 Installable by URL

| category | count | install command |
|---|---:|---|
| (root) | 1 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/.test.py` |
| AI | 3 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AI/001-openrouter-credits-tracker.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AI/claude-usage-monitor.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AI/codex-reset.10m.sh` |
| AWS | 9 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/asg-status.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/awsmonthcost.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/cloudformation-status.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/cloudwatch-alarms.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/ec2-start-stop.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/ecs-cluster.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/elb.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/pipeline-status.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/AWS/sqs-status.1m.sh` |
| Cloud | 1 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cloud/GCP/gcp-project-switcher.1d.sh` |
| Cryptocurrency | 88 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/c379023d73e32a94a2c359d0b66c9582b208657a/Cryptocurrency/Bitcoin/Bitcurex.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1ef7169540268540d5017675b4a6394b6e5e0232/Cryptocurrency/cryptocurrency-rates-uk.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/99-crypto.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/bitcoin.de/last.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_all.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_btcusd.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/bitoex.com/bitoex-buy-and-sell.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/bitstamp.net/last.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/bitx.co/buy-and-sell.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/blocktime.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/btc.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinbase.com/accounts.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinbase.com/balance.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinbase.com/buy-and-sell.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinbase.com/buy.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinbase.com/sell.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinbase.com/spot-buy-and-sell.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinbase.com/spotrate.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-gbp.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-usd.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/coinone.co.kr/coinone.15s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/huobi.com/huobiprice.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/mayer-multiple.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/mempool.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/tr-markets.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Bitcoin/winkdex.com/winkdex.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Blackcoin/blk-gbp.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Blackcoin/blk-usd.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/CoinbasePrices.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/CryptoPrices.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Dash/dash-coincap-binance.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Dash/dash-coincap-poloniex.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Dogecoin/doge-gbp.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Dogecoin/doge-usd.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/eth-gbp.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/eth-usd.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/eth.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/eth_all_in_one.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/eth_basefee.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/eth_wallet_balances.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/ethbtc.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/ether-eur-kraken.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/ethgas.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/ethminer.5s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/ethusd.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ethereum/gasnow.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/FlyingTulip/flyingtulip.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Helium/helium-hotspot-rewards.15m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Lisk/lsk-gbp.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Lisk/lsk-usd.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Lisk/lskbtc.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Litecoin/ltc-gbp.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Litecoin/ltc-usd.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Litecoin/ltc.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Monero/monero-btc-bitfinex.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Monero/monero-btc-kraken.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Monero/monero-btc-poloniex.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Monero/monero-cny-bter.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Monero/monero-usd-bitfinex.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Monero/monero-usd-kraken.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Monero/monero-usd-poloniex.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Polygon/polygon_gas_widget.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ripple/xrp-gbp.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ripple/xrp-usd.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Ripple/xrpusd.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Solana/Solana_Price_Ticker.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/SurBTC-Ticker.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Vertcoin/vtc-btc-bittrex.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/Vertcoin/vtc-btc-bittrex_detail.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/binance-ticker.6s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/bitso-btc-eth-xrp.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/bitso-prices.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/btcmarkets.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/c20.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/cardano.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/coin-alert.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/coincap.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/coincaplite.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/coinmarketcap.30m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/cryptocompare-portfolio.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/decred-btc-poloniex.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/garlicoin.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/guild.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/miner_stat_fetch.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/multichain_gas_widget.5s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/nomics_bitbar.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/okx_ticker.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Cryptocurrency/slushpool.5m.js` |
| Dev | 148 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/82cdb236f16223ea85d3e93559d7ada10642bf5d/Dev/AlexaRank/alexa_rank.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/82cdb236f16223ea85d3e93559d7ada10642bf5d/Dev/Emacs/emacs-package-updates.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/26831264939f1a2b5c086bba647e31ac77cf59bb/Dev/Homebrew/brew-updates.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/26831264939f1a2b5c086bba647e31ac77cf59bb/Dev/Homebrew/homebrewcask.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/f1004a74a0d887b9655c71a1d52ba4e02b37fd77/Dev/Pastebin/pastebin.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Acquia/.acquia-includes.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Acquia/001-acquia-list-apps.1h.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Acquia/001-acquia-list-ides.1h.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/AzureDevOps/build-status.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Buildkite/buildkite.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/ClaudeUsage/claude_usage.15s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Codeship/codeship-single.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Codeship/codeship.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Codeship/codeship.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Codex/codex-usage.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Docker/docker-disk.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Docker/docker-stats.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Docker/docker-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Docker/docker-sync-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Docker/numContainers.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Git/DevStatus.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Git/daily-standup.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Git/get_pull_requests_bitbar.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Git/gitfinderinfo.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/gh.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-ci.1m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-contribution.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-pr-buddy.30m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-pr-list.10m.ts`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-release-buddy.30m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-review-requests-TS-5m.ts`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-review-requests.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github-trending.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github_status.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/github_watch.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/merge-freeze.5m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/notifications.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/prnotii.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/pull-requests.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/repo-issues.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/GitHub/swift-trending.15m.swift`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Gitlab/gitlab-ci-status.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Gitlab/gitlab_ci.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Gitlab/gitlab_glance.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Gitlab/gitlab_pipeline_rag.30s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Gitlab/gitlab_projects.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Gitlab/gitlab_status.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Homebrew/brew-services.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Homebrew/brew-updates.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Hosting/DigitalOcean/digitalocean.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Hosting/Heroku/heroku.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Hosting/Heroku/herokuappserrors.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Hosting/Heroku/listapps.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Hosting/Linode/Linode.5m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Jenkins/jenkins-agent-status.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Jenkins/jenkins-all-jobs.status.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Jenkins/jenkins-latest-build-status.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Jenkins/jenkins-multiple-projects-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Jenkins/jenkins-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Jira/jira-issues.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Jira/jira.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Kaiten/kaiten-dashboard.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Kubernetes/k-get-pods.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Kubernetes/kubecontext.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Kubernetes/kubeswitcher.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Kubernetes/minikube.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Mise/mise-updates.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Nagios/nagios.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Nagios/thruk.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Netlify/netlify-vimgym.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/NugetDownloadCount.5h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/PID/pidkiller.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Pastebin/pastebin.3m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/PhpStormXdebugStatus.3s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Shell/aka.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Shell/run-fastlane.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/SshMenu.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/alternate_options.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/ansi.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/config.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/cycle_text_and_detail.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/emoji.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/images.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/is_bitbar.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/is_darkmode.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/refresh.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Tutorial/submenus.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Vagrant/vagrant.2m.pl`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Vagrant/vagrant.30s.pl`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/Wakatime/wakatime.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/appcenter-status.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/ark-usage.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/average_app_store_review_times.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/backlog-show-my-task.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/bamboo_build_status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/buildbot9_status.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/checkRedisMemory.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/checkman.10s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/circleci-check.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/claude-pro-usage.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/claude-usage.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/claude_code.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/clawdbar.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/clickup-my-tasks.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/cloudflare.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/clubhouse.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/colima-status.2s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/colima.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/drone-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/emacs-package-updates.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/gerrit_incoming_crs.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/getopenPRs.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/git_python.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/gogs-issues.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/gosquared-now.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/gulpLauncher.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/icinga2-status.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/icinga2.24m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/ips.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/jira-my-tasks.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/lightsalmon.12h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/mac-mux.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/machinebox.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/meta_package_manager.7h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/noti.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/ntl-site-status.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/openai.30m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/pantheon-list-sites.1h.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/podman.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/poe_balance.30m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/process-monitoring.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/project-list.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/rabbitmq-status.1m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/redmine-show-my-task.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/rescuetime.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/sentry.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/servicemonitor.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/stash-pull-requests.2m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/tail.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/totp.20s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/travis-check.2m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/treeswitch.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/uptimekuma.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/utimerobot.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/vigil-check.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/virtualbox-running_vms.30s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/vso-pull-requests.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Dev/xcode-version.1h.sh` |
| E-Commerce | 2 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/E-Commerce/Shopibar.15m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/E-Commerce/nvidia.3m.py` |
| Email | 9 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/gmail-checker-improved.1m.pl`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/gmail-checker.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/imap.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/mu-email-checker.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/notmuch-mail-count.30s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/offlineimap-notification.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/simple-gmail-checker.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/simple-mail-checker.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Email/unread.1m.sh` |
| Environment | 9 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/CO2-Signal.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/carbon-intensity.15m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/carbon-intensity.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/conda-envs.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/corona.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/covid-19_stats.15m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/electricitymaps.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/quake.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Environment/solaredge.5m.py` |
| Finance | 21 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1ef7169540268540d5017675b4a6394b6e5e0232/Finance/currency-rates.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1ef7169540268540d5017675b4a6394b6e5e0232/Finance/currency-tracker.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/awin-sales.60s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/dolar_blue.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/exchange-rates.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/fxmacrodata.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/ginmon.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/hours.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/mintable.1h.zsh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/moex.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/precious-metals.1h.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/rbc.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/robinhood.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/robinhood2.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/shiller-pe.4h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/stock-holder.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/stock-ticker.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/stock.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/teller-track-spending.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/transferwise-currency-tracker.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Finance/yahoo_stock_ticker.10m.py` |
| Games | 8 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/baj.2m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/bgo.2m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/jackpot.6h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/minecraftplayers.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/riggedCoinFlip.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/steam-dashboard.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/wordle.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Games/xboxfeed.10m.js` |
| Google | 1 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Google/gcloud-start-stop.10m.sh` |
| IoT | 4 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/IoT/BMWcharge.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/IoT/evcc.10s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/IoT/homebridge.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/IoT/tesla-battery.1m.sh` |
| Lifestyle | 59 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1ef7169540268540d5017675b4a6394b6e5e0232/Lifestyle/jawbone.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/a9be3075571bef84897ea699472864e111da756a/Lifestyle/life-percentage.12h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Dexcom_BG.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/SaveToLinkPack.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Things/thingsdoingnow.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Things/thingsinbox.6s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Things/thingstoday.6s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Todo/NotePlan3.15m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Todo/todo-md.30s.pl`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Todo/todo.15m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Todo/todo.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Todo/todoNotePlan.15m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Trello/trello_board.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/Trello/trello_notifications.15m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/USCIS_CaseStatusUpdates.15m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/ZoomsToday/open-zoom.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/bear-calls.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/brewfather-batch-status.15m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/church-liturgical-calendar.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/current_task.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/dadjokes.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/deathTimer.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/digital-zeitgebers.30m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/fortune.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/githubzen.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/glucose-monitor.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/habitica.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/iss.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/librelinkup.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/memento_mori.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/moon-phase.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/muezzin.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/nightscout-graph.50s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/nightscout.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/nightscout_monitor.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/org-agenda.30m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/qurandaily.1d.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/random_quotes.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/sleepingtime.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/smile.12h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/sureflap.15s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/syncthing-conflicts.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/syncthing.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/taskpaper.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/taskpaper_current_task.29s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/taskwarrior.4m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/tescomobileirl.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/text_on_menubar.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/time_on_earth.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/todoist.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/track-correios-packages.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/transmission.4m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/unsplash-background.3h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/votd.1d.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/wallpaperbing.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/write-into-menubar-bitbar-plugin.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/zoom_mute.3s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/zoom_onair.15s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Lifestyle/zoom_shortcuts.1d.sh` |
| Music | 28 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/check-lms.10s.pl`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/cmus.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/fip.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/itunes.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/itunesRating.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/ksing.1d.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/lastfm.10s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/mpd-control.20s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/music-controls-info.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/music-controls-like.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/music-controls-next.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/music-controls-playpause.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/music-controls-previous.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/music.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/musicRating.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/nowplaying.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/pianobarctl.15s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/plex-status-improved-30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/plex-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/quodlibet-control.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/songkick.1d.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/sonosBar.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/spotctl.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/spotify-next.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/spotify-pause.9999d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/spotify.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/swinsian.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Music/vox.30s.sh` |
| Network | 70 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/f0e965ef3fc35c2bc1d84a475aabe97a21d72557/Network/pi-hole.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/001-bandwidth_KBps_MBps.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/NetProfiles.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/NetStatus_ChineseUser.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/SSH-Remotes.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/TRIPPing.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/aria2.3s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/aria2.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/bandwidth-test-min.2h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/bandwidth-test.2h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/bandwidth.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/bandwidth_all.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/bandwidth_primary.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/bitping.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/bluetooth_connection.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/dnscrypt-proxy-switcher.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/dnsswitcher.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/emoji-active-network-interface.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/external-ip-1.0.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/external-ip.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/globalprotect-vpn.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/got-internet.2s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/iCloud-Private-Relay-Status.6m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/iTermSshMenu.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/internal-ip.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/internet-status.2s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/ip-flag.2m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/isccond.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/mrd-quick-connect.5s.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/mullvad-vpn-status.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/netinfo.60s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/netstats.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/network-latency.5s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/network-location.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/network-toggler.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/nord-vpn-status.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/openfortivpn.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/openvpn.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/pi-hole.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/pia-vpn-status.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/ping.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/protonvpn.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/proxy_status.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/public-ip.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/qBtStatus.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/sbcdash-client.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/sent-received.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/simple-latency.11s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/ssh-status.10min.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/ssh-tunnel.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/ssh.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/ssid_info.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/strongswan-toggle.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/tor.2s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/uRadMonitor2.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/umbrella_status.15m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/viscosity-active-connection.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/vnc_short.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/vpn-check.3s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/vpn-country-flag.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/vpn-openconnect-multi-profile.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/vpn_advanced.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/w06_transfer.10s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/wakeonlan.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/website-status.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/wifiname.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/wifisignal.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/wireguard.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/ya-dns-switcher.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Network/zerotier-status.1s.py` |
| Politics | 3 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Politics/PredictIt.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Politics/five-thirty-eight.15m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Politics/parliament.uk-count.5m.py` |
| Science | 6 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1ef7169540268540d5017675b4a6394b6e5e0232/Science/iss-overhead-check.60m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Science/apod.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Science/fah-score.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Science/open-access-pdf-search.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Science/people-in-space.6h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Science/pubmed.py` |
| Sports | 11 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/701700017ca5444d05c0ed45c6b8f54c1d562137/Sports/live_tennis.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/F1.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/SpursBar.6h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/bundesliga.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/crossfit-regionals.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/fcbarcelona-dk.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/live_cricket.2m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/live_nba.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/live_tennis.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/worldcup.1m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Sports/your-team-soccer-matches.10m.js` |
| System | 107 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/027cbf2d4ee9a25302052ef54d0ec849ad6a0fa9/System/Battery/battery-status.20s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/027cbf2d4ee9a25302052ef54d0ec849ad6a0fa9/System/Battery/watt-meter.20s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/f8af2027997bfbdd8b6ecf6982af97ec505e7979/System/Day-Night%20Color%20Profile%20Selector.15s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/027cbf2d4ee9a25302052ef54d0ec849ad6a0fa9/System/active_gpu.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1ef7169540268540d5017675b4a6394b6e5e0232/System/adobe-flash-update-check.60m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/027cbf2d4ee9a25302052ef54d0ec849ad6a0fa9/System/cpu-temperature.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/027cbf2d4ee9a25302052ef54d0ec849ad6a0fa9/System/fan-speed.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/AirPodsPower.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/battery-dot.1h.swift`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/battery_cycles.12h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/keyboard-system_profiler.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/keyboard.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/lowbatterymode.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/mAh.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/mouse.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/power_draw.2s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/trackpad-system_profiler.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Battery/trackpad.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/ColorfulBatteryLevel.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/DarkModeToggle.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Day-Night-Color-Profile-Selector.15s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/DoNotDisturb.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/HandoffToggle.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/MicToggle.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/WhereAmI.48h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/Yubikey.30m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/ad-pass-expiry.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/adminCheck.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/app_use_cpu.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/appearance-options.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/arp-spoof-detector.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/battery_estimator.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/battery_health.2s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/bluetooth_inspector.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/caffeinate.10h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/caffeinate.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/clipboard-base64-encoder.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/clipboard-history.3s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/copy-ssh-keys.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/copy-to-clipboard.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/cpu-high-usage.5s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/cpu-load.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/cpu-thermal-throttle.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/cpu-usage-kill.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/currentFiles.1h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/deleteVSCodeTemp.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/disk-read-write.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/diskAvailable.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/downloads.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/ejector.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/emacs.24h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/fan_speed.5s.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/firewall.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/firewall_status_indicator.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/getComputerInfo.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/infinit-drive.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/keyboard-symbol.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/killdock.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/lastpass.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/launch-agents.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/load_temp_fan.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/lock-screen.10h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/macos-proxy-switcher.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/macosnightshift.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/mactemp.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/mas.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/mdf.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/memory_pressure.20s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/memusage.5s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/mfa-yubikey.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/mtop.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/mysql-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/ntfs.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/pmset.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/postgresql-status.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/power-wattage-advanced.30m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/power_status.15s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/power_wattage.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/quickfolders.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/ram-load.5s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/ram-usage.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/real-cpu-usage-chart.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/real-cpu-usage.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/recent-apps.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/redis-memcached.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/samplerate.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/screenshot.1d.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/secure-totp.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/show-hide-desktop-icons.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/showdotfiles.2m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/showhide-files.1d.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/swap-usage.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/system-monitor.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/systeminfo.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/timemachine.2m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/top5-memory-consuming-processes.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/totp.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/trackpad-dot.1h.swift`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/trash-collector.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/umbrella.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/unmount.10.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/uptime.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/uptime.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/usbInfo.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/virtualbox-vms.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/webpack-status.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/System/wkma.5s.sh` |
| Time | 47 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1ef7169540268540d5017675b4a6394b6e5e0232/Time/shiftstats.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/CalendarLite.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/DayAndNightClock.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/ProcessBarOfYear.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/WorldTimeGrid.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/age-clock.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/age-ticker.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/aideadlines.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/alarmclock.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/cal.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/countdown.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/countdown_timer.1s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/countdown_timer_2.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/date-picker.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/ddate.30m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/epoch.60s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/focus_tracker.10s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/fuzzyclock.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/googlecal.30m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/itstimeto.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/lapse.30m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/next-sholat.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/persiandate.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/pomodoro.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/pomodoro2.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/prayer-time.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/productivitycountdowns.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/progress-procrastination.15s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/progress.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/rescuetime-activities.3m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/solar-time.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/spent_time.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/stopwatch.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/sunrise.4h.swift`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/timetable.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/timezone-display.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/timezone.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/timezonesplus.30s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/toggl.10m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/ts-convert.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/unixtime.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/waketime.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/watson.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/weeknumber.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/workday.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/worktime-tracker.1s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Time/worldclock.1s.sh` |
| Tools | 38 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/BitBar/bitbar-plugin-installer.1d.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/BitBar/version.12h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/JsonUtils.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/PagerDuty/pagerDutyIncidents.30s.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/PagerDuty/pagerDutyOnCall.30s.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/PagerDuty/pagerduty.30s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/PagerDuty/pagerduty_incidents.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/Slack/slack-multi-teams.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/Slack/slack-status.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/Slack/slack-unread.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/addnote.5s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/aerospace-viewer.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/aggregator.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/bitbarDockerContainers.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/catchpoint.m5.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/chunkwm_skhd.1s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/clipboard_bar.1d.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/cryptbar.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/desktop_cleaner.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/dev-toolbox.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/keybase-encrypt.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/octoprint.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/pass.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/password_bar.5m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/prusa_link.30s.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/rclone-mount.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/rsyncbackup.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/screen.2m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/sensibo.60s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/statuspage.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/todolist.2m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/todotxt.15s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/wallpaper_refresh.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/whos-home-unifi.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/wol/wol-nas.10s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/yabai-viewer.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/yabai.365d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Tools/yabai_skhd.1s.sh` |
| Travel | 7 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Travel/airspace.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Travel/commuter.365d.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Travel/gwr-wifi-status.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Travel/leapcard.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Travel/renaultze.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Travel/travel-time.5m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Travel/uk_next_train.5m.py` |
| Weather | 17 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/FlagoftheCharles.15m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/Foobot.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/GeoIPWeather.15m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/KRAL.metar.5m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/ambient-weather.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/aqi.15m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/emojiWeather.30m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/homeassistant.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/metar.5m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/pirate_weather.15.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/sunrise-sunset/sun.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/weather-alerts.1min.ts`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/weather.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/weather.15m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/weather.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/wttr-in.15m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Weather/yahoo-weather.5m.py` |
| Web | 54 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/82cdb236f16223ea85d3e93559d7ada10642bf5d/Web/HackerNews/hacker_news.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/82cdb236f16223ea85d3e93559d7ada10642bf5d/Web/HackerNews/hn_front.120m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/82cdb236f16223ea85d3e93559d7ada10642bf5d/Web/Instagram/igs.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/82cdb236f16223ea85d3e93559d7ada10642bf5d/Web/Instagram/social_media_stats.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1492c20d2dacf2cceee2d0bb389338ea6720e40e/Web/ProductHunt/producthunt-posts-votes.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/1492c20d2dacf2cceee2d0bb389338ea6720e40e/Web/ProductHunt/producthunt-tech-hunts.1d.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/Reddit/reddit.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/Reddit/redditnotify.30s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/Reddit/subreddit_links.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/Twitch/livestreamer-now-playing.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/Twitch/play-with-livestreamer.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/XKCD/new-xkcd.5m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/XKCD/xkcd.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/YouTube/YouTubeTicker.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/YouTube/subgap.1s.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/beeminder.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/beeminder_one_goal.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/bilibili.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/bitbar-uptime_robot.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/bookmarks.1d.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/commitstrip.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/cornify.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/counttabs.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/disqus_comments.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/edd.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/faith_in_humanity_score.6h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/fb-dns/001-fb_dns.5s.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/feedly.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/freshdesk.3m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/git-repo-stars.1h.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/googleapps.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/hackernews.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/hololive.5m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/isItUp.5s.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/leetcode_reminder.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/mailchimp.10m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/next_train.1m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/nightscout.30s.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/openui5ver.1h.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/plausible-stats.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/pocket.10m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/putio.5m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/reputationizer.5m.sh`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/rss.15m.php`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/service-status.5s.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/todays_tweets.30m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/toggl.1m.js`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/twitter.1m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/waniKaniStats.5m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/wanikani.15m.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/weibo.1h.py`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/whirlpool-watched.1m.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/wikipedia_on_this_day.12h.rb`<br>`trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/Web/zendesk.2m.rb` |
| personal | 1 | `trayscripter://addplugin?src=https://raw.githubusercontent.com/matryer/xbar-plugins/main/personal/homecoming.1d.sh` |

Total: 752 of 794 plugins.

A row whose path starts `swiftbar-scripts/` is one of the 29 scripts xbar removed after SwiftBar indexed them; its URL is pinned to the last commit that contained the file, so the command installs the file SwiftBar lists rather than a 404.

### 4.3 Not installable by URL

| reason | plugins |
|---|---:|
| `no:binary/other` | 10 |
| `no:multi-file` | 32 |

**`no:multi-file`** (32)

`swiftbar-scripts/Dev/Gitlab/gitlab_merge_requests.js`<br>`xbar-plugins-main/AWS/profile-changer.1s.sh`<br>`xbar-plugins-main/Cloud/scaleway.sh`<br>`xbar-plugins-main/Dev/Git/git-persona-bar.5s.sh`<br>`xbar-plugins-main/Dev/Gitlab/gitlab_merge_requests.1m.js`<br>`xbar-plugins-main/Dev/claude-usage.5m.sh`<br>`xbar-plugins-main/Environment/covid-19_today.15m.sh`<br>`xbar-plugins-main/IoT/wled.1m.js`<br>`xbar-plugins-main/Lifestyle/ZoomsToday/zooms-today.1h.sh`<br>`xbar-plugins-main/Lifestyle/journal.sh`<br>`xbar-plugins-main/Music/airconnect.1d.sh`<br>`xbar-plugins-main/Music/bbitunes.10s.sh`<br>`xbar-plugins-main/Network/bandwidth.1s.py`<br>`xbar-plugins-main/Network/nfs.30s.sh`<br>`xbar-plugins-main/Network/pivpn.1m.php`<br>`xbar-plugins-main/Network/updatevpnbookpass.1d.sh`<br>`xbar-plugins-main/Network/vpn-next.2s.sh`<br>`xbar-plugins-main/Network/wifi-toggle-by-lid.sh`<br>`xbar-plugins-main/Sports/cricket_bar.1m.php`<br>`xbar-plugins-main/System/Screenshotter.1d.sh`<br>`xbar-plugins-main/System/disable-sleep/disable-sleep.10s.sh`<br>`xbar-plugins-main/System/disable-sleep/install.sh`<br>`xbar-plugins-main/System/disable-sleep/setup.sh`<br>`xbar-plugins-main/System/disable-sleep/sudoers-setup.sh`<br>`xbar-plugins-main/System/disable-sleep/uninstall.sh`<br>`xbar-plugins-main/System/host-switcher.1d.sh`<br>`xbar-plugins-main/System/microphone.sh`<br>`xbar-plugins-main/System/rebootreminder.1h.sh`<br>`xbar-plugins-main/Time/switchtimezones.5s.sh`<br>`xbar-plugins-main/Tools/Slack/slack-team-notifications.1m.js`<br>`xbar-plugins-main/Weather/sunrise-sunset/test_sun.py`<br>`xbar-plugins-main/Weather/typerlc-weather.15m.sh`

**`no:binary/other`** (10)

`xbar-plugins-main/Cryptocurrency/CoinbaseBuy.1m.rkt`<br>`xbar-plugins-main/Cryptocurrency/mempool.space`<br>`xbar-plugins-main/Dev/GitHub/github_work_list.1m.mjs`<br>`xbar-plugins-main/Finance/001-options.1h.go`<br>`xbar-plugins-main/Lifestyle/zoom-avs-status.1s.scpt`<br>`xbar-plugins-main/Network/bandwidth_total.2s.lua`<br>`xbar-plugins-main/Network/checkhosts.1m.go`<br>`xbar-plugins-main/Politics/congress.1h.R`<br>`xbar-plugins-main/Time/beats.1s.lisp`<br>`xbar-plugins-main/Weather/netatmo.5m.go`
## 5 Feature gaps

The support columns read: **ours** from `src/` (see §1), **xbar** from `matryer/xbar-plugins/CONTRIBUTING.md`, **SwiftBar** from `swiftbar/SwiftBar/SwiftBar/MenuBar/MenuLineParameters.swift` and `PluginMetadata.swift`. A dash means that implementation defines no such key.

### 5.1 Parameters

| parameter | ours | xbar | SwiftBar | xbar plugins | SwiftBar plugins | portable (xbar) | portable (SwiftBar) |
|---|---|---|---|---:|---:|---:|---:|
| `param*` | yes | yes | yes | 633 | 14 | 208 | 14 |
| `color` | yes | yes | yes | 301 | 11 | 202 | 10 |
| `href` | yes | yes | yes | 245 | 9 | 204 | 9 |
| `refresh` | yes | yes | yes | 224 | 8 | 106 | 7 |
| `terminal` | yes | yes | yes | 222 | 6 | 73 | 6 |
| `bash` | yes | yes | yes | 221 | 6 | 71 | 6 |
| `size` | yes | yes | yes | 107 | 8 | 68 | 6 |
| `image` | yes | yes | yes | 99 | 4 | 71 | 4 |
| `templateimage` | yes | yes | yes | 75 | 4 | 41 | 3 |
| `font` | yes | yes | yes | 67 | 2 | 42 | 2 |
| `dropdown` | yes | yes | yes | 29 | 3 | 25 | 3 |
| `length` | yes | yes | yes | 28 | 3 | 14 | 3 |
| `alternate` | yes | yes | yes | 27 | 0 | 17 | 0 |
| `trim` | yes | yes | yes | 27 | 0 | 20 | 0 |
| `shell` | yes | yes | yes | 24 | 0 | 11 | 0 |
| `disabled` | yes | yes | — | 15 | 0 | 10 | 0 |
| `sfimage` | **no** | — | yes | 6 | 0 | 0 | 0 |
| `key` | yes | yes | — | 6 | 0 | 1 | 0 |
| `ansi` | yes | yes | yes | 5 | 0 | 3 | 0 |
| `emojize` | yes | yes | yes | 4 | 0 | 3 | 0 |
| `checked` | yes | — | yes | 3 | 0 | 0 | 0 |
| `sfcolor` | yes | — | yes | 2 | 0 | 2 | 0 |
| `shortcut` | yes | — | yes | 1 | 0 | 0 | 0 |
| `tooltip` | yes | — | yes | 1 | 0 | 0 | 0 |

Parameters in the upstream vocabulary that we do not implement: `sfimage` (6 plugins).

`param*` covers the numbered family: 647 plugins emit numbered arguments. Numbers in use: `param0`, `param1`, `param2`, `param3`, `param4`, `param5`, `param6`. We pass `param1`..`paramN` to a `bash=` action in numeric order and ignore `param0`; SwiftBar passes every key with the `param` prefix, `param0` included.

Keys outside both vocabularies, seen in 5 or more plugins (411 distinct altogether). None of them is a line parameter in either upstream implementation: they are plugin-invented keys inside submenu lines, which both hosts ignore. Examples: `scale` (9), `xmrlast` (8), `id` (7), `name` (7), `state` (7), `result` (7), `class` (7), `json` (6), `count` (6), `icon` (5), `currency` (5), `command` (5).

### 5.2 Metadata

| tag | plugins | ours | kind |
|---|---:|---|---|
| `<title>` | 776 | yes | cosmetic |
| `<author>` | 773 | yes | cosmetic |
| `<author.github>` | 767 | yes | cosmetic |
| `<version>` | 761 | yes | cosmetic |
| `<desc>` | 759 | yes | cosmetic |
| `<image>` | 637 | yes | cosmetic |
| `<dependencies>` | 584 | yes | cosmetic |
| `<abouturl>` | 303 | yes | cosmetic |
| `<var>` | 131 | yes | behavioural |
| `<hideRunInTerminal>` | 11 | yes | cosmetic |
| `<hideAbout>` | 9 | yes | cosmetic |
| `<hideLastUpdated>` | 6 | yes | cosmetic |
| `<hideDisablePlugin>` | 5 | yes | cosmetic |
| `<hideSwiftBar>` | 5 | yes | cosmetic |
| `<refreshOnOpen>` | 4 | yes | behavioural |
| `<about>` | 3 | **no** | cosmetic |
| `<category>` | 2 | **no** | cosmetic |
| `<dependancies>` | 2 | **no** | cosmetic |
| `<dependencies.npm>` | 2 | **no** | cosmetic |
| `<environment>` | 2 | yes | behavioural |
| `<refreshTime>` | 2 | **no** | cosmetic |
| `<refresh>` | 1 | **no** | cosmetic |
| `<url>` | 1 | **no** | cosmetic |

Every tag the corpus uses is implemented. The behavioural tags that no plugin in the corpus uses — `type` (streamable), `schedule`, `refreshdelay`, `persistentwebview`, `collapseonclose`, `usetrailingstreamseparator`, `refreshonopen`, `droptypes` — are implemented and simply unused.

### 5.3 Environment

| variable | plugins | ours |
|---|---:|---|
| `$BitBarDarkMode` | 16 | **no** |
| `$BitBar` | 5 | **no** |
| `$SWIFTBAR` | 5 | yes |
| `$XBARDarkMode` | 5 | yes |
| `$SWIFTBAR_PLUGIN_CACHE_PATH` | 4 | yes |
| `$SWIFTBAR_PLUGIN_PATH` | 4 | yes |
| `$SWIFTBAR_PLUGIN_DATA_PATH` | 3 | yes |
| `$XBAR_PLUGINS_DIR` | 3 | **no** |
| `$XBAR` | 2 | **no** |
| `$BitBarVersion` | 1 | **no** |
| `$OSTYPE` | 1 | **no** |
| `$OSVER` | 1 | **no** |
| `$XBAR_DISABLE_SLEEP_DIR` | 1 | **no** |

Not set by us: `$BitBarDarkMode` (16), `$OSTYPE` (1), `$BitBar` (5), `$XBAR` (2), `$BitBarVersion` (1), `$OSVER` (1), `$XBAR_PLUGINS_DIR` (3), `$XBAR_DISABLE_SLEEP_DIR` (1).

### 5.4 Plugin management and lifecycle

| area | state |
|---|---|
| `.swiftbar` bundles | implemented: the entry is the lexicographically first `plugin.*`, and `SWIFTBAR_PLUGIN_PACKAGE_PATH`, `PACKAGE_DIR`, `PACKAGE_LIB_DIR`, `PACKAGE_BIN_DIR`, `PACKAGE_ASSETS_DIR`, `PACKAGE_RESOURCES_DIR` are exported. Not implemented: installing a bundle from the window or from a URL. |
| Binary plugins | not supported as such: metadata is read from the text, so a compiled plugin's `<xbar.*>` tags inside an extended attribute are invisible. The file still runs as a regular file through its shebang or interpreter. |
| Drop types | implemented: `<xbar.droptypes>`/`<swiftbar.droptypes>` parse into a list and `droptypes=` on a line works. |
| Accelerators | implemented: `key=` per line and `shortcut=` as a global hotkey. |
| Ephemeral plugins | implemented: `setephemeralplugin` writes into the session directory. No window equivalent. |
| URL endpoint aliases | SwiftBar documents `name` *or* `plugin` for `refreshplugin`, `enableplugin`, `disableplugin`, `toggleplugin` and `notify` (its README's URL-scheme table); we accept only `?name=` (`src/url.rs:134-139`). No plugin or document in either corpus uses `?plugin=`. |
| Shortcuts plugin type | not applicable: it is macOS app automation with no Linux or Windows analogue. |
| Update checks | not implemented: 0 plugins poll an upstream version feed themselves; the ones that ship a `repository.json` reader are the hosts, not the plugins. |
## 6 Workarounds seen in many plugins

The 25 plugins with the most macOS markers and the 15 with the most workaround patterns were read
(§7 covers a further 95 that were read independently). Every recurring pattern is described once
below, with the plugin count that motivates it and the native answer.

| pattern | detection | xbar | SwiftBar index | examples | what we offer |
|---|---|---|---:|---|---|
| AppleScript for UI or app state | `osascript` | 119 | 0 | `Music/itunes.10s.sh`, `System/microphone.sh`, `Network/NetProfiles.1m.sh` | nothing portable; macOS-only by nature |
| Image embedded as base64 | `base64` plus `image=` | 60 | 1 | `Cryptocurrency/c20.py`, `Music/itunes.10s.sh`, `Dev/claude_code.5m.sh` | `image=` and `templateImage=` take base64 directly; 19 of these still hand-roll it |
| Own state and cache files | `/tmp/`, `$TMPDIR`, `~/Library/Application Support` literals | 53 | 5 | `AWS/profile-changer.1s.sh`, `Dev/claude_code.5m.sh`, `Dev/treeswitch.10s.sh` | `$SWIFTBAR_PLUGIN_DATA_PATH` and `$SWIFTBAR_PLUGIN_CACHE_PATH`; 58 plugins use neither |
| Schedule arithmetic in the script | `date -v`/`date -d`/`date +%`/`crontab` | 46 | 0 | `AWS/awsmonthcost.1h.sh`, `Cryptocurrency/coin-alert.5s.sh`, `Network/bandwidth_primary.1s.sh` | `<swiftbar.schedule>` (cron alternatives); 0 plugins use it, 46 could |
| Pasteboard plumbing | `pbcopy`, `pbpaste` | 34 | 0 | `Dev/ips.30s.sh`, `System/clipboard-history.3s.sh`, `Tools/JsonUtils.1d.sh` | nothing portable |
| Manual truncation | `cut -c`, `substr`, `wc -m` | 27 | 0 | `Cryptocurrency/Bitcoin/btc.5m.sh`, `Cryptocurrency/Ethereum/eth.5m.sh`, `Music/spotctl.10s.sh` | `length=` truncates and adds the tooltip; 31 plugins use it, none of these 27 |
| Version or OS detection | `sw_vers`, `uname -a`, `system_profiler` | 20 | 2 | `Music/musicRating.10s.sh`, `Network/dnscrypt-proxy-switcher.10s.sh`, `System/Battery/watt-meter.20s.py` | `$OS_VERSION_MAJOR/_MINOR/_PATCH`, `$SWIFTBAR_VERSION`; 22 plugins read neither |
| Raw ANSI construction | `\033[` written into output | 13 | 0 | `Dev/podman.5s.sh`, `.test.py`, `Dev/icinga2.24m.py` | `ansi=true`; 11 of these 13 build escapes by hand instead |
| Keychain secrets | `security find-generic-password` | 8 | 0 | `Dev/claude-usage.5m.sh`, `Dev/claude_code.5m.sh`, `Dev/clawdbar.5m.sh` | nothing portable; the portable equivalent is a `<xbar.var>` string |
| Polling loop inside the plugin | `while true`, `sleep` | 1 | 0 | `Dev/openai.30m.sh` | `<xbar.type>streamable` with `~~~` frames |
| Own update check | reading a `repository.json` | 0 | 0 | — | none needed: the hosts read the index, not the plugins |

**The pattern behind the table.** The corpus predates most of the surface we implement: it was
written for BitBar and xbar, where `length=`, `ansi=`, `image=` base64, `$SWIFTBAR_PLUGIN_*_PATH`,
`<xbar.schedule>` and streaming did not exist. So the largest gap is not a missing feature but a
missing *migration*: 193 plugins hand-roll at least one thing the host now does for them
(`base64` imaging 19, state files 58, truncation 27, schedule arithmetic 46, OS detection 22,
ANSI 11 — with overlaps). The only genuine feature gaps left are §5's: `sfimage`, `sfsize`,
`param0`, the BitBar-era variables, and macOS APIs that no portable host can supply.
## 7 Independent read-through

### 7.1 Sample and protocol

The scan reads syntax; it cannot judge whether a plugin's *behaviour* survives our parser, whether a
workaround hides a missing feature, or whether the shell is fragile beyond its command list. So a
fixed sample was read by four independent agents that were given the verdict rules, the implemented
surface and the class table — but **not** the scanner's output.

**How the sample was drawn.** `/tmp/compat/sample.py` groups the scan rows by
`(corpus, features, platform, url_install)`, sorts each group by path, takes every
`max(1, len // 12)`-th entry and keeps at most 12 per group:

| group | plugins | sampled |
|---|---:|---:|
| `xbar` / complete / portable / URL installable | 512 | 12 |
| `xbar` / complete / macOS-only / URL installable | 151 | 12 |
| `xbar` / complete / portable / multi-file | 42 | 12 |
| `xbar` / complete / macOS-only / multi-file | 29 | 12 |
| `xbar` / incomplete / macOS-only / URL installable | 13 | 12 |
| `xbar` / complete / portable / other extension | 8 | 8 |
| `xbar` / incomplete / portable / URL installable | 6 | 6 |
| `swiftbar` / complete / portable / URL installable | 24 | 12 |
| `swiftbar` / complete / macOS-only / URL installable | 4 | 4 |
| `xbar` / incomplete / macOS-only / multi-file | 2 | 2 |
| `swiftbar` / complete / portable / multi-file | 1 | 1 |
| `xbar` / complete / macOS-only / other extension | 1 | 1 |
| **total** | **794** | **95** |

The sample is 95, not the 100–144 the plan estimated, because five groups are smaller than twelve;
it was not padded with hand-picked files. It was drawn **once**, before the corrections of §7.4, and
then held fixed: re-drawing it after the scan changed would have compared the readers against a
different population than the one they read. Every sampled path appears in Appendix C and in
Appendix B.

**Protocol.** Each agent got a contiguous range of the sample (24, 24, 24 and 23 paths), the rules in
full, and the output contract `| path | features | platform | linux | windows | findings |`. It was
told to read the whole file under 200 lines, otherwise the first 200 lines plus every line matching a
parameter or tag pattern, and to derive the verdict from the source alone. `agree-with-scan` was
left empty so the agent could not anchor on an answer it had not seen. No file was unreadable: 95 of
95 produced a verdict.

### 7.2 Agreement

| field | agree | disagree | agreement |
|---|---:|---:|---:|
| `features` | 94 | 1 | 99 % |
| `platform` | 90 | 5 | 95 % |
| `linux` | 87 | 8 | 92 % |
| `windows` | 87 | 8 | 92 % |

The Linux and Windows columns disagree wherever `platform` does (a macOS marker forces both to `no`)
plus the three runtime cases below, so they are not independent evidence.

Every disagreement, with its resolution:

| plugin | field | reader | scan | resolution |
|---|---|---|---|---|
| `System/lock-screen.10h.sh` | features | complete | `E:OSVER` | **Reader was wrong**: the plugin reads `$OSVER`, which belongs to the tracked `OS_*` family and is not set by us. Scan verdict kept. |
| `swiftbar-scripts/System/cpu-temperature.5s.sh` | platform | portable | macos-only | **Scan kept, rule literal**: the only marker is `.app/Contents` in the plugin's install instructions for `smcFanControl.app`, not an executed path. The rule counts a `.app/Contents` reference; the reader judged intent. |
| `swiftbar-scripts/System/fan-speed.5s.sh` | platform | portable | macos-only | Same file family, same resolution: `.app/Contents` inside an instruction. |
| `Dev/Jenkins/jenkins-agent-status.5m.sh` | platform | portable | macos-only | **Scan kept, rule literal**: `~/Library/Application Support/xbar/plugins` appears in a comment. The rule counts the reference; the reader ignored the comment. |
| `Lifestyle/ZoomsToday/zooms-today.1h.sh` | platform | macos-only | portable | **Reader right about the world, scan right about the rule**: the plugin calls `icalBuddy`, a third-party macOS-only tool. It is in the `app` class, which records "needs its own install", not "needs a macOS API", so `platform` stays `portable`. Recorded as a stated limit of the class table. |
| `Network/zerotier-status.1s.py` | platform | macos-only | portable | **Scan was wrong; fixed.** The plugin builds `/usr/bin/osascript -e …` into a string. The scanner missed absolute-path commands and now takes the basename of a token that starts with `/`, `./` or `~/`. |
| `Cryptocurrency/CoinbaseBuy.1m.rkt` | linux/windows | likely | unlikely | **Scan kept**: `racket` is a non-default runtime, which the rule scores `unlikely`. The reader fell through to the last rule because its class table had no entry for racket; the scan now has one. |
| `Network/bandwidth_total.2s.lua` | linux/windows | likely | unlikely | Same as above for `lua`. |
| `Politics/congress.1h.R` | linux/windows | likely | unlikely | Same as above for `Rscript`. |

### 7.3 Notable findings

Across 95 plugins the agents recorded 242 findings: 71 `semantics`, 50 `doc`, 49 `fragile`,
41 `workaround`, 31 `security`. Each finding is in Appendix C; the recurring ones:

**semantics** — behaviour our parser or runner may differ on.

| finding | examples |
|---|---|
| Actions dispatch on `param1`/`param2` against the plugin's own absolute path, captured at startup | `AI/claude-usage-monitor.5m.py`, `Network/nfs.30s.sh`, `Network/NetProfiles.1m.sh` |
| A hard-coded install path (`~/Documents/SwiftBar/Plugins/…`) means every click action breaks when the file lives anywhere else | `Network/NetProfiles.1m.sh` |
| Menu-bar text and side effects interleaved: the toggle runs during refresh (`pmset sleepnow`) | `Network/wifi-toggle-by-lid.sh` |
| Parametrised lines with quoted multi-word values (`param1='show quick entry panel'`) | `Lifestyle/Things/thingstoday.6s.sh` |
| A line whose parameter value would contain the separator is rewritten with `¦` by the plugin itself | `Dev/clickup-my-tasks.5m.py` |

**workaround** — hand-rolled what we already provide: `$SWIFTBAR_PLUGIN_DATA_PATH`/`_CACHE_PATH`
(`AWS/profile-changer.1s.sh`, `Dev/treeswitch.10s.sh`, `Dev/claude_code.5m.sh`), `image=`
(`Music/itunes.10s.sh`, `System/Yubikey.30m.sh`), `length=` (`Music/spotctl.10s.sh`), and the
`XBARDarkMode`/`OS_APPEARANCE` pair read instead of `$BitBarDarkMode`
(`Dev/Gitlab/gitlab_merge_requests.1m.js`).

**fragile** — brittle shell that may fail before our surface matters: parsing `system_profiler`,
`smc`, `ifstat` or `ps` text by column (`System/Battery/battery_cycles.12h.sh`,
`System/fan_speed.5s.js`, `Network/bandwidth_primary.1s.sh`), unquoted `$VAR_INTERFACE`-style
expansions, `sort -f` on locale-dependent data (`Music/music-controls-info.10s.sh`), and
`sed -n 4p`-style fixed-line parsing (`Music/spotctl.10s.sh`).

**security** — 31 findings, all in plugins that ship a credential path: Keychain reads
(`Dev/claude-usage.5m.sh`, `Dev/clawdbar.5m.sh`, `AI/claude-usage-monitor.5m.py`), secrets passed as
`curl -H` arguments so they show in the process list (`Dev/clawdbar.5m.sh`), AppleScript built from
mail headers (`Email/offlineimap-notification.1s.py`), an installer that documents
`curl … | bash` (`System/disable-sleep/uninstall.sh`), `npm install -g` at refresh time
(`Dev/GitHub/github_work_list.1m.mjs`), and a NOPASSWD sudoers rule installed by the plugin itself
(`System/disable-sleep/disable-sleep.10s.sh`).

**doc** — metadata that lies: `<xbar.dependencies>` naming `python` while the shebang is `python3`
(`Time/timetable.1m.py`), omitting the tool the script actually needs 40 times
(`Lifestyle/ZoomsToday/zooms-today.1h.sh` → `icalBuddy`, `Music/spotctl.10s.sh` → `spotctl`), or
listing `python` for a script that shells out to `system_profiler`
(`swiftbar-scripts/System/Battery/watt-meter.20s.py`). Two files are not menubar plugins at all:
`System/disable-sleep/setup.sh` and `uninstall.sh` are installers driven by `$XBAR_PLUGINS_DIR`.

### 7.4 Corrections the read-through forced

The readers found eleven marker classes the first scan missed. Each was fixed in the scanner and the
whole corpus re-scanned; the numbers in §2–§6 are the re-run's.

| correction | evidence | effect on the numbers |
|---|---|---|
| Environment variables read through code (`os.getenv("BitBarDarkMode")`, `process.env.X`, `os.environ["X"]`), not only `$X` | `swiftbar-scripts/Time/shiftstats.30s.py:44` | `features: incomplete` 24 → 35 rows |
| `racket`, `lua`, `Rscript`, `clisp`, `lisp`, `gorun` are runtimes; `python` is Python 2 | `Cryptocurrency/CoinbaseBuy.1m.rkt`, `Network/bandwidth_total.2s.lua`, `Politics/congress.1h.R` | 51 rows moved from `likely` to `unlikely` (47 with a `python` shebang, 4 with one of the other interpreters) |
| `vm_stat`, `ioreg`, `scutil`, `airport`, `afplay`, `dscacheutil`, `chflags`, `hdiutil`, `spctl`, `codesign`, `nvram`, `systemsetup`, `md5` are macOS-only commands | `System/memusage.5s.py` (`vm_stat`) | macOS-only 211 → 238 rows for this correction alone (193 before the read-through) |
| `smc`, `ifstat`, `icalBuddy`, `lpass`, `oathtool`, `ccusage`, `gorun` are third-party apps, not macOS API | `System/fan_speed.5s.js`, `System/secure-totp.sh` | recorded as `app` dependencies instead of unknown names |
| A command at an absolute path (`/usr/bin/osascript`, `/usr/local/bin/smc`) is a command | `Network/zerotier-status.1s.py` | `zerotier-status` became macOS-only |
| A `bash=`/`shell=` click action that names a known command counts as an invocation | `System/downloads.1h.sh` (`bash=/usr/bin/open`) | 49 rows now name the program their click action runs |
| A heredoc holding a generated script contributes the known commands it names | `AWS/profile-changer.1s.sh` (writes a helper that calls `osascript`) | `profile-changer` became macOS-only |
| Commands at the first token after `which`, `hash`, `type`; `$(`-nested and backtick-nested commands | `System/secure-totp.sh` (`which oathtool`) | `oathtool` recorded |
| Multi-line quoted bodies (AppleScript) and comments must not be read as commands | `Music/itunes.10s.sh`, `Network/openvpn.5m.sh` | removed ~19 false macOS markers (`tell`, `end`, `length`, locale strings) |
| Shell functions and assignments are not commands | `System/secure-totp.sh`, `AWS/sqs-status.1m.sh` | removed about 400 spurious names |
| Parameter keys are lower-cased before the vocabulary check | `templateImage=` (83 plugins) | 0 verdict changes, large count change in §5.1 |
| A sibling-file dependency requires a real reference outside comments, and never the plugin's own name | `AWS/ec2-start-stop.1h.sh` mentions `chmod +x ec2-start-stop.1h.sh` in its header | multi-file 74 → 32 rows, URL-installable 710 → 752 |

**What was not fixed, and why.** A parameter written with spaces around `=` (`| href = <url>` in
`swiftbar-scripts/Web/HackerNews/hn_front.120m.py`) is not counted by the scan. Our parser does
accept it (`src/parse.rs:212-225` accepts whitespace before `=`), so the only effect is that this
plugin's `href` is missing from §5.1's counts, never from a verdict. Commands reached through a
variable (`$oathtool` before the fix, `$lpass`), parameters built by concatenation
(`addimage="image="$(cat …)`), and parameters emitted by a helper library (`bitbaR`,
`@sindresorhus/xbar`) remain invisible to a text scan; the readers flagged 14 such plugins and every
key they emit is implemented, so no verdict changes.
## 8 Recommendations

Ranked by the number of plugins the change would move. Nothing here was implemented: this is input
for a later decision.

| # | change | plugins | why it matters |
|---|---:|---:|---|
| 1 | Document and, where cheap, provide the BitBar-era environment: `$BitBar`, `$BitBarDarkMode`, `$BitBarVersion`, `$XBAR`, `$XBAR_PLUGINS_DIR`, `$XBAR_DISABLE_SLEEP_DIR`, `$OSTYPE`, `$OSVER` | 29 | The single largest source of `features: incomplete`. `$BitBarDarkMode` alone accounts for 16 rows; `$OSTYPE`/`$OSVER` are shell/OS facts we can supply without a macOS dependency (`uname`, `$OS_VERSION_*`). `$BitBar` is a one-line marker variable whose absence makes the `is_bitbar.sh` tutorial plugin print "not running in BitBar". |
| 2 | Advertise the native shortcuts that already exist: `$SWIFTBAR_PLUGIN_DATA_PATH`/`_CACHE_PATH`, `<xbar.schedule>`, `length=`, `image=` base64, `ansi=`, `$OS_VERSION_*` | 193 | 58 plugins keep state in `/tmp` or `~/Library`, 46 do their own date arithmetic, 27 truncate with `cut -c`, 19 embed images by hand, 22 sniff the OS, 11 build ANSI escapes. None of them can discover the feature today; the corpus was written before it existed. This is documentation and examples, not code. |
| 3 | `sfimage` (and `sfsize`) with a portable substitution | 6 | 6 plugins put an SF Symbol on a line; Phosphor names already ship (`src/icons.rs:211-219`), so a name map would render most of them. `sfsize` has 0 users in either corpus. |
| 4 | A URL form that can place a bundle, or fetch a plugin's siblings | 32 | 32 plugins (4 %) read a sibling file — a `.sh`, a `.png`, a `plugin.*` bundle — so no single-URL install reproduces them. Today the window's add action rejects a directory for the same reason. |
| 5 | `param0` | 1 | SwiftBar passes every key with the `param` prefix; we drop `param0`, so a plugin whose first argument is `param0` loses it. 1 plugin in the corpus, but the fix is a filter change in `src/model.rs`. |
| 6 | `?plugin=` as an alias for `?name=` on the plugin verbs | 0 | SwiftBar accepts both. No plugin or document in either corpus uses `?plugin=`, so this is documentation parity only — worth doing when the docs are touched, not on its own. |

**What not to add.** `<xbar.type>streamable`, `<xbar.schedule>`, `persistentwebview`,
`collapseonclose`, `usetrailingstreamseparator` and `refreshonopen` are implemented and used by 0
plugins each; streaming frames (`~~~`) appear in 1 plugin. There is no evidence of demand for more
surface there. macOS-only commands (`osascript`, `pbcopy`, `defaults`, `networksetup`, `pmset`,
`security`, `system_profiler`) account for 238 rows and cannot be emulated on Linux or Windows:
that is a platform limit, not a gap, and §3.3 already says `no` for those rows.
## Appendix A — scanner

```python
#!/usr/bin/env python3
"""Static scanner for the xbar and SwiftBar plugin corpora.

Reads source text only. It never executes a corpus file, never installs
anything and never follows a URL a plugin prints.
"""

import json
import os
import re
from collections import Counter

ROOT = os.path.dirname(os.path.abspath(__file__))
CORPORA = [
    ("xbar-plugins-main", "xbar"),
    ("swiftbar-scripts", "swiftbar"),
]
SKIP_DIRS = {".github", "tools", "node_modules"}
IMAGE_EXTS = {"png", "jpg", "jpeg", "gif", "svg", "icns", "webp"}
PLUGIN_EXTS = "sh bash zsh py rb js ts mjs pl php swift go lua rkt scpt R lisp space".split()
NON_PLUGIN_EXTS = {"b64", "jshintrc", "python-version", "version", "lock", "toml", "yml",
                   "yaml", "txt", "md", "gitignore", "gitattributes", "nix", "cfg", "ini"}
URL_NAME_EXTS = set("sh bash zsh py rb js ts pl php swift".split())
MAX_URL_BYTES = 1024 * 1024

TAG_RE = re.compile(r"<((?:xbar|swiftbar|trayscripter)\.([A-Za-z0-9.]+))>")
ENV_RE = re.compile(r"\$((?:SWIFTBAR|XBAR|BitBar|OS|TRAYSCRIPTER|PACKAGE)[A-Za-z0-9_]*)")
DQUOTE_ENV_RE = re.compile(r"\$\{((?:SWIFTBAR|XBAR|BitBar|OS|TRAYSCRIPTER|PACKAGE)[A-Za-z0-9_]*)(?=[:}])")
SHELL_VARS = {"ifs", "path", "home", "lang", "ps1", "pwd", "tmpdir", "term", "editor",
              "display", "ld_library_path", "ostype", "osver", "shell"}
CODE_ENV_RE = re.compile(
    r"(?:getenv\(\s*[\"']|process\.env\.|ENV\[\s*[\"']|os\.environ\[\s*[\"'])"
    r"((?:SWIFTBAR|XBAR|BitBar|OS|TRAYSCRIPTER|PACKAGE)[A-Za-z0-9_]*)")
PARAM_RE = re.compile(r"\b([A-Za-z][A-Za-z0-9]{1,20})=")
KEYWORD_CMD_RE = re.compile(r"(?:^|[;&|(]|\|\||&&|\bthen\b|\bdo\b|\belse\b|\{)\s*([A-Za-z][A-Za-z0-9._-]*)")

IMPLEMENTED_TAGS = set("""title version author author.github desc image dependencies
abouturl droptypes schedule type hideabout hideruninterminal hidelastupdated
hidedisableplugin hideswiftbar environment runinbash refreshonopen refreshdelay
collapseonclose persistentwebview usetrailingstreamseparator alwaysvisible var""".split())

BEHAVIOURAL_TAGS = set("""type schedule environment runinbash refreshonopen refreshdelay
collapseonclose persistentwebview usetrailingstreamseparator alwaysvisible var
droptypes""".split())

# Line/notification parameters: the keys the renderer and the action layer read.
PARAM_VOCAB = set("""href bash shell stdin refresh terminal webview webvieww webviewh zoom
image templateimage color sfcolor sfcolor2 sfcolor3 sfcolor4 sfcolor5 sfcolor6
sfcolor7 sfcolor8 sfcolor9 font size sfsize md ansi emojize symbolize length trim
dropdown alternate checked tooltip badge sfimage sfconfig sfvalue shortcut key fold
disabled alwaysvisible droptypes""".split())

IMPLEMENTED_PARAMS = set("""href bash shell stdin refresh terminal webview webvieww zoom
image templateimage color sfcolor font size md ansi emojize symbolize length trim
dropdown alternate checked tooltip badge sfconfig sfvalue shortcut key fold disabled
alwaysvisible droptypes""".split())

IMPLEMENTED_ENV = set("""SWIFTBAR SWIFTBAR_VERSION SWIFTBAR_BUILD SWIFTBAR_PLUGINS_PATH
SWIFTBAR_PLUGIN_PATH SWIFTBAR_PLUGIN_CACHE_PATH SWIFTBAR_PLUGIN_DATA_PATH
SWIFTBAR_PLUGIN_REFRESH_REASON SWIFTBAR_LAUNCH_TIME OS_APPEARANCE OS_VERSION_MAJOR
OS_VERSION_MINOR OS_VERSION_PATCH OS_LAST_SLEEP_TIME OS_LAST_WAKE_TIME XBARDarkMode
TRAYSCRIPTER TRAYSCRIPTER_VERSION SWIFTBAR_PLUGIN_PACKAGE_PATH PACKAGE_DIR
PACKAGE_LIB_DIR PACKAGE_BIN_DIR PACKAGE_ASSETS_DIR PACKAGE_RESOURCES_DIR""".split())

BUILTINS = set("""if for while case esac do done then else elif fi in function return
local export readonly shift test [ [[ ] ]} { } ! echo printf cd read set unset source
. eval exec exit trap umask wait true false :
break continue times kill getopts type command builtin hash alias unalias
declare typeset let shopt enable caller pushd popd dirs jobs fg bg disown select""".split())

CLASSES = [
    ("runtime", """python python2 python3 ruby perl php node deno bun go swift java
osascript pwsh powershell bash zsh fish racket lua Rscript R clisp lisp gorun""".split()),
    ("posix", """awk gawk mawk sed grep egrep fgrep cut tr sort uniq head tail find
xargs wc date cat ls cp mv rm mkdir touch chmod chown ln readlink dirname basename
stat printf echo sleep env bc dc od xxd base64 md5sum sha256sum shasum tar gzip
gunzip unzip ssh scp rsync diff patch""".split()),
    ("network", """curl wget nc socat telnet dig nslookup host ping traceroute
openssl jq yq xmlstarlet""".split()),
    ("macos", """osascript defaults pbcopy pbpaste plutil PlistBuddy security mdfind
mdls system_profiler networksetup softwareupdate sw_vers launchctl diskutil pmset
caffeinate cscreen screencapture say open xattr arch vm_stat ioreg scutil airport afplay dscacheutil
chflags hdiutil spctl codesign nvram systemsetup md5""".split()),
    ("linux", """xdg-open notify-send pactl nmcli iw sensors systemctl loginctl upower
apt dnf pacman zypper snap flatpak""".split()),
    ("windows", """powershell pwsh cmd regsc taskkill where""".split()),
    ("app", """brew docker podman kubectl helm terraform aws gcloud az git gh ffmpeg
convert magick yabai skhd blueutil mpc mpd playerctl spotify-tui timer bandwhich
speedtest-cli smc ifstat icalBuddy gorun lpass oathtool ccusage""".split()),
]
CLASS_OF = {name: cls for cls, names in CLASSES for name in names}

MACOS_PATHS = [re.compile(p) for p in (r"/Applications/", r"~/Library/", r"\.app/Contents")]
MACOS_BSD_FLAGS = [
    re.compile(r"\bdate\s+-[vj]\b"),
    re.compile(r"sed\s+-i\s+''"),
    re.compile(r"\bstat\s+-f\b"),
    re.compile(r"\bmd5\s+-q\b"),
]
MULTI_FILE_MARKERS = [
    re.compile(r"\$\(dirname"),
    re.compile(r"\$\{0%/\*\}"),
    re.compile(r"BASH_SOURCE"),
    re.compile(r"\$0:h"),
]
SIBLING_PATH_RE = re.compile(
    r"(?:\./|\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?/)([A-Za-z0-9_.-]+\.(?:sh|py|pl|png|json|rb|js))\b")
NON_PLUGIN_DIRS = {"HOME", "TMPDIR", "PWD", "OLDPWD", "XDG_CONFIG_HOME", "XDG_CACHE_HOME",
                   "XDG_DATA_HOME", "XDG_RUNTIME_DIR"}
SIBLING_RE = re.compile(r"(?:\./)?([A-Za-z0-9_.-]+\.(?:sh|py|pl|png|json|rb|js))\b")
INTERPRETER_RUNTIME = {
    "python": "python", "python2": "python2", "python3": "python3", "ruby": "ruby",
    "perl": "perl", "php": "php", "node": "node", "deno": "deno", "bun": "bun",
    "go": "go", "swift": "swift", "java": "java", "osascript": "osascript",
    "pwsh": "pwsh", "powershell": "powershell", "bash": "bash", "zsh": "zsh",
    "fish": "fish", "sh": "sh",
}
INTERPRETER_ALIASES = {"Rscript": "R", "clisp": "lisp", "gorun": "go", "nodejs": "node",
                       "python": "python", "ipy": "python"}
EXT_RUNTIME = {"sh": "sh", "bash": "bash", "zsh": "zsh", "py": "python3", "rb": "ruby",
               "pl": "perl", "php": "php", "js": "node", "mjs": "node", "ts": "node",
               "swift": "swift", "go": "go", "lua": "lua", "rkt": "racket", "scpt": "osascript",
               "R": "R", "lisp": "lisp"}
DEFAULT_RUNTIME = {"sh", "bash", "zsh", "python3"}
NON_PORTABLE_RUNTIME = {"python", "python2", "ruby", "swift", "java", "php", "node", "deno", "bun",
                        "go", "osascript", "pwsh", "powershell", "fish"}


def is_plugin_file(path, name):
    ext = name.rsplit(".", 1)[-1].lower() if "." in name else ""
    if ext in IMAGE_EXTS or ext in NON_PLUGIN_EXTS:
        return None
    try:
        with open(path, "rb") as handle:
            head = handle.read(64)
    except OSError:
        return None
    if ext in PLUGIN_EXTS or head.startswith(b"#!"):
        return ext
    return None


def walk():
    """Yield (repo_label, corpus_label, relpath, abspath, ext)."""
    for dirname, label in CORPORA:
        base = os.path.join(ROOT, dirname)
        for root, dirs, files in os.walk(base):
            dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
            for name in sorted(files):
                path = os.path.join(root, name)
                if os.path.islink(path) or not os.path.isfile(path):
                    continue
                if name == "repository.json":
                    continue
                ext = is_plugin_file(path, name)
                if ext is None:
                    continue
                rel = os.path.relpath(path, base)
                yield f"{dirname}/{rel}", label, rel, path, ext


def heredoc_lines(lines):
    """Mark the line indexes that sit inside a shell heredoc body."""
    inside = {}
    terminator = None
    for index, line in enumerate(lines):
        if terminator is not None:
            if line.strip() == terminator:
                inside[index] = True
                terminator = None
            else:
                inside[index] = True
            continue
        match = re.search(r"<<-?\s*['\"]?([A-Za-z_][A-Za-z0-9_]*)['\"]?", line)
        if match:
            terminator = match.group(1)
    return inside


def line_parameters(lines, shellish):
    """Collect parameter keys that sit on an output line.

    A key counts when its line is an output line: it carries a ``|`` separator,
    or it is a printf/echo/print argument. Keys inside a heredoc body count too,
    because that body is the output. Unknown keys are collected only from lines
    that visibly emit a menu line, so shell and interpreter assignments inside a
    heredoc do not masquerade as parameters.
    """
    found = Counter()
    unknown = Counter()
    heredoc = heredoc_lines(lines) if shellish else {}
    for index, line in enumerate(lines):
        stripped = line.lstrip()
        if stripped.startswith("#"):
            continue
        visible = (
            "|" in line
            or re.match(r"\s*(printf|echo|print|say|puts)\b", line) is not None
        )
        if not (visible or index in heredoc):
            continue
        for match in PARAM_RE.finditer(line):
            key = match.group(1).lower()
            if re.match(r"^param[0-9]+$", key):
                found["param*"] += 1
                found[key] += 1
                continue
            if key in PARAM_VOCAB:
                found[key] += 1
            elif visible and key not in SHELL_VARS:
                unknown[key] += 1
    return found, unknown


SHELL_WRAPPERS = {"sudo", "env", "nohup", "time", "xargs", "command", "exec", "watch",
                  "nice", "stdbuf", "doas", "setsid", "xcrun", "which", "hash", "type"}
ASSIGNMENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=")
WORD = re.compile(r"^[A-Za-z][A-Za-z0-9._-]*$")
CODEXEC = re.compile(r"(?:subprocess\.(?:run|Popen|call|check_output|check_call)|os\.system|os\.popen|IO\.popen|shell_exec|passthru|child_process\.(?:exec|spawn|execSync|spawnSync)|execSync|spawnSync|system2?\(|%x\{|`)([^\n]{0,300})")
QUOTED = re.compile(r"""["'`]([A-Za-z][A-Za-z0-9._-]*)["'`]""")
SUBST = re.compile(r"\$\(([^()]*)")
BACKTICK = re.compile(r"`([^`]*)`")
RE_FUNCTION = re.compile(r"^\s*(?:function\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{|(?:function\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\(\))", re.M)
LEADING_KEYWORDS = {"if", "then", "else", "elif", "while", "until", "do"}
NOISE_KEYWORDS = {"def", "class", "import", "from", "except", "try", "return", "elif",
                  "lambda", "yield", "async", "await", "tell", "repeat", "end", "not", "and",
                  "or", "is", "in", "null", "none", "print", "puts", "require", "let", "var",
                  "const", "function", "raise", "pass", "elif", "elsif", "unless", "fi"}
TRAILING_KEYWORDS = {"done", "fi", "esac", "then", "else", "do", "in"}


FILENAME_EXTS = {"sh", "py", "rb", "js", "mjs", "ts", "pl", "php", "png", "jpg", "json",
                 "txt", "md", "log", "lock", "yml", "yaml", "conf", "cfg", "ini", "toml", "b64"}


def token_name(token):
    """The executable name a command token denotes, or None."""
    token = token.strip("\"'")
    if token.startswith(("/", "./", "../", "~/")):
        token = os.path.basename(token)
    if not WORD.match(token) or len(token) < 2:
        return None
    if token not in CLASS_OF:
        if token.rsplit(".", 1)[-1].lower() in FILENAME_EXTS:
            return None
        if any(char.isupper() for char in token):
            return None
    return token


def split_segments(line):
    """Split a shell line on unquoted separators."""
    segments, buf, quote, index = [], [], None, 0
    while index < len(line):
        char = line[index]
        if quote:
            buf.append(char)
            if char == "\\" and quote == '"' and index + 1 < len(line):
                buf.append(line[index + 1])
                index += 2
                continue
            if char == quote:
                quote = None
            index += 1
            continue
        if char in "\"'`":
            quote = char
            buf.append(char)
            index += 1
            continue
        if char == "\\" and index + 1 < len(line):
            buf.append(char)
            buf.append(line[index + 1])
            index += 2
            continue
        if char == ";":
            segments.append("".join(buf))
            buf = []
            index += 1
            continue
        if char == "|":
            segments.append("".join(buf))
            buf = []
            index += 2 if line[index:index + 2] == "||" else 1
            continue
        if char == "&" and line[index:index + 2] == "&&":
            segments.append("".join(buf))
            buf = []
            index += 2
            continue
        if char == "!" and (index + 1 >= len(line) or line[index + 1] in " \t"):
            segments.append("".join(buf))
            buf = []
            index += 1
            continue
        buf.append(char)
        index += 1
    segments.append("".join(buf))
    return segments


def shell_commands(line, depth=0):
    """Command-position names in one shell line."""
    found = set()
    if depth > 3:
        return found
    for match in SUBST.finditer(line):
        found |= shell_commands(match.group(1), depth + 1)
    for match in BACKTICK.finditer(line):
        found |= shell_commands(match.group(1), depth + 1)
    for segment in split_segments(line):
        segment = segment.strip().lstrip("( {").strip()
        if not segment:
            continue
        if ASSIGNMENT.match(segment):
            continue
        tokens = segment.split()
        while tokens:
            token = tokens[0]
            if token in LEADING_KEYWORDS:
                tokens.pop(0)
                continue
            if token == "for" and len(tokens) > 2:
                tokens = tokens[3:] if tokens[2] == "in" else tokens[2:]
                continue
            if token == "case" and len(tokens) > 2:
                tokens = tokens[3:]
                continue
            if token == "while" and len(tokens) > 1 and tokens[1] == "read":
                tokens = tokens[3:]
                continue
            break
        if not tokens:
            continue
        name = token_name(tokens[0])
        if not name:
            continue
        found.add(name)
        while name in SHELL_WRAPPERS and len(tokens) > 1:
            tokens = tokens[1:]
            while tokens and (tokens[0].startswith("-") or ASSIGNMENT.match(tokens[0])):
                tokens = tokens[1:]
            if not tokens:
                break
            name = token_name(tokens[0])
            if not name:
                break
            found.add(name)
    found -= TRAILING_KEYWORDS
    found -= SHELL_WRAPPERS
    found -= NOISE_KEYWORDS
    return found


def quote_state(line, state):
    """Track the quote a line ends in, so a multi-line string stays data."""
    index = 0
    while index < len(line):
        char = line[index]
        if state:
            if char == "\\" and state == '"' and index + 1 < len(line):
                index += 2
                continue
            if char == state:
                state = None
            index += 1
            continue
        if char in "\"'`":
            state = char
        index += 1
    return state


def strip_comment(line, state):
    """Cut a shell comment, so an apostrophe inside it cannot open a string."""
    if state:
        return line
    index = 0
    while index < len(line):
        char = line[index]
        if char in "\"'`":
            closing = line.find(char, index + 1)
            if closing < 0:
                return line
            index = closing + 1
            continue
        if char == "#" and (index == 0 or line[index - 1] in " \t"):
            return line[:index]
        index += 1
    return line


ACTION_CMD_RE = re.compile(r"""\b(?:bash|shell)=(["']?)([^\s"']+)\1""")


def action_commands(text):
    """Commands named by a ``bash=``/``shell=`` click action."""
    found = set()
    for match in ACTION_CMD_RE.finditer(text):
        name = os.path.basename(match.group(2).strip("\"'"))
        if name in CLASS_OF:
            found.add(name)
    return found


def without_comments(text, shellish):
    """The source with whole-line comments removed, so prose cannot fake a dependency."""
    if not shellish:
        return "\n".join(line for line in text.splitlines()
                         if not line.lstrip().startswith(("#", "//", "--", ";")))
    kept = []
    state = None
    for line in text.splitlines():
        inside = state is not None
        if not inside:
            line = strip_comment(line, state)
        state = quote_state(line, state)
        kept.append(line)
    return "\n".join(kept)


def commands_in(text, ext, interpreter):
    """Command-position names: shell lines for shell files, exec calls for code files."""
    shellish = interpreter in ("sh", "bash", "zsh", "fish") or ext in ("sh", "bash", "zsh")
    found = set()
    lines = text.splitlines()
    if shellish:
        skip = heredoc_lines(lines)
        state = None
        for index, line in enumerate(lines):
            inside = state is not None
            if not inside:
                line = strip_comment(line, state)
            state = quote_state(line, state)
            if inside:
                continue
            if index in skip:
                # A heredoc body is generated code or data: only names the class
                # table knows are trusted there, so a script written to disk still
                # names the tools it runs while prose cannot invent one.
                found |= {name for name in shell_commands(line) if name in CLASS_OF}
                continue
            stripped = line.strip()
            if not stripped or stripped.startswith("#"):
                continue
            found |= shell_commands(line)
        found -= {name for pair in RE_FUNCTION.findall(text) for name in pair if name}
    else:
        for line in lines:
            stripped = line.strip()
            if stripped.startswith("#") or stripped.startswith("//"):
                continue
            for match in CODEXEC.finditer(line):
                for quoted in QUOTED.finditer(match.group(1)):
                    before = match.group(1)[max(0, quoted.start() - 10):quoted.start()]
                    if before.endswith(("require(", "import ", "import(")):
                        continue
                    found.add(quoted.group(1))
                found |= shell_commands(match.group(1))
        for quoted in re.finditer(r"""["'`]([A-Za-z][A-Za-z0-9._-]*)\s[^"'`\n]{0,200}["'`]""", text):
            name = quoted.group(1)
            if name in CLASS_OF:
                found.add(name)
    found |= action_commands(text)
    found -= BUILTINS
    return found


def external_software(text, ext, interpreter):
    names = commands_in(text, ext, interpreter)
    out = Counter()
    runtime = set()
    app = set()
    for name in names:
        cls = CLASS_OF.get(name, "other")
        out[name] = 1
        if cls == "runtime":
            runtime.add(name)
        elif cls == "app":
            app.add(name)
    if interpreter:
        runtime.add(interpreter)
    return out, runtime, app


def platform_guess(macos_markers, linux_markers, windows_markers, runtimes, text):
    def one(platform):
        if macos_markers:
            return "no"
        if platform == "linux":
            if linux_markers:
                return "likely"
            if windows_markers:
                return "unlikely"
        else:
            if windows_markers:
                return "likely"
            if linux_markers:
                return "unlikely"
        if runtimes - DEFAULT_RUNTIME:
            return "unlikely"
        if "python3" in runtimes or "python" in runtimes:
            return "likely"
        if any(pattern.search(text) for pattern in MACOS_BSD_FLAGS):
            return "unlikely"
        return "likely"

    return one("linux"), one("windows")


def url_installability(path, ext, multi_file):
    size = os.path.getsize(path)
    if multi_file:
        return "no:multi-file"
    if size > MAX_URL_BYTES:
        return "no:too-large"
    if ext not in URL_NAME_EXTS:
        return "no:binary/other"
    return "yes"


def patterns_of(text):
    hits = {}
    def has(name, pattern):
        if re.search(pattern, text):
            hits[name] = True
    has("osascript", r"osascript")
    has("pasteboard", r"\bpb(copy|paste)\b")
    has("keychain", r"security find-generic-password")
    has("base64_image", r"base64")
    has("ansi_raw", r"\\033\[|\\\\x1b|\\e\[")
    has("manual_truncate", r"\bcut -c\b|\bsubstr\b|\bwc -m\b")
    has("state_files", r"/tmp/|\$TMPDIR|~/Library/Application Support")
    has("polling", r"while true|while :")
    has("os_detect", r"sw_vers|\buname -a\b|system_profiler")
    has("schedule_math", r"\bcrontab\b|\bdate -v|\bdate -d\b|date \+%")
    has("update_check", r"repository\.json")
    return hits


def analyse(full, label, rel, path, ext):
    with open(path, "r", encoding="utf-8", errors="replace") as handle:
        text = handle.read()
    lines = text.splitlines()
    shebang = lines[0] if lines and lines[0].startswith("#!") else ""
    interpreter = ""
    if shebang:
        parts = shebang[2:].split()
        while parts and (os.path.basename(parts[0]) == "env" or parts[0].startswith("-")
                         or re.match(r"^[A-Za-z_][A-Za-z0-9_]*=", parts[0])):
            parts.pop(0)
        while parts and parts[0].startswith("-"):
            parts.pop(0)
        if parts:
            interpreter = os.path.basename(parts[0]).strip("\"'")
    if interpreter.startswith("python3"):
        interpreter = "python3"
    interpreter = INTERPRETER_ALIASES.get(interpreter, interpreter)
    if not interpreter:
        interpreter = EXT_RUNTIME.get(ext, "")

    tags = sorted({match.group(2) for match in TAG_RE.finditer(text)})
    tags_missing = [tag for tag in tags if tag.lower() not in IMPLEMENTED_TAGS]
    behavioural_missing = [tag for tag in tags_missing if tag.lower() in BEHAVIOURAL_TAGS]
    cosmetic_gaps = [tag for tag in tags_missing if tag.lower() not in BEHAVIOURAL_TAGS]

    params, unknown = line_parameters(lines, ext in ("sh", "bash", "zsh", "") or bool(shebang))
    params_used = sorted(params)
    params_missing = [
        key for key in params_used
        if key in PARAM_VOCAB and key not in IMPLEMENTED_PARAMS
    ]
    unknown_params = sorted(unknown)
    param_numbers = sorted({key for key in params_used if re.match(r"^param[0-9]+$", key)})

    env_used = sorted({match.group(1) for match in ENV_RE.finditer(text)}
                      | {match.group(1) for match in DQUOTE_ENV_RE.finditer(text)}
                      | {match.group(1) for match in CODE_ENV_RE.finditer(text)})
    env_missing = [name for name in env_used if name not in IMPLEMENTED_ENV]

    cmds, runtimes, apps = external_software(text, ext, interpreter)
    macos_markers = sorted(
        name for name in cmds if CLASS_OF.get(name) == "macos"
    ) + sorted(
        marker for marker in ("/Applications/", "~/Library/", ".app/Contents")
        if marker in text
    )
    linux_markers = sorted(name for name in cmds if CLASS_OF.get(name) == "linux")
    windows_markers = sorted(name for name in cmds if CLASS_OF.get(name) == "windows")

    code_text = without_comments(text, ext in ("sh", "bash", "zsh", "") or bool(shebang))
    multi_file = any(pattern.search(code_text) for pattern in MULTI_FILE_MARKERS)
    if not multi_file:
        for match in SIBLING_PATH_RE.finditer(code_text):
            variable, name = match.group(1), match.group(2)
            if name == os.path.basename(path):
                continue
            if variable and (variable in NON_PLUGIN_DIRS
                             or variable.startswith(("SWIFTBAR_", "OS_", "PACKAGE_"))):
                continue
            parent = os.path.dirname(path)
            if variable is None or os.path.exists(os.path.join(parent, name)):
                multi_file = True
                break
    if not multi_file:
        for match in SIBLING_RE.finditer(code_text):
            sibling = match.group(1)
            if sibling.startswith("plugin.") or sibling == os.path.basename(path):
                continue
            prefix = text[max(0, match.start() - 8):match.start()]
            if "://" in prefix or prefix.endswith("/") and "://" in text[max(0, match.start() - 40):match.start()]:
                continue
            parent = os.path.dirname(path)
            if os.path.exists(os.path.join(parent, sibling)):
                multi_file = True
                break

    linux, windows = platform_guess(macos_markers, linux_markers, windows_markers,
                                    runtimes, text)
    platform = "macos-only" if macos_markers else "portable"

    reasons = []
    reasons += [f"P:{key}" for key in params_missing]
    reasons += [f"T:{tag}" for tag in behavioural_missing]
    reasons += [f"E:{name}" for name in env_missing]
    reasons += [f"M:{name}" for name in macos_markers]
    reasons += [f"R:{name}" for name in sorted(runtimes - DEFAULT_RUNTIME)]
    features = "incomplete" if (params_missing or behavioural_missing or env_missing) else "complete"

    title_match = re.search(r"<(?:xbar|swiftbar)\.title>(.*?)</", text)
    title = title_match.group(1).strip() if title_match else os.path.basename(rel).rsplit(".", 1)[0]

    inst = url_installability(path, ext, multi_file)

    return {
        "repo": full.split("/", 1)[0],
        "corpus": label,
        "path": full,
        "rel": rel,
        "title": title,
        "interpreter": interpreter or (ext if ext else "none"),
        "ext": ext,
        "size": os.path.getsize(path),
        "tags_used": tags,
        "tags_missing": tags_missing,
        "behavioural_missing": behavioural_missing,
        "cosmetic_gaps": cosmetic_gaps,
        "params_used": params_used,
        "params_missing": params_missing,
        "unknown_params": unknown_params,
        "param_numbers": param_numbers,
        "env_used": env_used,
        "env_missing": env_missing,
        "commands": dict(sorted(cmds.items())),
        "deps_runtime": sorted(runtimes),
        "deps_app": sorted(apps),
        "platform": platform,
        "macos_markers": macos_markers,
        "linux_markers": linux_markers,
        "windows_markers": windows_markers,
        "linux": linux,
        "windows": windows,
        "multi_file": multi_file,
        "url_install": inst,
        "features": features,
        "reasons": reasons,
        "patterns": patterns_of(text),
    }


def main():
    rows = []
    walked = 0
    for full, label, rel, path, ext in walk():
        walked += 1
        rows.append(analyse(full, label, rel, path, ext))

    # Map the SwiftBar repository index onto the scripts it lists.
    sb_map = {"exact": [], "moved": {}}
    map_path = os.path.join(ROOT, "sb_map.json")
    if os.path.exists(map_path):
        with open(map_path) as handle:
            sb_map = json.load(handle)
    listed = set()
    for rel in sb_map["exact"]:
        listed.add(f"xbar-plugins-main/{rel}")
    for _src, dest in sb_map["moved"].items():
        for candidate in dest.splitlines():
            candidate = candidate.strip()
            if candidate:
                listed.add(candidate)
    for rel in sb_map.get("swiftbar_only", []):
        listed.add(f"swiftbar-scripts/{rel}")
    for row in rows:
        row["swiftbar_listed"] = row["path"] in listed
        row["xbar_listed"] = row["corpus"] == "xbar"

    out = {"generated_from": {"xbar": open(os.path.join(ROOT, "xbar.sha")).read().strip(),
                              "swiftbar": open(os.path.join(ROOT, "swiftbar.sha")).read().strip()},
           "walked": walked, "rows": rows}
    with open(os.path.join(ROOT, "rows.json"), "w") as handle:
        json.dump(out, handle, indent=1)
    with open(os.path.join(ROOT, "paths.txt"), "w") as handle:
        for row in rows:
            handle.write(row["path"] + "\n")
    with open(os.path.join(ROOT, "files.txt"), "w") as handle:
        handle.write(str(walked) + "\n")

    print("walked", walked)
    print("features", Counter(row["features"] for row in rows).most_common())
    print("platform", Counter(row["platform"] for row in rows).most_common())
    print("linux", Counter(row["linux"] for row in rows).most_common())
    print("windows", Counter(row["windows"] for row in rows).most_common())
    print("url", Counter(row["url_install"] for row in rows).most_common())
    print("swiftbar_listed", sum(1 for row in rows if row["swiftbar_listed"]))
    print("missing params", Counter(k for row in rows for k in row["params_missing"]).most_common())
    print("missing tags", Counter(k for row in rows for k in row["behavioural_missing"]).most_common())
    print("missing env", Counter(k for row in rows for k in row["env_missing"]).most_common())
    print("commands", Counter(k for row in rows for k in row["commands"]).most_common(30))
    print("patterns", Counter(k for row in rows for k in row["patterns"]).most_common())


if __name__ == "__main__":
    main()
```
## Appendix B — every plugin

One row per scanned plugin, grouped by corpus and category. `why` carries the reason codes of §2.4, so a blocked plugin names its own cause without another lookup. `URL` is `yes` when one URL installs the file unchanged.

`deps` lists the runtime the file needs and the third-party software it calls; an empty runtime means the file is a plain shell script or an unlisted interpreter.

### `xbar` corpus (765 plugins)

#### (root)

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/.test.py` | `python3` | `python3`, `git` | complete | likely | likely | yes | — |

#### AI

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/AI/001-openrouter-credits-tracker.10m.sh` | `zsh` | `zsh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/AI/claude-usage-monitor.5m.py` | `python3` | `python3`, `ccusage` | incomplete — P:sfimage | no | no | yes | P:sfimage, M:security |
| `xbar-plugins-main/AI/codex-reset.10m.sh` | `bash` | `bash` | complete | no | no | yes | M:plutil |

#### AWS

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/AWS/asg-status.5m.sh` | `zsh` | `zsh`, `aws` | complete | likely | likely | yes | — |
| `xbar-plugins-main/AWS/awsmonthcost.1h.sh` | `bash` | `bash`, `aws` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/AWS/cloudformation-status.30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/AWS/cloudwatch-alarms.30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/AWS/ec2-start-stop.1h.sh` | `sh` | `sh`, `aws` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/AWS/ecs-cluster.10m.sh` | `sh` | `sh`, `aws` | complete | likely | likely | yes | — |
| `xbar-plugins-main/AWS/elb.30s.sh` | `bash` | `bash`, `aws` | complete | likely | likely | yes | — |
| `xbar-plugins-main/AWS/pipeline-status.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/AWS/profile-changer.1s.sh` | `bash` | `bash` | complete | no | no | no | M:osascript |
| `xbar-plugins-main/AWS/sqs-status.1m.sh` | `bash` | `bash`, `aws` | complete | likely | likely | yes | — |

#### Cloud

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Cloud/GCP/gcp-project-switcher.1d.sh` | `bash` | `bash`, `gcloud` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cloud/scaleway.sh` | `bash` | `bash` | complete | likely | likely | no | — |

#### Cryptocurrency

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Cryptocurrency/99-crypto.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/bitcoin.de/last.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_all.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/bitfinex.com/bitfinex_btcusd.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/bitoex.com/bitoex-buy-and-sell.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/bitstamp.net/last.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/bitx.co/buy-and-sell.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/blocktime.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/btc.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/accounts.1h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/balance.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/buy-and-sell.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/buy.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/sell.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/spot-buy-and-sell.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinbase.com/spotrate.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-gbp.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinmarketcap.com/btc-usd.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/coinone.co.kr/coinone.15s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/huobi.com/huobiprice.1s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/mayer-multiple.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/mempool.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/tr-markets.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Bitcoin/winkdex.com/winkdex.1m.sh` | `bash` | `bash`, `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Cryptocurrency/Blackcoin/blk-gbp.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Blackcoin/blk-usd.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/CoinbaseBuy.1m.rkt` | `racket` | `racket` | complete | unlikely | unlikely | no | R:racket |
| `xbar-plugins-main/Cryptocurrency/CoinbasePrices.sh` | `bash` | `bash`, `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Cryptocurrency/CryptoPrices.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Dash/dash-coincap-binance.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Dash/dash-coincap-poloniex.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Dogecoin/doge-gbp.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Dogecoin/doge-usd.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/eth-gbp.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/eth-usd.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/eth.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/eth_all_in_one.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/eth_basefee.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/eth_wallet_balances.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/ethbtc.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/ether-eur-kraken.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/ethgas.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/ethminer.5s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/ethusd.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ethereum/gasnow.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/FlyingTulip/flyingtulip.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Helium/helium-hotspot-rewards.15m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Cryptocurrency/Lisk/lsk-gbp.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Lisk/lsk-usd.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Lisk/lskbtc.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Litecoin/ltc-gbp.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Litecoin/ltc-usd.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Litecoin/ltc.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Monero/monero-btc-bitfinex.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Monero/monero-btc-kraken.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Monero/monero-btc-poloniex.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Monero/monero-cny-bter.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Monero/monero-usd-bitfinex.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Monero/monero-usd-kraken.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Monero/monero-usd-poloniex.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Polygon/polygon_gas_widget.10m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Cryptocurrency/Ripple/xrp-gbp.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ripple/xrp-usd.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Ripple/xrpusd.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Solana/Solana_Price_Ticker.30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/SurBTC-Ticker.10m.sh` | `sh` | `sh` | incomplete — E:BitBarDarkMode | likely | likely | yes | E:BitBarDarkMode |
| `xbar-plugins-main/Cryptocurrency/Vertcoin/vtc-btc-bittrex.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/Vertcoin/vtc-btc-bittrex_detail.30s.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | likely | likely | yes | E:BitBarDarkMode |
| `xbar-plugins-main/Cryptocurrency/binance-ticker.6s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/bitso-btc-eth-xrp.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/bitso-prices.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/btcmarkets.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/c20.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Cryptocurrency/cardano.10s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/coin-alert.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Cryptocurrency/coincap.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/coincaplite.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/coinmarketcap.30m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/cryptocompare-portfolio.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Cryptocurrency/decred-btc-poloniex.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/garlicoin.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/guild.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/mempool.space` | `bash` | `bash` | complete | likely | likely | no | — |
| `xbar-plugins-main/Cryptocurrency/miner_stat_fetch.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/multichain_gas_widget.5s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Cryptocurrency/nomics_bitbar.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/okx_ticker.10s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Cryptocurrency/slushpool.5m.js` | `node` | `node` | complete | no | no | yes | M:defaults, R:node |

#### Dev

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Dev/Acquia/.acquia-includes.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Dev/Acquia/001-acquia-list-apps.1h.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Dev/Acquia/001-acquia-list-ides.1h.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Dev/AzureDevOps/build-status.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/Buildkite/buildkite.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/ClaudeUsage/claude_usage.15s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Codeship/codeship-single.30s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/Codeship/codeship.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/Codeship/codeship.1m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/Codex/codex-usage.1m.py` | `python3` | `python3` | complete | no | no | yes | M:open, M:osascript |
| `xbar-plugins-main/Dev/Docker/docker-disk.1m.sh` | `bash` | `bash`, `docker` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Docker/docker-stats.10s.sh` | `zsh` | `zsh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Docker/docker-status.1m.sh` | `bash` | `bash`, `docker` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Docker/docker-sync-status.1m.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Dev/Docker/numContainers.5s.sh` | `bash` | `bash`, `docker` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Git/DevStatus.10m.sh` | `bash` | `bash`, `git` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Dev/Git/daily-standup.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Git/get_pull_requests_bitbar.1h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Git/git-persona-bar.5s.sh` | `bash` | `bash`, `python3`, `git` | complete | no | no | no | M:open, M:osascript |
| `xbar-plugins-main/Dev/Git/gitfinderinfo.1s.sh` | `bash` | `bash`, `git` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Dev/GitHub/gh.5m.js` | `node` | `node` | complete | no | no | yes | M:defaults, R:node |
| `xbar-plugins-main/Dev/GitHub/github-ci.1m.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Dev/GitHub/github-contribution.10m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/GitHub/github-pr-buddy.30m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/GitHub/github-pr-list.10m.ts` | `deno` | `deno` | complete | unlikely | unlikely | yes | R:deno |
| `xbar-plugins-main/Dev/GitHub/github-release-buddy.30m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/GitHub/github-review-requests-TS-5m.ts` | `deno` | `deno` | complete | unlikely | unlikely | yes | R:deno |
| `xbar-plugins-main/Dev/GitHub/github-review-requests.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/GitHub/github-trending.1h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/GitHub/github_status.10m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/GitHub/github_watch.1h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/GitHub/github_work_list.1m.mjs` | `node` | `node` | complete | unlikely | unlikely | no | R:node |
| `xbar-plugins-main/Dev/GitHub/merge-freeze.5m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/GitHub/notifications.30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/GitHub/prnotii.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/GitHub/pull-requests.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/GitHub/repo-issues.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/GitHub/swift-trending.15m.swift` | `swift` | `swift` | complete | unlikely | unlikely | yes | R:swift |
| `xbar-plugins-main/Dev/Gitlab/gitlab-ci-status.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Gitlab/gitlab_ci.1m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/Gitlab/gitlab_glance.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Gitlab/gitlab_merge_requests.1m.js` | `node` | `node` | complete | unlikely | unlikely | no | R:node |
| `xbar-plugins-main/Dev/Gitlab/gitlab_pipeline_rag.30s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Gitlab/gitlab_projects.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/Gitlab/gitlab_status.10m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Homebrew/brew-services.10m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Homebrew/brew-updates.1h.rb` | `ruby` | `ruby`, `brew` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Hosting/DigitalOcean/digitalocean.1h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/Hosting/Heroku/heroku.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Hosting/Heroku/herokuappserrors.1h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Hosting/Heroku/listapps.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Hosting/Linode/Linode.5m.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Dev/Jenkins/jenkins-agent-status.5m.sh` | `bash` | `bash` | complete | no | no | yes | M:~/Library/ |
| `xbar-plugins-main/Dev/Jenkins/jenkins-all-jobs.status.1m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/Jenkins/jenkins-latest-build-status.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Jenkins/jenkins-multiple-projects-status.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Jenkins/jenkins-status.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Jira/jira-issues.10m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Jira/jira.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Dev/Kaiten/kaiten-dashboard.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Kubernetes/k-get-pods.30s.sh` | `bash` | `bash`, `kubectl` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Kubernetes/kubecontext.1s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/Kubernetes/kubeswitcher.1m.sh` | `bash` | `bash`, `kubectl` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Kubernetes/minikube.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Mise/mise-updates.1h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/Nagios/nagios.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Nagios/thruk.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Netlify/netlify-vimgym.1m.sh` | `zsh` | `zsh` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Dev/NugetDownloadCount.5h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/PID/pidkiller.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Pastebin/pastebin.3m.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Dev/PhpStormXdebugStatus.3s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Shell/aka.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:pbcopy |
| `xbar-plugins-main/Dev/Shell/run-fastlane.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/SshMenu.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Tutorial/alternate_options.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Tutorial/ansi.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Tutorial/config.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Tutorial/cycle_text_and_detail.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Tutorial/emoji.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Tutorial/images.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Tutorial/is_bitbar.sh` | `bash` | `bash` | incomplete — E:BitBar | likely | likely | yes | E:BitBar |
| `xbar-plugins-main/Dev/Tutorial/is_darkmode.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | likely | likely | yes | E:BitBarDarkMode |
| `xbar-plugins-main/Dev/Tutorial/refresh.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Dev/Tutorial/submenus.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/Vagrant/vagrant.2m.pl` | `perl` | `perl` | complete | unlikely | unlikely | yes | R:perl |
| `xbar-plugins-main/Dev/Vagrant/vagrant.30s.pl` | `perl` | `perl` | complete | unlikely | unlikely | yes | R:perl |
| `xbar-plugins-main/Dev/Wakatime/wakatime.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/appcenter-status.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/ark-usage.5m.sh` | `bash` | `bash` | incomplete — E:OSTYPE | unlikely | unlikely | yes | E:OSTYPE |
| `xbar-plugins-main/Dev/average_app_store_review_times.1h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/backlog-show-my-task.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/bamboo_build_status.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/buildbot9_status.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/checkRedisMemory.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/checkman.10s.rb` | `ruby` | `ruby` | complete | no | no | yes | M:defaults, M:open, R:ruby |
| `xbar-plugins-main/Dev/circleci-check.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/claude-pro-usage.1m.sh` | `bash` | `bash`, `python3` | complete | no | no | yes | M:~/Library/ |
| `xbar-plugins-main/Dev/claude-usage.1m.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Dev/claude-usage.5m.sh` | `bash` | `bash`, `python3` | complete | no | no | no | M:security |
| `xbar-plugins-main/Dev/claude_code.5m.sh` | `bash` | `bash`, `python3` | complete | no | no | yes | M:security |
| `xbar-plugins-main/Dev/clawdbar.5m.sh` | `bash` | `bash`, `python3` | complete | no | no | yes | M:scutil, M:security |
| `xbar-plugins-main/Dev/clickup-my-tasks.5m.py` | `python3` | `python3` | incomplete — P:sfimage | no | no | yes | P:sfimage, M:security |
| `xbar-plugins-main/Dev/cloudflare.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/clubhouse.rb` | `ruby` | `bash`, `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/colima-status.2s.sh` | `sh` | `sh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/colima.10s.sh` | `bash` | `bash`, `docker` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/drone-status.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/emacs-package-updates.1h.sh` | `sh` | `sh` | complete | no | no | yes | M:.app/Contents, M:/Applications/ |
| `xbar-plugins-main/Dev/gerrit_incoming_crs.5m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/getopenPRs.10m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/git_python.5m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/gogs-issues.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/gosquared-now.30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/gulpLauncher.1h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/icinga2-status.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/icinga2.24m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/ips.30s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/Dev/jira-my-tasks.10m.sh` | `bash` | `bash`, `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/lightsalmon.12h.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/Dev/mac-mux.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Dev/machinebox.1m.sh` | `bash` | `bash`, `docker` | complete | no | no | yes | M:open, M:osascript |
| `xbar-plugins-main/Dev/meta_package_manager.7h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/noti.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/ntl-site-status.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/openai.30m.sh` | `bash` | `bash` | complete | no | no | yes | M:security |
| `xbar-plugins-main/Dev/pantheon-list-sites.1h.php` | `php` | `php` | complete | no | no | yes | M:open, R:php |
| `xbar-plugins-main/Dev/podman.5s.sh` | `zsh` | `zsh`, `podman` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/poe_balance.30m.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Dev/process-monitoring.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/project-list.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/rabbitmq-status.1m.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Dev/redmine-show-my-task.1m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:defaults, R:ruby |
| `xbar-plugins-main/Dev/rescuetime.1h.py` | `python3` | `python3` | complete | no | no | yes | M:~/Library/ |
| `xbar-plugins-main/Dev/sentry.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/servicemonitor.1m.py` | `python3` | `bash`, `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Dev/stash-pull-requests.2m.rb` | `ruby` | `ruby` | incomplete — E:BitBar | unlikely | unlikely | yes | E:BitBar, R:ruby |
| `xbar-plugins-main/Dev/tail.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Dev/totp.20s.sh` | `bash` | `bash` | complete | no | no | yes | M:pbcopy |
| `xbar-plugins-main/Dev/travis-check.2m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/treeswitch.10s.sh` | `zsh` | `perl`, `zsh`, `gh`, `git` | incomplete — P:sfimage | no | no | yes | P:sfimage, M:open, M:osascript, R:perl |
| `xbar-plugins-main/Dev/uptimekuma.30s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/utimerobot.30s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Dev/vigil-check.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/virtualbox-running_vms.30s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Dev/vso-pull-requests.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Dev/xcode-version.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |

#### E-Commerce

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/E-Commerce/Shopibar.15m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/E-Commerce/nvidia.3m.py` | `python3` | `python3` | complete | likely | likely | yes | — |

#### Email

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Email/gmail-checker-improved.1m.pl` | `perl` | `perl` | complete | unlikely | unlikely | yes | R:perl |
| `xbar-plugins-main/Email/gmail-checker.sh` | `sh` | `sh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Email/imap.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Email/mu-email-checker.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Email/notmuch-mail-count.30s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Email/offlineimap-notification.1s.py` | `python` | `python` | complete | no | no | yes | M:osascript, R:python |
| `xbar-plugins-main/Email/simple-gmail-checker.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Email/simple-mail-checker.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Email/unread.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |

#### Environment

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Environment/CO2-Signal.10m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Environment/carbon-intensity.15m.js` | `node` | `node` | incomplete — E:XBAR | unlikely | unlikely | yes | E:XBAR, R:node |
| `xbar-plugins-main/Environment/carbon-intensity.1h.js` | `node` | `node` | incomplete — E:XBAR | unlikely | unlikely | yes | E:XBAR, R:node |
| `xbar-plugins-main/Environment/conda-envs.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Environment/corona.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Environment/covid-19_stats.15m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Environment/covid-19_today.15m.sh` | `bash` | `bash` | complete | likely | likely | no | — |
| `xbar-plugins-main/Environment/electricitymaps.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Environment/quake.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Environment/solaredge.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |

#### Finance

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Finance/001-options.1h.go` | `go` | `go` | complete | unlikely | unlikely | no | R:go |
| `xbar-plugins-main/Finance/awin-sales.60s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/dolar_blue.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/exchange-rates.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/fxmacrodata.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/ginmon.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:security |
| `xbar-plugins-main/Finance/hours.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/mintable.1h.zsh` | `zsh` | `zsh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/moex.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Finance/precious-metals.1h.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Finance/rbc.10m.sh` | `bash` | `bash` | complete | no | no | yes | M:/Applications/ |
| `xbar-plugins-main/Finance/robinhood.1m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Finance/robinhood2.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/shiller-pe.4h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/stock-holder.5m.py` | `python3` | `python3` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Finance/stock-ticker.30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/stock.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/teller-track-spending.1h.sh` | `sh` | `sh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/transferwise-currency-tracker.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Finance/yahoo_stock_ticker.10m.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |

#### Games

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Games/baj.2m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Games/bgo.2m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Games/jackpot.6h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Games/minecraftplayers.1m.py` | `python` | `python` | complete | no | no | yes | M:open, R:python |
| `xbar-plugins-main/Games/riggedCoinFlip.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Games/steam-dashboard.1m.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Games/wordle.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Games/xboxfeed.10m.js` | `node` | `node` | incomplete — E:BitBar | unlikely | unlikely | yes | E:BitBar, R:node |

#### Google

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Google/gcloud-start-stop.10m.sh` | `bash` | `bash`, `gcloud` | complete | no | no | yes | M:osascript |

#### IoT

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/IoT/BMWcharge.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/IoT/evcc.10s.rb` | `ruby` | `ruby` | complete | no | no | yes | M:open, R:ruby |
| `xbar-plugins-main/IoT/homebridge.10s.py` | `python3` | `python3` | complete | no | no | yes | M:open |
| `xbar-plugins-main/IoT/tesla-battery.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/IoT/wled.1m.js` | `node` | `node` | complete | unlikely | unlikely | no | R:node |

#### Lifestyle

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Lifestyle/Dexcom_BG.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/SaveToLinkPack.1h.rb` | `ruby` | `ruby` | complete | no | no | yes | M:open, M:osascript, R:ruby |
| `xbar-plugins-main/Lifestyle/Things/thingsdoingnow.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Lifestyle/Things/thingsinbox.6s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Lifestyle/Things/thingstoday.6s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Lifestyle/Todo/NotePlan3.15m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Lifestyle/Todo/todo-md.30s.pl` | `perl` | `perl` | complete | no | no | yes | M:.app/Contents, M:/Applications/, R:perl |
| `xbar-plugins-main/Lifestyle/Todo/todo.15m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Lifestyle/Todo/todo.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/Todo/todoNotePlan.15m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:~/Library/, R:ruby |
| `xbar-plugins-main/Lifestyle/Trello/trello_board.30s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Lifestyle/Trello/trello_notifications.15m.sh` | `bash` | `bash` | incomplete — E:BitBar | likely | likely | yes | E:BitBar |
| `xbar-plugins-main/Lifestyle/USCIS_CaseStatusUpdates.15m.sh` | `bash` | `bash` | complete | no | no | yes | M:say |
| `xbar-plugins-main/Lifestyle/ZoomsToday/open-zoom.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Lifestyle/ZoomsToday/zooms-today.1h.sh` | `bash` | `bash`, `icalBuddy` | complete | likely | likely | no | — |
| `xbar-plugins-main/Lifestyle/bear-calls.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/brewfather-batch-status.15m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Lifestyle/church-liturgical-calendar.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/current_task.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Lifestyle/dadjokes.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/deathTimer.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/digital-zeitgebers.30m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/fortune.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/githubzen.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/glucose-monitor.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/habitica.1h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Lifestyle/iss.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/journal.sh` | `bash` | `bash` | complete | no | no | no | M:defaults, M:open, M:osascript |
| `xbar-plugins-main/Lifestyle/librelinkup.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/memento_mori.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/moon-phase.1h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Lifestyle/muezzin.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/nightscout-graph.50s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/nightscout.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/nightscout_monitor.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/org-agenda.30m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:open, R:ruby |
| `xbar-plugins-main/Lifestyle/qurandaily.1d.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/random_quotes.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/sleepingtime.1m.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Lifestyle/smile.12h.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/Lifestyle/sureflap.15s.rb` | `ruby` | `ruby` | complete | no | no | yes | M:osascript, R:ruby |
| `xbar-plugins-main/Lifestyle/syncthing-conflicts.10m.py` | `python3` | `python3` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Lifestyle/syncthing.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/taskpaper.10s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Lifestyle/taskpaper_current_task.29s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Lifestyle/taskwarrior.4m.py` | `python3` | `python3`, `brew` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/tescomobileirl.1h.py` | `python` | `python` | complete | no | no | yes | M:defaults, R:python |
| `xbar-plugins-main/Lifestyle/text_on_menubar.1h.py` | `python3` | `python3` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Lifestyle/time_on_earth.10m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Lifestyle/todoist.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/track-correios-packages.1h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Lifestyle/transmission.4m.py` | `python` | `python`, `brew` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Lifestyle/unsplash-background.3h.sh` | `bash` | `bash` | complete | no | no | yes | M:~/Library/ |
| `xbar-plugins-main/Lifestyle/votd.1d.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Lifestyle/wallpaperbing.1h.sh` | `bash` | `bash`, `brew` | complete | no | no | yes | M:defaults, M:osascript |
| `xbar-plugins-main/Lifestyle/write-into-menubar-bitbar-plugin.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/zoom-avs-status.1s.scpt` | `osascript` | `osascript` | complete | no | no | no | M:/Applications/, R:osascript |
| `xbar-plugins-main/Lifestyle/zoom_mute.3s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Lifestyle/zoom_onair.15s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Lifestyle/zoom_shortcuts.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:open |

#### Music

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Music/airconnect.1d.sh` | `bash` | `bash` | complete | no | no | no | M:/Applications/ |
| `xbar-plugins-main/Music/bbitunes.10s.sh` | `bash` | `bash` | complete | no | no | no | M:open, M:osascript |
| `xbar-plugins-main/Music/check-lms.10s.pl` | `perl` | `perl` | complete | no | no | yes | M:defaults, M:open, R:perl |
| `xbar-plugins-main/Music/cmus.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Music/fip.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/itunes.10s.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript |
| `xbar-plugins-main/Music/itunesRating.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Music/ksing.1d.py` | `python3` | `python3` | complete | no | no | yes | M:open, M:osascript |
| `xbar-plugins-main/Music/lastfm.10s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Music/mpd-control.20s.sh` | `bash` | `bash`, `mpc` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/music-controls-info.10s.sh` | `bash` | `bash`, `perl` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript, R:perl |
| `xbar-plugins-main/Music/music-controls-like.10s.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript |
| `xbar-plugins-main/Music/music-controls-next.10s.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript |
| `xbar-plugins-main/Music/music-controls-playpause.10s.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript |
| `xbar-plugins-main/Music/music-controls-previous.10s.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript |
| `xbar-plugins-main/Music/music.10s.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript |
| `xbar-plugins-main/Music/musicRating.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:sw_vers |
| `xbar-plugins-main/Music/nowplaying.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:sw_vers |
| `xbar-plugins-main/Music/pianobarctl.15s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/plex-status-improved-30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/plex-status.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/quodlibet-control.1s.py` | `python3` | `python3` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Music/songkick.1d.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/sonosBar.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/spotctl.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Music/spotify-next.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Music/spotify-pause.9999d.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Music/spotify.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:open, M:osascript |
| `xbar-plugins-main/Music/swinsian.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Music/vox.30s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |

#### Network

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Network/001-bandwidth_KBps_MBps.1s.sh` | `bash` | `bash`, `ifstat` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/NetProfiles.1m.sh` | `bash` | `bash`, `python3` | incomplete — P:sfimage | no | no | yes | P:sfimage, M:networksetup, M:open, M:osascript |
| `xbar-plugins-main/Network/NetStatus_ChineseUser.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/SSH-Remotes.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Network/TRIPPing.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Network/aria2.3s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/aria2.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/bandwidth-test-min.2h.sh` | `bash` | `bash`, `speedtest-cli` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/bandwidth-test.2h.sh` | `sh` | `sh`, `speedtest-cli` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/bandwidth.1s.py` | `python3` | `python3` | complete | likely | likely | no | — |
| `xbar-plugins-main/Network/bandwidth.1s.sh` | `bash` | `bash`, `ifstat` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/bandwidth_all.1s.sh` | `bash` | `bash`, `ifstat` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/bandwidth_primary.1s.sh` | `bash` | `bash`, `ifstat` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/bandwidth_total.2s.lua` | `lua` | `lua`, `brew` | complete | unlikely | unlikely | no | R:lua |
| `xbar-plugins-main/Network/bitping.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/bluetooth_connection.5s.sh` | `zsh` | `zsh`, `blueutil` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/checkhosts.1m.go` | `go` | `go` | complete | unlikely | unlikely | no | R:go |
| `xbar-plugins-main/Network/dnscrypt-proxy-switcher.10s.sh` | `ksh` | `ksh` | complete | no | no | yes | M:airport, M:dscacheutil, M:networksetup, M:osascript, M:sw_vers, R:ksh |
| `xbar-plugins-main/Network/dnsswitcher.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:networksetup |
| `xbar-plugins-main/Network/emoji-active-network-interface.sh` | `bash` | `bash` | complete | no | no | yes | M:networksetup |
| `xbar-plugins-main/Network/external-ip-1.0.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/external-ip.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:pbcopy |
| `xbar-plugins-main/Network/globalprotect-vpn.10m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/got-internet.2s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/iCloud-Private-Relay-Status.6m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/iTermSshMenu.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Network/internal-ip.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/internet-status.2s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/ip-flag.2m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Network/isccond.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/mrd-quick-connect.5s.js` | `node` | `node` | complete | no | no | yes | M:osascript, R:node |
| `xbar-plugins-main/Network/mullvad-vpn-status.5m.sh` | `zsh` | `zsh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/netinfo.60s.sh` | `bash` | `bash`, `speedtest-cli` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/Network/netstats.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:airport |
| `xbar-plugins-main/Network/network-latency.5s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/network-location.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:networksetup |
| `xbar-plugins-main/Network/network-toggler.sh` | `bash` | `bash` | complete | no | no | yes | M:networksetup, M:open |
| `xbar-plugins-main/Network/nfs.30s.sh` | `bash` | `bash`, `perl` | incomplete — P:sfimage | no | no | no | P:sfimage, M:osascript, R:perl |
| `xbar-plugins-main/Network/nord-vpn-status.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Network/openfortivpn.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/openvpn.5m.sh` | `bash` | `bash` | complete | no | no | yes | M:afplay, M:dscacheutil, M:networksetup, M:open, M:osascript, M:scutil |
| `xbar-plugins-main/Network/pi-hole.10m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/pia-vpn-status.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/ping.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/pivpn.1m.php` | `php` | `php` | complete | no | no | no | M:open, R:php |
| `xbar-plugins-main/Network/protonvpn.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/proxy_status.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:networksetup |
| `xbar-plugins-main/Network/public-ip.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/qBtStatus.1s.sh` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/sbcdash-client.1h.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Network/sent-received.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/simple-latency.11s.sh` | `zsh` | `zsh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/ssh-status.10min.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/ssh-tunnel.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/ssh.sh` | `zsh` | `zsh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/ssid_info.sh` | `bash` | `bash` | complete | no | no | yes | M:airport |
| `xbar-plugins-main/Network/strongswan-toggle.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/tor.2s.sh` | `bash` | `bash` | complete | no | no | yes | M:networksetup |
| `xbar-plugins-main/Network/uRadMonitor2.30s.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Network/umbrella_status.15m.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Network/updatevpnbookpass.1d.sh` | `sh` | `sh` | complete | no | no | no | M:security, M:.app/Contents, M:/Applications/ |
| `xbar-plugins-main/Network/viscosity-active-connection.1s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Network/vnc_short.1d.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/vpn-check.3s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/vpn-country-flag.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Network/vpn-next.2s.sh` | `bash` | `bash` | complete | no | no | no | M:scutil |
| `xbar-plugins-main/Network/vpn-openconnect-multi-profile.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:security |
| `xbar-plugins-main/Network/vpn_advanced.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/w06_transfer.10s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Network/wakeonlan.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/website-status.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/wifi-toggle-by-lid.sh` | `bash` | `bash` | complete | no | no | no | M:ioreg, M:networksetup, M:pmset |
| `xbar-plugins-main/Network/wifiname.sh` | `bash` | `bash` | complete | no | no | yes | M:airport |
| `xbar-plugins-main/Network/wifisignal.sh` | `bash` | `bash` | complete | no | no | yes | M:airport |
| `xbar-plugins-main/Network/wireguard.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Network/ya-dns-switcher.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:dscacheutil, M:networksetup |
| `xbar-plugins-main/Network/zerotier-status.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |

#### Politics

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Politics/PredictIt.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Politics/congress.1h.R` | `R` | `R` | complete | unlikely | unlikely | no | R:R |
| `xbar-plugins-main/Politics/five-thirty-eight.15m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Politics/parliament.uk-count.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |

#### Science

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Science/apod.1h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Science/fah-score.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Science/open-access-pdf-search.1h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Science/people-in-space.6h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Science/pubmed.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |

#### Sports

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Sports/F1.1s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Sports/SpursBar.6h.rb` | `ruby` | `ruby` | incomplete — E:BitBarDarkMode | unlikely | unlikely | yes | E:BitBarDarkMode, R:ruby |
| `xbar-plugins-main/Sports/bundesliga.1h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Sports/cricket_bar.1m.php` | `php` | `php` | complete | unlikely | unlikely | no | R:php |
| `xbar-plugins-main/Sports/crossfit-regionals.1d.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Sports/fcbarcelona-dk.1h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Sports/live_cricket.2m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Sports/live_nba.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Sports/live_tennis.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Sports/worldcup.1m.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Sports/your-team-soccer-matches.10m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |

#### System

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/System/AirPodsPower.sh` | `bash` | `bash` | complete | no | no | yes | M:system_profiler |
| `xbar-plugins-main/System/Battery/battery-dot.1h.swift` | `xcrun` | `xcrun` | complete | no | no | yes | M:ioreg, M:system_profiler, R:xcrun |
| `xbar-plugins-main/System/Battery/battery_cycles.12h.sh` | `bash` | `bash` | complete | no | no | yes | M:system_profiler |
| `xbar-plugins-main/System/Battery/keyboard-system_profiler.1m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:system_profiler, R:ruby |
| `xbar-plugins-main/System/Battery/keyboard.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:ioreg |
| `xbar-plugins-main/System/Battery/lowbatterymode.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:pmset |
| `xbar-plugins-main/System/Battery/mAh.10s.sh` | `sh` | `sh` | complete | no | no | yes | M:system_profiler |
| `xbar-plugins-main/System/Battery/mouse.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:ioreg |
| `xbar-plugins-main/System/Battery/power_draw.2s.sh` | `bash` | `bash` | complete | no | no | yes | M:ioreg, M:pmset |
| `xbar-plugins-main/System/Battery/trackpad-system_profiler.1m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:system_profiler, R:ruby |
| `xbar-plugins-main/System/Battery/trackpad.1m.sh` | `sh` | `sh` | complete | no | no | yes | M:ioreg |
| `xbar-plugins-main/System/ColorfulBatteryLevel.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:pmset, M:system_profiler |
| `xbar-plugins-main/System/DarkModeToggle.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/System/Day-Night-Color-Profile-Selector.15s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/DoNotDisturb.1s.py` | `python3` | `python3` | complete | no | no | yes | M:afplay, M:osascript |
| `xbar-plugins-main/System/HandoffToggle.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:defaults |
| `xbar-plugins-main/System/MicToggle.1s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/System/Screenshotter.1d.sh` | `bash` | `bash` | complete | no | no | no | M:afplay, M:chflags, M:open, M:osascript, M:pbpaste, M:screencapture |
| `xbar-plugins-main/System/WhereAmI.48h.sh` | `bash` | `bash` | complete | no | no | yes | M:defaults, M:diskutil |
| `xbar-plugins-main/System/Yubikey.30m.sh` | `bash` | `bash`, `perl` | complete | no | no | yes | M:defaults, M:osascript, M:pbcopy, M:.app/Contents, M:/Applications/, R:perl |
| `xbar-plugins-main/System/ad-pass-expiry.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/adminCheck.1m.sh` | `zsh` | `zsh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/app_use_cpu.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/appearance-options.1d.sh` | `bash` | `bash` | incomplete — E:BitBarDarkMode | no | no | yes | E:BitBarDarkMode, M:osascript |
| `xbar-plugins-main/System/arp-spoof-detector.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/battery_estimator.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:pmset |
| `xbar-plugins-main/System/battery_health.2s.py` | `python3` | `python3` | complete | no | no | yes | M:ioreg, M:osascript |
| `xbar-plugins-main/System/bluetooth_inspector.10m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:system_profiler, R:ruby |
| `xbar-plugins-main/System/caffeinate.10h.sh` | `bash` | `bash` | complete | no | no | yes | M:caffeinate |
| `xbar-plugins-main/System/caffeinate.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:caffeinate |
| `xbar-plugins-main/System/clipboard-base64-encoder.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/System/clipboard-history.3s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy, M:pbpaste |
| `xbar-plugins-main/System/copy-ssh-keys.sh` | `bash` | `bash` | complete | no | no | yes | M:pbcopy |
| `xbar-plugins-main/System/copy-to-clipboard.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/cpu-high-usage.5s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/cpu-load.5s.sh` | `sh` | `sh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/cpu-thermal-throttle.30s.sh` | `bash` | `bash` | complete | no | no | yes | M:pmset |
| `xbar-plugins-main/System/cpu-usage-kill.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/currentFiles.1h.rb` | `ruby` | `ruby` | incomplete — E:BitBarVersion | no | no | yes | E:BitBarVersion, M:open, M:.app/Contents, M:/Applications/, R:ruby |
| `xbar-plugins-main/System/deleteVSCodeTemp.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/disable-sleep/disable-sleep.10s.sh` | `bash` | `bash` | complete | no | no | no | M:osascript, M:pmset |
| `xbar-plugins-main/System/disable-sleep/install.sh` | `bash` | `bash`, `brew`, `git` | incomplete — E:XBAR_PLUGINS_DIR | no | no | no | E:XBAR_PLUGINS_DIR, M:open, M:pmset, M:~/Library/ |
| `xbar-plugins-main/System/disable-sleep/setup.sh` | `bash` | `bash` | incomplete — E:XBAR_PLUGINS_DIR | no | no | no | E:XBAR_PLUGINS_DIR, M:~/Library/ |
| `xbar-plugins-main/System/disable-sleep/sudoers-setup.sh` | `bash` | `bash` | complete | no | no | no | M:osascript |
| `xbar-plugins-main/System/disable-sleep/uninstall.sh` | `bash` | `bash` | incomplete — E:XBAR_DISABLE_SLEEP_DIR, E:XBAR_PLUGINS_DIR | no | no | no | E:XBAR_DISABLE_SLEEP_DIR, E:XBAR_PLUGINS_DIR, M:open, M:~/Library/ |
| `xbar-plugins-main/System/disk-read-write.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/diskAvailable.sh` | `bash` | `bash` | complete | no | no | yes | M:diskutil |
| `xbar-plugins-main/System/downloads.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/System/ejector.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:diskutil, M:osascript |
| `xbar-plugins-main/System/emacs.24h.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/System/fan_speed.5s.js` | `node` | `node`, `smc` | complete | no | no | yes | M:.app/Contents, M:/Applications/, R:node |
| `xbar-plugins-main/System/firewall.10m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/firewall_status_indicator.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:defaults |
| `xbar-plugins-main/System/getComputerInfo.sh` | `bash` | `bash` | complete | no | no | yes | M:scutil, M:system_profiler |
| `xbar-plugins-main/System/host-switcher.1d.sh` | `bash` | `bash` | complete | no | no | no | M:dscacheutil, M:open, M:osascript |
| `xbar-plugins-main/System/infinit-drive.10s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/keyboard-symbol.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/killdock.1d.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/lastpass.py` | `python3` | `python3` | complete | no | no | yes | M:open, M:osascript |
| `xbar-plugins-main/System/launch-agents.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:defaults, M:launchctl, M:open |
| `xbar-plugins-main/System/load_temp_fan.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/lock-screen.10h.sh` | `bash` | `bash` | incomplete — E:OSVER | no | no | yes | E:OSVER, M:osascript, M:sw_vers |
| `xbar-plugins-main/System/macos-proxy-switcher.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:networksetup, M:open, M:scutil |
| `xbar-plugins-main/System/macosnightshift.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/mactemp.30s.sh` | `bash` | `bash` | incomplete — P:sfimage | no | no | yes | P:sfimage, M:open, M:~/Library/ |
| `xbar-plugins-main/System/mas.1d.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/mdf.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:diskutil, M:osascript, M:sw_vers |
| `xbar-plugins-main/System/memory_pressure.20s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/memusage.5s.py` | `python3` | `python3` | complete | no | no | yes | M:vm_stat |
| `xbar-plugins-main/System/mfa-yubikey.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:pbcopy |
| `xbar-plugins-main/System/microphone.sh` | `bash` | `bash` | complete | no | no | no | M:osascript |
| `xbar-plugins-main/System/mtop.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:sw_vers |
| `xbar-plugins-main/System/mysql-status.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/ntfs.1d.sh` | `sh` | `sh` | complete | no | no | yes | M:diskutil, M:open, M:osascript |
| `xbar-plugins-main/System/pmset.5m.sh` | `bash` | `bash` | complete | no | no | yes | M:caffeinate, M:open, M:osascript, M:pmset |
| `xbar-plugins-main/System/postgresql-status.1m.sh` | `bash` | `bash`, `perl` | complete | unlikely | unlikely | yes | R:perl |
| `xbar-plugins-main/System/power-wattage-advanced.30m.sh` | `bash` | `bash` | complete | no | no | yes | M:ioreg |
| `xbar-plugins-main/System/power_status.15s.sh` | `bash` | `bash` | complete | no | no | yes | M:pmset |
| `xbar-plugins-main/System/power_wattage.30s.sh` | `bash` | `bash` | complete | no | no | yes | M:system_profiler |
| `xbar-plugins-main/System/quickfolders.10m.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/System/ram-load.5s.py` | `python3` | `python3` | complete | no | no | yes | M:pbcopy |
| `xbar-plugins-main/System/ram-usage.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:vm_stat |
| `xbar-plugins-main/System/real-cpu-usage-chart.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/real-cpu-usage.10s.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/System/rebootreminder.1h.sh` | `bash` | `bash` | complete | no | no | no | M:osascript |
| `xbar-plugins-main/System/recent-apps.10s.py` | `python3` | `python3` | complete | no | no | yes | M:open |
| `xbar-plugins-main/System/redis-memcached.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/samplerate.sh` | `bash` | `bash` | complete | no | no | yes | M:system_profiler |
| `xbar-plugins-main/System/screenshot.1d.py` | `python3` | `python3` | complete | no | no | yes | M:open, M:osascript, M:pbcopy, M:screencapture |
| `xbar-plugins-main/System/secure-totp.sh` | `bash` | `bash`, `oathtool` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/System/show-hide-desktop-icons.1h.py` | `python3` | `python3` | complete | no | no | yes | M:defaults |
| `xbar-plugins-main/System/showdotfiles.2m.sh` | `bash` | `bash` | complete | no | no | yes | M:defaults |
| `xbar-plugins-main/System/showhide-files.1d.py` | `python3` | `python3` | complete | no | no | yes | M:defaults |
| `xbar-plugins-main/System/swap-usage.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/system-monitor.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:vm_stat |
| `xbar-plugins-main/System/systeminfo.1s.sh` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/timemachine.2m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:PlistBuddy, M:defaults, R:ruby |
| `xbar-plugins-main/System/top5-memory-consuming-processes.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/totp.30s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/System/trackpad-dot.1h.swift` | `xcrun` | `xcrun` | complete | no | no | yes | M:ioreg, R:xcrun |
| `xbar-plugins-main/System/trash-collector.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:open, M:osascript |
| `xbar-plugins-main/System/umbrella.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:launchctl |
| `xbar-plugins-main/System/unmount.10.js` | `node` | `node` | complete | no | no | yes | M:diskutil, R:node |
| `xbar-plugins-main/System/uptime.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/uptime.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/usbInfo.10s.py` | `python3` | `python3` | complete | no | no | yes | M:open, M:system_profiler, M:/Applications/ |
| `xbar-plugins-main/System/virtualbox-vms.5s.sh` | `sh` | `sh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/webpack-status.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/System/wkma.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pmset |

#### Time

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Time/CalendarLite.1m.sh` | `bash` | `bash`, `perl` | complete | unlikely | unlikely | yes | R:perl |
| `xbar-plugins-main/Time/DayAndNightClock.sh` | `bash` | `bash`, `perl` | complete | unlikely | unlikely | yes | R:perl |
| `xbar-plugins-main/Time/ProcessBarOfYear.1d.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/WorldTimeGrid.10s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/age-clock.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/age-ticker.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/aideadlines.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/alarmclock.1s.sh` | `bash` | `bash` | complete | no | no | yes | M:afplay, M:osascript |
| `xbar-plugins-main/Time/beats.1s.lisp` | `lisp` | `lisp` | complete | unlikely | unlikely | no | R:lisp |
| `xbar-plugins-main/Time/cal.1d.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/countdown.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/countdown_timer.1s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Time/countdown_timer_2.1s.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Time/date-picker.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:pbcopy |
| `xbar-plugins-main/Time/ddate.30m.js` | `node` | `node`, `brew` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Time/epoch.60s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/focus_tracker.10s.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Time/fuzzyclock.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/googlecal.30m.js` | `node` | `node` | incomplete — E:BitBar | unlikely | unlikely | yes | E:BitBar, R:node |
| `xbar-plugins-main/Time/itstimeto.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/lapse.30m.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Time/next-sholat.30s.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Time/persiandate.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/pomodoro.1s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Time/pomodoro2.30s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Time/prayer-time.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/productivitycountdowns.1h.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Time/progress-procrastination.15s.sh` | `sh` | `sh` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Time/progress.1h.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Time/rescuetime-activities.3m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/solar-time.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/spent_time.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/stopwatch.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/sunrise.4h.swift` | `xcrun` | `xcrun` | complete | unlikely | unlikely | yes | R:xcrun |
| `xbar-plugins-main/Time/switchtimezones.5s.sh` | `bash` | `bash` | complete | no | no | no | M:pbcopy |
| `xbar-plugins-main/Time/timetable.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/timezone-display.30s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/timezone.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/timezonesplus.30s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/toggl.10m.sh` | `bash` | `bash` | complete | unlikely | unlikely | yes | — |
| `xbar-plugins-main/Time/ts-convert.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy |
| `xbar-plugins-main/Time/unixtime.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/waketime.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/watson.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/weeknumber.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Time/workday.1s.sh` | `bash` | `bash` | complete | no | no | yes | M:caffeinate, M:open, M:osascript |
| `xbar-plugins-main/Time/worktime-tracker.1s.rb` | `ruby` | `ruby` | complete | no | no | yes | M:osascript, R:ruby |
| `xbar-plugins-main/Time/worldclock.1s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |

#### Tools

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Tools/BitBar/bitbar-plugin-installer.1d.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Tools/BitBar/version.12h.rb` | `ruby` | `ruby` | complete | no | no | yes | M:osascript, R:ruby |
| `xbar-plugins-main/Tools/JsonUtils.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript, M:pbcopy, M:pbpaste |
| `xbar-plugins-main/Tools/PagerDuty/pagerDutyIncidents.30s.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Tools/PagerDuty/pagerDutyOnCall.30s.js` | `node` | `node` | incomplete — E:BitBarDarkMode | unlikely | unlikely | yes | E:BitBarDarkMode, R:node |
| `xbar-plugins-main/Tools/PagerDuty/pagerduty.30s.rb` | `ruby` | `ruby` | incomplete — E:BitBarDarkMode | unlikely | unlikely | yes | E:BitBarDarkMode, R:ruby |
| `xbar-plugins-main/Tools/PagerDuty/pagerduty_incidents.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/Slack/slack-multi-teams.1m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:open, R:ruby |
| `xbar-plugins-main/Tools/Slack/slack-status.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/Slack/slack-team-notifications.1m.js` | `node` | `node` | incomplete — E:BitBarDarkMode | unlikely | unlikely | no | E:BitBarDarkMode, R:node |
| `xbar-plugins-main/Tools/Slack/slack-unread.1s.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Tools/addnote.5s.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Tools/aerospace-viewer.5s.sh` | `bash` | `bash` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Tools/aggregator.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/bitbarDockerContainers.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/catchpoint.m5.php` | `php` | `php` | complete | no | no | yes | M:osascript, R:php |
| `xbar-plugins-main/Tools/chunkwm_skhd.1s.sh` | `bash` | `bash`, `brew` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/clipboard_bar.1d.php` | `php` | `php` | complete | no | no | yes | M:pbpaste, R:php |
| `xbar-plugins-main/Tools/cryptbar.5m.sh` | `bash` | `bash` | complete | no | no | yes | M:defaults, M:open, M:osascript |
| `xbar-plugins-main/Tools/desktop_cleaner.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Tools/dev-toolbox.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:pbpaste |
| `xbar-plugins-main/Tools/keybase-encrypt.10m.rb` | `ruby` | `ruby` | complete | no | no | yes | M:pbpaste, R:ruby |
| `xbar-plugins-main/Tools/octoprint.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/pass.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/password_bar.5m.php` | `php` | `php` | complete | no | no | yes | M:osascript, R:php |
| `xbar-plugins-main/Tools/prusa_link.30s.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Tools/rclone-mount.1m.sh` | `bash` | `bash` | complete | no | no | yes | M:diskutil |
| `xbar-plugins-main/Tools/rsyncbackup.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Tools/screen.2m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/sensibo.60s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Tools/statuspage.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Tools/todolist.2m.sh` | `sh` | `sh` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Tools/todotxt.15s.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Tools/wallpaper_refresh.1h.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Tools/whos-home-unifi.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/wol/wol-nas.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/yabai-viewer.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/yabai.365d.sh` | `bash` | `bash`, `yabai` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Tools/yabai_skhd.1s.sh` | `bash` | `bash`, `brew`, `yabai` | complete | likely | likely | yes | — |

#### Travel

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Travel/airspace.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Travel/commuter.365d.py` | `python3` | `python3` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Travel/gwr-wifi-status.1m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Travel/leapcard.1h.py` | `python` | `python` | complete | no | no | yes | M:defaults, R:python |
| `xbar-plugins-main/Travel/renaultze.10m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Travel/travel-time.5m.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Travel/uk_next_train.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |

#### Weather

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Weather/FlagoftheCharles.15m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Weather/Foobot.10m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Weather/GeoIPWeather.15m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Weather/KRAL.metar.5m.php` | `php` | `php` | complete | unlikely | unlikely | yes | R:php |
| `xbar-plugins-main/Weather/ambient-weather.1m.py` | `python3` | `bash`, `python3` | complete | no | no | yes | M:open |
| `xbar-plugins-main/Weather/aqi.15m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Weather/emojiWeather.30m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Weather/homeassistant.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Weather/metar.5m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Weather/netatmo.5m.go` | `go` | `go` | complete | unlikely | unlikely | no | R:go |
| `xbar-plugins-main/Weather/pirate_weather.15.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Weather/sunrise-sunset/sun.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Weather/sunrise-sunset/test_sun.py` | `uv` | `uv` | complete | unlikely | unlikely | no | R:uv |
| `xbar-plugins-main/Weather/typerlc-weather.15m.sh` | `bash` | `bash` | complete | likely | likely | no | — |
| `xbar-plugins-main/Weather/weather-alerts.1min.ts` | `deno` | `deno` | complete | unlikely | unlikely | yes | R:deno |
| `xbar-plugins-main/Weather/weather.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Weather/weather.15m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Weather/weather.1h.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Weather/wttr-in.15m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Weather/yahoo-weather.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |

#### Web

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/Web/Reddit/reddit.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/Reddit/redditnotify.30s.py` | `python` | `python` | complete | no | no | yes | M:open, R:python |
| `xbar-plugins-main/Web/Reddit/subreddit_links.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/Twitch/livestreamer-now-playing.5m.js` | `node` | `node` | complete | no | no | yes | M:osascript, R:node |
| `xbar-plugins-main/Web/Twitch/play-with-livestreamer.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/XKCD/new-xkcd.5m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/XKCD/xkcd.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/YouTube/YouTubeTicker.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/YouTube/subgap.1s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/beeminder.10m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Web/beeminder_one_goal.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/bilibili.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/bitbar-uptime_robot.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/bookmarks.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:open, M:osascript |
| `xbar-plugins-main/Web/commitstrip.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/cornify.1m.sh` | `sh` | `sh` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/counttabs.5m.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |
| `xbar-plugins-main/Web/disqus_comments.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/edd.15m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Web/faith_in_humanity_score.6h.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Web/fb-dns/001-fb_dns.5s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/feedly.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/freshdesk.3m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/git-repo-stars.1h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/googleapps.sh` | `bash` | `bash` | complete | no | no | yes | M:open, M:/Applications/ |
| `xbar-plugins-main/Web/hackernews.10m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/hololive.5m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/isItUp.5s.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/leetcode_reminder.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/mailchimp.10m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/next_train.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/nightscout.30s.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/openui5ver.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/plausible-stats.1m.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/pocket.10m.py` | `python3` | `python3` | complete | no | no | yes | M:open, M:~/Library/ |
| `xbar-plugins-main/Web/putio.5m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/reputationizer.5m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/rss.15m.php` | `php` | `php` | complete | no | no | yes | M:open, R:php |
| `xbar-plugins-main/Web/service-status.5s.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `xbar-plugins-main/Web/todays_tweets.30m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/toggl.1m.js` | `node` | `node` | complete | no | no | yes | M:pbpaste, R:node |
| `xbar-plugins-main/Web/twitter.1m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `xbar-plugins-main/Web/waniKaniStats.5m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/wanikani.15m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/weibo.1h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `xbar-plugins-main/Web/whirlpool-watched.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/wikipedia_on_this_day.12h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `xbar-plugins-main/Web/zendesk.2m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |

#### personal

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `xbar-plugins-main/personal/homecoming.1d.sh` | `bash` | `bash` | complete | no | no | yes | M:osascript |

### `swiftbar` corpus (29 plugins)

#### Cryptocurrency

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Cryptocurrency/Bitcoin/Bitcurex.10s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `swiftbar-scripts/Cryptocurrency/cryptocurrency-rates-uk.10m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |

#### Dev

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Dev/AlexaRank/alexa_rank.1h.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `swiftbar-scripts/Dev/Emacs/emacs-package-updates.1d.sh` | `sh` | `sh` | complete | likely | likely | yes | — |
| `swiftbar-scripts/Dev/Gitlab/gitlab_merge_requests.js` | `node` | `node` | complete | unlikely | unlikely | no | R:node |
| `swiftbar-scripts/Dev/Homebrew/brew-updates.1h.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `swiftbar-scripts/Dev/Homebrew/homebrewcask.1d.sh` | `bash` | `bash`, `brew` | complete | likely | likely | yes | — |
| `swiftbar-scripts/Dev/Pastebin/pastebin.1m.sh` | `bash` | `bash` | complete | likely | likely | yes | — |

#### Finance

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Finance/currency-rates.1h.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `swiftbar-scripts/Finance/currency-tracker.1h.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |

#### Lifestyle

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Lifestyle/jawbone.10m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `swiftbar-scripts/Lifestyle/life-percentage.12h.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |

#### Network

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Network/pi-hole.1m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |

#### Science

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Science/iss-overhead-check.60m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |

#### Sports

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Sports/live_tennis.1m.py` | `python3` | `python3` | complete | likely | likely | yes | — |

#### System

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/System/Battery/battery-status.20s.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `swiftbar-scripts/System/Battery/watt-meter.20s.py` | `python3` | `python3` | complete | no | no | yes | M:system_profiler |
| `swiftbar-scripts/System/Day-Night Color Profile Selector.15s.sh` | `bash` | `bash` | complete | likely | likely | yes | — |
| `swiftbar-scripts/System/active_gpu.1m.py` | `python` | `python` | complete | no | no | yes | M:system_profiler, R:python |
| `swiftbar-scripts/System/adobe-flash-update-check.60m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `swiftbar-scripts/System/cpu-temperature.5s.sh` | `bash` | `bash`, `perl`, `smc` | complete | no | no | yes | M:.app/Contents, R:perl |
| `swiftbar-scripts/System/fan-speed.5s.sh` | `bash` | `bash`, `smc` | complete | no | no | yes | M:.app/Contents |

#### Time

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Time/shiftstats.30s.py` | `python` | `python` | incomplete — E:BitBarDarkMode | unlikely | unlikely | yes | E:BitBarDarkMode, R:python |

#### Web

| plugin | interpreter | deps | features | linux | windows | URL | why |
|---|---|---|---|---|---|---|---|
| `swiftbar-scripts/Web/HackerNews/hacker_news.1m.rb` | `ruby` | `ruby` | complete | unlikely | unlikely | yes | R:ruby |
| `swiftbar-scripts/Web/HackerNews/hn_front.120m.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `swiftbar-scripts/Web/Instagram/igs.10m.py` | `python` | `python` | complete | unlikely | unlikely | yes | R:python |
| `swiftbar-scripts/Web/Instagram/social_media_stats.1h.py` | `python3` | `python3` | complete | likely | likely | yes | — |
| `swiftbar-scripts/Web/ProductHunt/producthunt-posts-votes.1h.js` | `node` | `node` | complete | unlikely | unlikely | yes | R:node |
| `swiftbar-scripts/Web/ProductHunt/producthunt-tech-hunts.1d.py` | `python3` | `python3` | complete | likely | likely | yes | — |
## Appendix C — read-through

One row per sampled plugin: what the independent reader concluded, what the final scan concluded, whether they agree, and the reader's findings. `agree` is `—` for fields the read-through did not test, `no` when §7.2 lists a disagreement.

| plugin | reader | scan | agree | findings |
|---|---|---|---|---|
| **`swiftbar-scripts/System/Battery/watt-meter.20s.py`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: derives its own interval from `sys.argv[0].split('.')[2]`, so a renamed install breaks the Refresh row; fragile: `IMPACT[cores][model]` raises `KeyError` on any model/cores pair not in the table (only 2/4/6-core Air/Pro); doc: `<xbar.dependencies>python3</xbar.dependencies>` omits the macOS-only `system_profiler` it shells out to |
| **`swiftbar-scripts/System/active_gpu.1m.py`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: `plistlib.readPlistFromString` was removed in Python 3.9, so it only runs under the macOS python2 the shebang asks for; fragile: `template_image_icon` stays undefined when `sppci_bus` is neither `spdisplays_builtin` nor `spdisplays_pcie_device`, giving `NameError` at print time; doc: `<xbar.dependencies>` is empty although `system_profiler` and python2-era plistlib are required |
| **`swiftbar-scripts/System/cpu-temperature.5s.sh`** | complete, portable, linux unlikely, windows unlikely | `complete` | no | doc: needs an external `smc` binary that the header installs by downloading a zip over plain HTTP and copying out of `smcFanControl.app/Contents/Resources`; fragile: parses `smc -k TC0P -r` through `sed` plus a `perl -ne` hex conversion, so any output change yields `0`/empty and the plugin prints `°c` alone; semantics: hardcodes `/usr/local/bin/smc` with no PATH fallback |
| **`swiftbar-scripts/System/fan-speed.5s.sh`** | complete, portable, linux likely, windows likely | `complete` | no | doc: same hardcoded `/usr/local/bin/smc` dependency as the temperature plugin; fragile: extracts `$4`/`$3` by column number from `smc` output and silently skips rows that fail `grep '^[0-9]*[.][0-9]*$'`; semantics: with `smc` missing, `FANS` stays 0 and the bar shows only the `♨︎` prefix |
| **`swiftbar-scripts/Web/HackerNews/hn_front.120m.py`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: emits `\ |
| **`swiftbar-scripts/Cryptocurrency/Bitcoin/Bitcurex.10s.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | fragile: `date -r "$timestamp"` is BSD-only and fails under GNU date; fragile: every JSON field is pulled with `egrep -o '"price": [0-9]+'`, so a renamed/reformatted field yields an empty price and `let` arithmetic errors; security: talks to the plain-HTTP `bitcurex.com` API (a defunct exchange), so the data is unauthenticated |
| **`swiftbar-scripts/Dev/AlexaRank/alexa_rank.1h.py`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | semantics: python2 only (`reload(sys)`, `sys.setdefaultencoding`, `urlparse`, `urllib.urlopen`) — it cannot even be parsed by python3; workaround: caches to `/tmp/alexa_rank_cache` instead of `$SWIFTBAR_PLUGIN_CACHE_PATH`; doc: declares `python` (gone from macOS) and hardcodes the tracked site at the bottom of the file rather than using `<xbar.var>` |
| **`swiftbar-scripts/Dev/Gitlab/gitlab_merge_requests.js`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | security: on first run it executes `npm install -g bitbar@1` (built as `npmBin() + " install -g bitbar@1"`) to install a global node package; workaround: writes `.gitlab_merge_requests.settings.json` next to the plugin (`__dirname`) instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; semantics: hardcodes user id `4557473` in the events URL and destructures five `Promise.all` results into four variables |
| **`swiftbar-scripts/Dev/Homebrew/homebrewcask.1d.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | doc: uses the `brew cask ls`/`brew cask info` subcommands that current Homebrew removed; fragile: counts casks by `grep -A 1 'Not installed'` on `brew cask info` output, so any formatting change silently reports 0; fragile: the generated `param3=<cask>` is unquoted and `for line in $brewcasklist` relies on word-splitting |
| **`swiftbar-scripts/Finance/currency-rates.1h.py`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | semantics: python2 print statements plus `urllib2` — a syntax error under python3; security: POSTs to the undocumented plain-HTTP `wu-converter.apple.com` endpoint; doc: declares `python`, an interpreter macOS no longer ships |
| **`swiftbar-scripts/Lifestyle/jawbone.10m.py`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | semantics: python2 only (`print '{0} steps'.format(...)`, `urllib2`); security: the access token is a literal `"my token"` that the user must paste into the source; doc: declares only `python` while depending on the retired Jawbone UP API |
| **`swiftbar-scripts/Network/pi-hole.1m.py`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | security: the Pi-hole auth hash is a source literal (`password = ""`) and is interpolated into `href=` menu URLs, so it appears in the address bar; workaround: derives the plugin location from `os.getcwd()` (unused value, but the pattern that breaks when the runner's cwd differs from `$SWIFTBAR_PLUGIN_PATH`); fragile: `urlopen` has no timeout and the whole menu is wrapped in a bare `except Exception` that prints the error as a menu line |
| **`swiftbar-scripts/Sports/live_tennis.1m.py`** | complete, portable, linux likely, windows likely | `complete` | yes | workaround: favourites live at `/var/tmp/bitbar_tennis_favourites.data` instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; semantics: re-invokes itself via `bash="{sys.argv[0]}" param1="-d" param2="<name>" param3="<abs path>"`, so it relies on our parser stripping the surrounding double quotes; fragile: fakes a Cloudflare `__cf_bm` cookie and parses ATP's undocumented `LiveMatchesTournaments` JSON |
| **`swiftbar-scripts/System/Day-Night Color Profile Selector.15s.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: `bash='$0'` is single-quoted and `templateImage="iVBOR…"` begins with a double quote, so both depend on quote-stripping, and the base64 carries `=` padding; workaround: day/night ICC paths are hardcoded `/Library/ColorSync/…` constants instead of `<xbar.var>`; doc: needs the third-party `customdisplayprofiles` at a fixed `/usr/local/bin` path |
| **`swiftbar-scripts/Time/shiftstats.30s.py`** | incomplete: E:BitBarDarkMode, portable, linux unlikely, windows unlikely | `incomplete: E:BitBarDarkMode` | yes | semantics: reads `os.getenv('BitBarDarkMode')` to choose its icon set, while we export `XBARDarkMode`, so it always takes the light branch; workaround: keeps lunch state in `/.lunchbreak.sst` beside the plugin instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; fragile: takes the arrival time from the first line of `/var/log/accountpolicy.log` and splits it on whitespace |
| **`swiftbar-scripts/Web/Instagram/igs.10m.py`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | semantics: python2 (`print "…" + x` style, `urllib2`, `str.encode`) so it cannot run under python3; workaround: resizes thumbnails with PIL and inlines them as base64 `image=` instead of using `image=<url>`; fragile: scrapes the `window._sharedData` blob out of the profile HTML and swallows every per-post error with `except: pass` |
| **`swiftbar-scripts/Web/ProductHunt/producthunt-posts-votes.1h.js`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | workaround: vote state is kept in `/tmp/product-hunt-bitbar-votes-data.txt` instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; security: the API token is a source literal (`config.accessToken`) that must be edited in place; semantics: the whole menu is one `console.log(displayInMenuBar + output)` string with embedded `\n`, so the 🔔 flag rewrites every line |
| **`xbar-plugins-main/Lifestyle/zoom-avs-status.1s.scpt`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: drives Zoom's menu bar through `System Events` and `localized string … in bundle`, so it needs Accessibility permission and an English Zoom; doc: `<xbar.dependencies>Applescript</xbar.dependencies>` names a language, not the required Zoom app in `/Applications`; semantics: its only setting comes from `system attribute "APP_NAME"`, i.e. the `<xbar.var>` must be exported into the environment |
| **`xbar-plugins-main/AWS/ec2-start-stop.1h.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: `bash='$0'` is single-quoted, so the value our parser sees starts with `'` and only works if quotes are stripped; fragile: `for row in $instances` and `$CMD_AWS … $json` are unquoted, so any whitespace in an EC2 Name tag breaks the `__--SEP--__` record protocol; doc: declares `awscli,jq` but the action path also needs `osascript` (macOS notification) |
| **`xbar-plugins-main/Dev/Jenkins/jenkins-agent-status.5m.sh`** | complete, portable, linux likely, windows likely | `complete` | no | doc: calls `/usr/local/bin/jq` by absolute path, so it fails with Apple-silicon Homebrew (`/opt/homebrew/bin`) or any jq reachable only via PATH; fragile: `IFS=', ' read -r -a AGENTS` splits on commas *and* spaces, so multi-word agent names break; doc: install instructions still point at `~/Library/Application Support/xbar/plugins` |
| **`xbar-plugins-main/Google/gcloud-start-stop.10m.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | fragile: `for row in $instances` re-splits on the very spaces `sed -E 's/[ ]+/__--SEP--__/g'` just replaced, so a multi-word instance name shifts the `awk -F` fields (`$6` is read as status); semantics: `bash='$0'` single-quoted plus unquoted `param1=$instance_name`; doc: sources `$HOME/.google-cloud-sdk/path.bash.inc` and only resolves gcloud under that prefix, ignoring a gcloud already on PATH |
| **`xbar-plugins-main/Music/airconnect.1d.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | workaround: detects the running process with `ps cax \ |
| **`xbar-plugins-main/Network/dnsswitcher.1d.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | security: writes executable shell scripts into `/tmp` with `cat <<EOF` and chmods them 700, then runs them through `bash=<path>`; fragile: builds each generator with `eval echo \$"${dns_name}"` (`eval` of a variably-named variable) and splits DNS output with `IFS=', '`; workaround: generated scripts go to `/tmp` instead of `$SWIFTBAR_PLUGIN_DATA_PATH` |
| **`xbar-plugins-main/Network/openvpn.5m.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: refreshes by running `open -g "bitbar://refreshPlugin?name=openvpn.*?.sh"`, a BitBar-scheme URL with a glob that our `?name=` handler does not match; security: an unquoted `expect` heredoc carries `sudo` credentials and the header recommends NOPASSWD sudo for openvpn/pkill/killall; fragile: `abspath()` derives the script path from `$0` via `cd`/`pwd -P`, and every `bash='$0'` action depends on that |
| **`xbar-plugins-main/Network/wifi-toggle-by-lid.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | workaround: keeps flag/history files as dot-files in the plugin directory instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; fragile: `cd $(dirname $0)` plus unquoted `$WIFI_INTERFACE`, `$MODE_FLAG_PATH` and `$HISTORY_PATH`; semantics: toggling runs `pmset sleepnow` / `networksetup` during the refresh pass, so menu text and side effects are interleaved |
| **`xbar-plugins-main/System/disable-sleep/disable-sleep.10s.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: depends on sibling `sudoers-setup.sh` and `bed.png`/`bed-no.png` in the same directory (multi-file, cannot be URL-installed); security: self-installs a NOPASSWD sudoers rule through an `osascript` admin prompt; doc: `<xbar.dependencies>` is empty although `pmset` and passwordless `sudo` are required |
| **`xbar-plugins-main/System/disable-sleep/setup.sh`** | incomplete: E:XBAR_PLUGINS_DIR, macos-only, linux no, windows no | `incomplete: E:XBAR_PLUGINS_DIR` | yes | doc: installer script, not a menubar plugin (no interval, no xbar output lines); workaround: hardcodes xbar's `$HOME/Library/Application Support/xbar/plugins` instead of reading `$SWIFTBAR_PLUGINS_PATH`; fragile: decides whether to `rm -rf` a directory by grepping `/bin/ls -A` output |
| **`xbar-plugins-main/System/disable-sleep/uninstall.sh`** | incomplete: E:XBAR_PLUGINS_DIR, E:XBAR_DISABLE_SLEEP_DIR, macos-only, linux no, windows no | `incomplete: E:XBAR_DISABLE_SLEEP_DIR, E:XBAR_PLUGINS_DIR` | yes | doc: uninstall script, not a menubar plugin; security: header documents installing itself via `curl … |
| **`xbar-plugins-main/System/lastpass.py`** | complete, macos-only, linux no, windows no | `complete` | yes | security: interpolates the vault email into AppleScript written to a terminal window, and dumps raw `lpass` output into `lastpass.py.error.json` in the current directory; workaround: keeps settings/state in sibling `lastpass.py.vars.json` instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; semantics: refreshes via the `xbar://app.xbarapp.com/refreshAllPlugins` URL |
| **`xbar-plugins-main/System/microphone.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | workaround: uses `$TMPDIR/${SCRIPT_NAME}.tmp` for the saved volume instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; semantics: reads the input volume before the `switch` branch runs, so the icon is computed from the pre-toggle state |
| **`xbar-plugins-main/AI/codex-reset.10m.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: reads nested JSON with `plutil -extract … raw` (macOS-only), so any API key rename silently yields `?` |
| **`xbar-plugins-main/Dev/claude_code.5m.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | security: reads the OAuth token from the login Keychain (`security find-generic-password`) and caches it in plaintext at `/tmp/.claude_swiftbar_token`; workaround: hand-rolls `/tmp` TTL caches instead of `$SWIFTBAR_PLUGIN_CACHE_PATH`; workaround: generates the bar icon as PNG in `python3 -c` and emits it via `templateImage=` |
| **`xbar-plugins-main/Email/offlineimap-notification.1s.py`** | complete, macos-only, linux no, windows no | `complete` | yes | security: builds `os.system('osascript …')` from mail From/Subject headers, so a crafted header is a shell/AppleScript injection; workaround: pickles seen-mail state into `tempfile.gettempdir()` instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; semantics: sends a notification as a side effect of every refresh |
| **`xbar-plugins-main/Lifestyle/Things/thingstoday.6s.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | fragile: splits AppleScript output with `IFS=", |
| **`xbar-plugins-main/Music/musicRating.10s.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: compares versions with `sw_vers` and `10#` arithmetic to pick Music vs iTunes; fragile: `case $rating` over unquoted osascript output, and the whole menu fails silently when Music returns an empty rating; doc: no dependency on Music/iTunes declared |
| **`xbar-plugins-main/Network/iTermSshMenu.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | security: host/user strings parsed from `~/.ssh/config` are interpolated into `osascript … write text "ssh '$2'"`; fragile: awk single-quote construction over `$HOME/.ssh/config` leaks shell quoting into the generated menu lines; doc: `<xbar.dependencies>` empty although iTerm2 is required |
| **`xbar-plugins-main/System/Battery/battery_cycles.12h.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | fragile: greps and awks `system_profiler SPPowerDataType` text, so localized output or a missing key leaves `$cycles` empty and `[ -gt ]` errors |
| **`xbar-plugins-main/System/Yubikey.30m.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: `addimage="image="$(cat …)` builds the `image=` parameter by string concatenation, so it never appears as a literal `image=` token; workaround: materialises `<issuer>.b64` sidecar files next to the plugin instead of inline `image=` values; security: passes issuer names into AppleScript and reads per-issuer URLs from `defaults read com.xbarapp.plugins.yubikey` |
| **`xbar-plugins-main/System/fan_speed.5s.js`** | complete, macos-only, linux no, windows no | `complete` | yes | doc: hardcodes `/usr/local/bin/node` and `/usr/local/bin/smc` (inside `smcFanControl.app`), so the plugin fails with no output unless both are linked there; semantics: assumes exactly 2 fans and parses `(bytes …)` from `smc -k … -r` |
| **`xbar-plugins-main/System/secure-totp.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | security: expects TOTP secrets in plaintext in `$KEYFILE` (default `$HOME/.otp`) and copies codes to the clipboard; semantics: resolves `oathtool` with `which` and invokes it as `$oathtool`, so the command only appears via a variable; doc: `KEYFILE` default is documented only in the `<xbar.var>` text |
| **`xbar-plugins-main/Time/countdown_timer_2.1s.py`** | complete, macos-only, linux no, windows no | `complete` | yes | workaround: stores remaining time in `.<script>.countdown` next to the plugin instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; security: `os.system('osascript …')` formatting of the task text is unescaped; semantics: `entry()` emits every value as `key='value'`, including `templateImage='<base64>'` |
| **`xbar-plugins-main/Tools/clipboard_bar.1d.php`** | complete, macos-only, linux no, windows no | `complete` | yes | fragile: `exec()` of `pbpaste |
| **`xbar-plugins-main/Cryptocurrency/CoinbaseBuy.1m.rkt`** | complete, portable, linux likely, windows likely | `complete` | no | doc: requires `racket` plus the non-default `rackjure` package, both outside anything installable by default; semantics: prints a single concatenated line and never emits `---` or a refresh row |
| **`xbar-plugins-main/Cryptocurrency/mempool.space`** | complete, portable, linux likely, windows likely | `complete` | yes | doc: file name carries no refresh interval, so the corpus reader must assume xbar's default; fragile: parses the fee JSON with `egrep -o '"…":[0-9]+'`, so any schema change yields empty values and `printf %ld` errors; semantics: emits `href=\"$URL\"` with the value double-quoted inside the line |
| **`xbar-plugins-main/Dev/GitHub/github_work_list.1m.mjs`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | security: `npm install -g`s `@sindresorhus/xbar`/`octokit` from the network at refresh time via `execSync`; semantics: emits structured objects through the `@sindresorhus/xbar` node module rather than text lines, so `size=` comes from `process.env.PROJECT_FONT_SIZE`; workaround: writes `.settings.json` beside the plugin instead of `$SWIFTBAR_PLUGIN_DATA_PATH` |
| **`xbar-plugins-main/Finance/001-options.1h.go`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | doc: the Yahoo Finance API key is a `"XXXXXXXXXXXX"` literal the user must edit in-source, and `go run` also has to fetch the third-party `github.com/m7shapan/njson` module — neither is installable by a URL install of one file; security: the key is sent in an `X-API-KEY` header from a committed-in-file value (placeholder here, real key once edited); semantics: `os.Setenv` overwrites `SYMBOL`/`EXPIRATION_DATE`/`STRIKE_PRICE` on every run so host configuration is ignored, and the error path is `log.Fatal`, which writes to stderr and leaves the menu bar empty. |
| **`xbar-plugins-main/Network/bandwidth_total.2s.lua`** | complete, portable, linux likely, windows likely | `complete` | no | doc: hardcodes `/usr/local/bin/ifstat` and an undeclared lua install; semantics: indexes `lines[3]`/`lines[1]` of `ifstat` output, so a different interface count or header crashes the script |
| **`xbar-plugins-main/Network/checkhosts.1m.go`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | semantics: builds `" |
| **`xbar-plugins-main/Politics/congress.1h.R`** | complete, portable, linux likely, windows likely | `complete` | no | security: installs CRAN packages and `devtools::install_github("jsowder/bitbaR")` on first run; semantics: menu lines come from bitbaR helpers (`bb_attributes(length = 40)`, `str_glue("… |
| **`xbar-plugins-main/Time/beats.1s.lisp`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | doc: needs a Common Lisp interpreter (`clisp`), which is in neither the runtime class table nor any default install; semantics: emits a single `@NNN.NN` line with no menu body, so the whole plugin is one title string |
| **`xbar-plugins-main/Weather/netatmo.5m.go`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | semantics: on any API error it prints the raw JSON response body to stdout before `log.Fatal`, so a failing poll becomes a menu line; doc: requires `gorun` plus a full Go toolchain (declared as `go, gorun`); security: OAuth client secret and refresh token are read from `<xbar.var>` storage and POSTed on every refresh |
| **`xbar-plugins-main/AWS/profile-changer.1s.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | fragile: rewrites `$HOME/.aws/credentials` and `~/.aws/config` with awk+`mv` on a 1-second timer; workaround: logs to `/tmp/aws-profile.log` instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; semantics: closes Terminal windows via osascript and relies on a generated updater script written to a sibling directory |
| **`xbar-plugins-main/Dev/Gitlab/gitlab_merge_requests.1m.js`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | security: runs `npm install -g bitbar@1` at plugin run time when the module is missing (executes remote code); workaround: keeps its own settings JSON next to the plugin instead of `$SWIFTBAR_PLUGIN_DATA_PATH`, and uses `bitbar.darkMode` instead of `XBARDarkMode`/`OS_APPEARANCE`; fragile: resolves npm by `execSync("which npm")` and requires `/usr/local/bin` on PATH |
| **`xbar-plugins-main/Dev/Tutorial/emoji.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: expects `:shortcode:` expansion in both the title line and menu lines (`emojize` on by default) to match upstream behaviour |
| **`xbar-plugins-main/Dev/clawdbar.5m.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | security: reads the Claude OAuth access token from the login Keychain via `security find-generic-password` and passes it as a `curl -H` argument, exposing it in the process list; workaround: hand-rolls a last-good cache in `~/.cache/clawdbar` instead of `$SWIFTBAR_PLUGIN_CACHE_PATH`, and draws a PNG because truecolor ANSI is unavailable (`image=` already exists); doc: Pillow/python3 discovery probes `/opt/homebrew`, `/usr/local`, conda paths |
| **`xbar-plugins-main/Dev/tail.5s.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | fragile: `tail -n $VAR_LINES $VAR_FILE` leaves both values unquoted, so a path with spaces breaks |
| **`xbar-plugins-main/Lifestyle/ZoomsToday/zooms-today.1h.sh`** | complete, macos-only, linux no, windows no | `complete` | no | doc: `icalBuddy` and the bundled `open-zoom.sh` are macOS-only, and the script hard-codes `\/Users\/$whoami` and the `.bitbar` plugin dir; fragile: one unanchored `sed -E` with unescaped dots in `.zoom.us` parses the whole icalBuddy output; semantics: menu lines (including `bash=`/`param1=`) are produced by sed replacement, so click actions depend on that substitution matching |
| **`xbar-plugins-main/Lifestyle/transmission.4m.py`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | security: the Transmission password is retrieved from keyring and concatenated into `shell=True` command strings (`--auth user:password`), visible in `ps`; fragile: every call interpolates unquoted host/port/torrent-id into a shell string, and `info_lines[0]`/`[-1]` are indexed without a bounds check; semantics: click actions invoke `/usr/bin/python` explicitly, so the python2 interpreter path must already exist |
| **`xbar-plugins-main/Music/spotctl.10s.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | workaround: hand-rolls truncation with `sed -E "s/(.{20}).*/\1…/"` where `length=` already does it; fragile: parses `spotctl status` by fixed line numbers (`sed -n 4p`, `cut -c 8-`), so any formatting change silently mislabels fields; doc: no `<xbar.dependencies>` even though `spotctl` must be installed and configured |
| **`xbar-plugins-main/Network/bandwidth_primary.1s.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | fragile: `get_ifstat ${VAR_NETWORK_INTERFACE}` is unquoted, and the script hard-fails on a hard-coded `/usr/local/bin/ifstat` existence test (wrong for arm64 Homebrew at `/opt/homebrew`); semantics: blocks for 0.5 s per refresh inside the plugin rather than using the app's interval |
| **`xbar-plugins-main/Network/vpn-next.2s.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | semantics: reads only `$XBARDarkMode` (`"true"` literal) and ignores `OS_APPEARANCE`, and uses `bash='$0'` for its own action items, which breaks when the plugin is reached through the symlink it creates; workaround: `install_symlink` hand-rolls plugin installation and `<name>.<interval>.sh` naming that the app already does; fragile: `ls -l` parsing plus `readlink -f ${BASH_SOURCE}` (unquoted) for the self path |
| **`xbar-plugins-main/System/downloads.1h.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | security: the first item runs `curl -L -O $url` on a user-typed URL and then `open`s it; fragile: `DOWNLOADS=$(ls -t ...)` and the awk line builder assume filenames contain no spaces or ` |
| **`xbar-plugins-main/System/memusage.5s.py`** | complete, macos-only, linux no, windows no | `complete` | yes | doc: depends on macOS-only `vm_stat` and BSD `ps -caxm -orss,comm`, but `<xbar.dependencies>` declares only `python`; fragile: splits `ps`/`vm_stat` text output and indexes `vmStats["Pages wired down"]` etc. without checking the keys exist |
| **`xbar-plugins-main/.test.py`** | complete, portable, linux likely, windows likely | `complete` | yes | doc: this is the repository's own lint/metadata harness, not a menu plugin (no `<xbar.*>` tags of its own, output is CI PASS/ERR text), so its "verdict" is not a real plugin surface; semantics: it reaches the network itself (`urlopen` on `<xbar.image>`) and shells out to shellcheck/jshint/etc. |
| **`xbar-plugins-main/Cryptocurrency/Dogecoin/doge-usd.py`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: indexes the `bytes` returned by `urlopen(...).read()` as a dict (`result['ticker']`) and compares it against a string, so it raises `TypeError` before printing anything; doc: targets the retired cryptonator API and declares no dependencies |
| **`xbar-plugins-main/Cryptocurrency/coinmarketcap.30m.py`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: reads `SORT_CRITERIA`, `CRYPTO_TYPE` and `TIME_SCALE` without the `VAR_` prefix the app exports, so those three `<xbar.var>` settings are silently ignored; fragile: `show_coins()` returns `None` on a request error and `__main__` then indexes `coins[0]`; doc: the third-party `requests` package is not in `<xbar.dependencies>` |
| **`xbar-plugins-main/Dev/Gitlab/gitlab_ci.1m.py`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | security: a GitLab private token is hard-coded in the source and appended to the request URL as a query parameter; semantics: python2-only syntax (`iteritems`, `print` statements) behind `#!/usr/bin/env python`; fragile: `jobsArray.count` is a method, not a length (the guard is always truthy) and trailing-comma `print`s emit stray spaces |
| **`xbar-plugins-main/Dev/checkRedisMemory.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | fragile: `ssh $HOST "…"` leaves the host unquoted and opens an SSH session on every refresh; doc: the documented `ssh_askpass` helper is the macOS-only `mac-ssh-askpass`, so the dependency is not portable despite the script itself being POSIX; security: relies on an out-of-band askpass binary to supply SSH credentials |
| **`xbar-plugins-main/Environment/conda-envs.15m.py`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: click items are `bash=source param1=activate param2=<env>`, i.e. they invoke the `source` builtin as the command, which only works if the runner executes the value through a shell; workaround: spawns `terminal=true` sessions where `shell=`/`refresh` could be used; doc: `CONDA_PATH` is hard-coded to `~/anaconda/bin/conda` |
| **`xbar-plugins-main/Lifestyle/digital-zeitgebers.30m.py`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: `print(outputs)` emits the raw Python list repr (`['…', '…', '…']`) as a menu line above the real title; doc: `bedtime`/`wakeup_time` must be edited in the source (settings are not exposed as `<xbar.var>`) |
| **`xbar-plugins-main/Network/bandwidth-test.2h.sh`** | complete, portable, linux likely, windows likely | `complete` | yes | fragile: if neither `/usr/local/bin/speedtest-cli` nor `~/bin/speedtest-cli` exists the plugin prints an empty menu with no error branch; doc: hard-coded absolute paths mean a Homebrew arm64 install (`/opt/homebrew/bin`) is never found |
| **`xbar-plugins-main/Network/zerotier-status.1s.py`** | complete, macos-only, linux no, windows no | `complete` | no | semantics: persists state by reading and rewriting `<plugin>.vars.json` beside the plugin file (upstream xbar var storage) and shells out to itself with `shell=` using an absolute path; workaround: writes raw ANSI escapes (`\u001b[32m`) into submenu text where `color=`/`ansi=true` already exist; security: requires passwordless sudo for `/usr/local/bin/zerotier-cli` and builds `sudo … listnetworks` with `shell=True` |
| **`xbar-plugins-main/System/power-wattage-advanced.30m.sh`** | complete, macos-only, linux no, windows no | `complete` | yes | doc: depends on `ioreg` and `lldb` but `<xbar.dependencies>` is empty; fragile: pipes ioreg hex through `xargs -I % lldb --batch` and slices the result with `cut -c 6-9`, so any lldb output-format change yields garbage; semantics: four chained pipelines per refresh make a 30-minute plugin shell out to a debugger twice |
| **`xbar-plugins-main/Time/timetable.1m.py`** | complete, portable, linux likely, windows likely | `complete` | yes | semantics: `locate_event()` reads the module-global `table` instead of its `timetable` argument, so the menu only works because the global is assigned before the call; doc: `<xbar.dependencies>` says `python` while the shebang is `python3`, and the default `VAR_TIMETABLE_FILE` is a placeholder that makes the plugin hard-exit with an error card; workaround: relies on the host exporting `<xbar.var>` values (`VAR_*`), which no other platform-level fallback covers. |
| **`xbar-plugins-main/Weather/emojiWeather.30m.js`** | complete, portable, linux unlikely, windows unlikely | `complete` | yes | doc: `<xbar.dependencies>axios` is not installable by the plugin — `require('axios')` throws unless the user has it globally; semantics: emits `:sunny:`/`:cloud:` shortcodes and expects the host to expand them (our native knob is `emojize=`), and the catch branch prints the raw error object as a menu line. |
| **`xbar-plugins-main/Network/NetProfiles.1m.sh`** | incomplete: P:sfimage, macos-only, linux no, windows no | `incomplete: P:sfimage` | yes | semantics: `SCRIPT_PATH` is hard-coded to `~/Documents/SwiftBar/Plugins/NetProfiles.1m.sh`, so every `bash=` action points at a path that does not exist under any other plugin directory; workaround: keeps profiles/current state in `~/.config/netprofiles` instead of `$SWIFTBAR_PLUGIN_DATA_PATH`; doc: declares `python3, networksetup` but silently writes a `profiles.json` on first run. |
| **`xbar-plugins-main/Network/nfs.30s.sh`** | incomplete: P:sfimage, macos-only, linux no, windows no | `incomplete: P:sfimage` | yes | security: builds a privileged `do shell script` by string concatenation (`printf %q` + AppleScript escaping) that is handed to `osascript … with administrator privileges`; semantics: dispatches on `param1`/`param2` and re-invokes itself via `$SELF`, so a relocated plugin loses every action; workaround: uses `sfimage=` status dots where `image=`/Phosphor icons are native. |
| **`xbar-plugins-main/AI/claude-usage-monitor.5m.py`** | incomplete: P:sfimage, macos-only, linux no, windows no | `incomplete: P:sfimage` | yes | security: reads Claude Code's OAuth token from the login Keychain, refreshes it, and writes new credentials back (token passed on stdin, not argv); doc: needs the external `ccusage` binary plus a Claude Code login, and hard-codes `/opt/homebrew`, `/usr/local`, nvm paths; semantics: actions are dispatched by `param1`/`param2` on its own absolute path. |
| **`xbar-plugins-main/Dev/clickup-my-tasks.5m.py`** | incomplete: P:sfimage, macos-only, linux no, windows no | `incomplete: P:sfimage` | yes | semantics: `clean()` rewrites `\ |
| **`xbar-plugins-main/Dev/treeswitch.10s.sh`** | incomplete: P:sfimage, macos-only, linux no, windows no | `incomplete: P:sfimage` | yes | workaround: keeps config, pids, logs and PR cache in `~/.treeswitch` instead of `$SWIFTBAR_PLUGIN_DATA_PATH`/`$SWIFTBAR_PLUGIN_CACHE_PATH`; semantics: gates the `sfimage=` menu-bar line on `$SWIFTBAR` and uses zsh-only expansions (`${0:A}`, `${(q)dir}`), so output differs per host; fragile: derives process groups from `lsof`/`ps -o pgid` and parses `git … --porcelain` text. |
| **`xbar-plugins-main/Music/itunes.10s.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | workaround: embeds album art as base64 in `image=` where the native `image=`/Phosphor path already exists; fragile: `bash='$0 'param1=playpause` concatenates a quoted path with an unseparated `param1`; semantics: caches artwork in the user temp dir keyed by a `sed`-mangled album/artist name. |
| **`xbar-plugins-main/Music/music-controls-info.10s.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | workaround: builds every row with `length=`/`image=` (already native) yet still hand-rolls `sort -f`, `xxd` and a perl hex decoder to read the cmus cache; fragile: parses `pgrep -x` PIDs and `sort` output where a locale change reorders the library; doc: `<xbar.dependencies>perl` omits `cmus-remote`, `xxd` and `openssl` that the code actually calls. |
| **`xbar-plugins-main/Music/music-controls-like.10s.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | workaround: base64 icons passed through `image=`; semantics: chooses its target app by `pgrep -x` on five process names and silently exits when none match. |
| **`xbar-plugins-main/Music/music-controls-next.10s.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | workaround: base64 icons passed through `image=`; semantics: source selection depends on `pgrep -x` results, so the emitted `param1` action varies per refresh. |
| **`xbar-plugins-main/Music/music-controls-playpause.10s.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | workaround: base64 icons passed through `image=`; semantics: source selection depends on `pgrep -x` results. |
| **`xbar-plugins-main/Music/music-controls-previous.10s.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | workaround: base64 icons passed through `image=`; semantics: `pianobar` is matched then dropped with `exit`, leaving no menu line at all; fragile: `pgrep -x` on unquoted-expanded names. |
| **`xbar-plugins-main/Music/music.10s.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | workaround: base64 album art in `image=` and hand-built colors instead of theming; fragile: `bash='$0 'param1=playpause` leaves no separator between the quoted path and the parameter; semantics: artwork temp file is keyed by a `sed`-stripped album name, so two albums collide. |
| **`xbar-plugins-main/System/appearance-options.1d.sh`** | incomplete: E:BitBarDarkMode, macos-only, linux no, windows no | `incomplete: E:BitBarDarkMode` | yes | semantics: restarts the host app with `tell application "BitBar" to quit/activate`, which targets a process that does not exist under any other host; workaround: ships a base64 TIFF for `templateImage=` instead of a Phosphor/image asset; doc: declares only `bash` while requiring `osascript` and, optionally, `nshift`. |
| **`xbar-plugins-main/System/lock-screen.10h.sh`** | complete, macos-only, linux no, windows no | `incomplete: E:OSVER` | no | semantics: needs Accessibility permission for the keystroke (`key code 12 using {control down, command down}`) and otherwise falls back to a hard-coded `/System/Library/CoreServices/.../CGSession -suspend`; doc: `<xbar.dependencies>` is empty although `sw_vers` and `osascript` are required. |
| **`xbar-plugins-main/Cryptocurrency/SurBTC-Ticker.10m.sh`** | incomplete: E:BitBarDarkMode, portable, linux likely, windows likely | `incomplete: E:BitBarDarkMode` | yes | fragile: extracts numbers from JSON with `egrep -o` + chained `sed`, including a `: L` loop to insert thousands separators; doc: `<xbar.dependencies>bash<xbar.dependencies>` is malformed (no closing `/`), so a strict tag parser drops it. |
| **`xbar-plugins-main/Cryptocurrency/Vertcoin/vtc-btc-bittrex_detail.30s.sh`** | incomplete: E:BitBarDarkMode, portable, linux likely, windows likely | `incomplete: E:BitBarDarkMode` | yes | fragile: greps `"Last":`/`"Ask":` decimals out of the raw API body instead of parsing JSON; doc: `<xbar.abouturl>` points at `https://www.vertcoin.org/bitbar.abouturl` (a placeholder, not a page); semantics: `BitBarDarkMode` is assigned but never used, so the dark-mode branch is dead. |
| **`xbar-plugins-main/Dev/Tutorial/is_bitbar.sh`** | incomplete: E:BitBar, portable, linux likely, windows likely | `incomplete: E:BitBar` | yes | semantics: branches on whether the host exports `$BitBar`, so under any host that does not it always prints "In Terminal" regardless of where it runs; doc: the description refers to `$BITBAR` while the code reads `$BitBar`. |
| **`xbar-plugins-main/Dev/Tutorial/is_darkmode.sh`** | incomplete: E:BitBarDarkMode, portable, linux likely, windows likely | `incomplete: E:BitBarDarkMode` | yes | doc: `<xbar.dependencies>` is empty and the description says a host restart is required; semantics: assumes `BitBarDarkMode` is refreshed only at startup, so the reported mode can be stale after a theme switch. |
| **`xbar-plugins-main/Dev/ark-usage.5m.sh`** | incomplete: E:OSTYPE, portable, linux unlikely, windows unlikely | `incomplete: E:OSTYPE` | yes | workaround: caches JSON in `/tmp/ark-usage-xbar-cache.json` with its own TTL instead of `$SWIFTBAR_PLUGIN_CACHE_PATH`; fragile: compares floats through `bc -l` in `(( ))` and picks the nvm bin dir with `ls -d … |
| **`xbar-plugins-main/Lifestyle/Trello/trello_notifications.15m.sh`** | incomplete: E:BitBar, portable, linux likely, windows likely | `incomplete: E:BitBar` | yes | security: API key and token are written in cleartext to `~/.bitbar_trello` (default mode, no `chmod`); workaround: truncates notification text with bash substring arithmetic where `length=` exists; fragile: assembles menu parameters by unquoted string concatenation (`$itemProperties color="$color`) and reads config with `source`. |
