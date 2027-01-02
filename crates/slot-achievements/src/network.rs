use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::storage::{self, Auth, Config, Game, Store, Unlock};
use crate::{same_console, wake_evaluator, Notice, Status, SyncDetail, SyncStatus};

const API: &str = "https://retroachievements.org/dorequest.php";
const VERSION: &str = "12.5.0";
/// The server stores an accepted unlock in a queue of its own: until then a
/// session may not list it, which is no reset.
const LISTED_AFTER: Duration = Duration::from_secs(600);

pub(crate) struct Load {
    pub generation: u64,
    pub path: PathBuf,
    pub console: u32,
    /// The running core as `Name/version`, for the User-Agent.
    pub core: Option<String>,
}

pub(crate) struct Prepared {
    pub generation: u64,
    pub hash: String,
    pub game: Game,
    pub unlocked: BTreeSet<u32>,
}

/// F10 responsiveness: cached and online game definitions must activate as
/// soon as HTTP has prepared them. A silent game may have NO new frames to
/// signal the evaluator, so do not defer this to the 250ms idle watchdog.
pub(crate) fn signal_prepared(
    prepared: &mpsc::Sender<Prepared>,
    wake: &mpsc::SyncSender<()>,
    item: Prepared,
) {
    if prepared.send(item).is_ok() {
        wake_evaluator(wake);
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Failure {
    Network,
    Rejected,
    /// The server will never take this one: asking again changes nothing.
    Refused,
    Authentication,
    Invalid,
}

pub(crate) trait Transport {
    /// The core the next requests come from (`Name/version`), or None.
    fn set_core(&mut self, _core: Option<&str>) {}
    fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, Failure>;
    fn badge(&mut self, _name: &str) -> Result<Vec<u8>, Failure> {
        Err(Failure::Invalid)
    }
    fn game_icon(&mut self, _id: &str) -> Result<Vec<u8>, Failure> {
        Err(Failure::Invalid)
    }
}

pub(crate) struct Http {
    agent: ureq::Agent,
    user_agent: String,
    api: String,
}

/// RetroAchievements asks emulators to name themselves, the core that runs
/// the game and rcheevos: `slot/3.5.0 (Android) mGBA/0.11 rcheevos/12.5.0`.
pub(crate) fn user_agent(core: Option<&str>) -> String {
    let mut agent = format!("slot/{} (Android)", env!("CARGO_PKG_VERSION"));
    if let Some(core) = core {
        agent.push(' ');
        agent.push_str(core);
    }
    agent.push_str(" rcheevos/");
    agent.push_str(VERSION);
    agent
}

/// `Name/version` from a core's own strings: spaces would split it into
/// several products, and only printable ASCII is valid in a header.
pub(crate) fn core_clause(name: &str, version: &str) -> Option<String> {
    let clean = |text: &str, space: &str| text.trim().replace(' ', space)
        .chars().filter(|c| c.is_ascii_graphic()).take(40).collect::<String>();
    let name = clean(name, "");
    if name.is_empty() {
        return None;
    }
    let version = clean(version, "_");
    Some(if version.is_empty() { name } else { format!("{name}/{version}") })
}

impl Http {
    pub(crate) fn new() -> Self {
        Self::at(API)
    }

    pub(crate) fn at(api: &str) -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(5)))
                .max_redirects(0)
                .build()
                .into(),
            user_agent: user_agent(None),
            api: api.into(),
        }
    }
}

/// An image the server says it does not have is not a network problem:
/// the badge queue stops asking for it instead of retrying forever.
fn image_failure(error: ureq::Error) -> Failure {
    match error {
        ureq::Error::StatusCode(404 | 410) => Failure::Rejected,
        _ => Failure::Network,
    }
}

impl Transport for Http {
    fn set_core(&mut self, core: Option<&str>) {
        self.user_agent = user_agent(core);
    }
    fn game_icon(&mut self, id: &str) -> Result<Vec<u8>, Failure> {
        // Strict numeric ImageIcon identifier; never accept caller-supplied URL.
        if id.is_empty() || id.len() > 12 || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Failure::Invalid);
        }
        self.agent
            .get(format!("https://media.retroachievements.org/Images/{id}.png"))
            .header("User-Agent", &self.user_agent)
            .call()
            .map_err(image_failure)?
            .body_mut()
            .with_config()
            .limit(crate::badges::MAX_BYTES)
            .read_to_vec()
            .map_err(|_| Failure::Invalid)
    }
    fn badge(&mut self, name: &str) -> Result<Vec<u8>, Failure> {
        crate::badges::path(std::path::Path::new(""), name).ok_or(Failure::Invalid)?;
        self.agent
            .get(format!(
                "https://media.retroachievements.org/Badge/{name}.png"
            ))
            .header("User-Agent", &self.user_agent)
            .call()
            .map_err(image_failure)?
            .body_mut()
            .with_config()
            .limit(crate::badges::MAX_BYTES)
            .read_to_vec()
            .map_err(|_| Failure::Invalid)
    }
    fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, Failure> {
        let form: Vec<_> = fields.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let mut response = self
            .agent
            .post(&self.api)
            .config()
            .http_status_as_error(false)
            .build()
            .header("User-Agent", &self.user_agent)
            .send_form(form)
            .map_err(|_| Failure::Network)?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_json();
        answer(status, body.map_err(|_| Failure::Invalid))
    }
}

/// What the server said under this HTTP status. RetroAchievements refuses
/// with a 4xx and says why in the usual JSON: that is an answer, not a lost
/// connection. A busy or unreachable server is one (rcheevos'
/// rc_client_should_retry), and so is any error page without that JSON.
fn answer(status: u16, body: Result<Value, Failure>) -> Result<Value, Failure> {
    if (200..300).contains(&status) {
        return body;
    }
    if matches!(status, 408 | 429 | 502..=504 | 521..=525) {
        return Err(Failure::Network);
    }
    match body {
        Ok(mut value) if value["Success"].is_boolean() => {
            if value["Status"].is_null() {
                value["Status"] = status.into();
            }
            Ok(value)
        }
        _ => Err(Failure::Network),
    }
}

fn success(value: Value) -> Result<Value, Failure> {
    if value.get("Success") == Some(&Value::Bool(true)) {
        Ok(value)
    } else {
        Err(Failure::Rejected)
    }
}

fn call(
    http: &mut impl Transport,
    auth: &Auth,
    request: &str,
    extra: &[(&str, String)],
) -> Result<Value, Failure> {
    let mut fields = vec![
        ("r", request.into()),
        ("u", auth.username.clone()),
        ("t", auth.token.clone()),
    ];
    fields.extend_from_slice(extra);
    success(http.call(&fields)?)
}

fn login(
    http: &mut impl Transport,
    config: &Config,
    remembered: Option<&Auth>,
) -> Result<Auth, Failure> {
    let mut fields = vec![("r", "login2".into()), ("u", config.username.clone())];
    if !config.token.is_empty() {
        fields.push(("t", config.token.clone()));
    } else if let Some(auth) = remembered {
        fields.push(("t", auth.token.clone()));
    } else {
        fields.push(("p", config.password.clone()));
    }
    let response = match http.call(&fields).and_then(success) {
        Err(Failure::Rejected) if config.token.is_empty() && !config.password.is_empty() => {
            // A remembered token can expire. An explicitly supplied password can renew it.
            success(http.call(&[
                ("r", "login2".into()),
                ("u", config.username.clone()),
                ("p", config.password.clone()),
            ])?)?
        }
        result => result?,
    };
    let username = response["User"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Failure::Invalid)?;
    let token = response["Token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Failure::Invalid)?;
    Ok(Auth {
        username: username.into(),
        token: token.into(),
    })
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Unlocks not sent yet that never cut a wait short: true once for each.
pub(crate) fn new_unlocks(unlocks: &std::collections::BTreeMap<u32, crate::storage::Unlock>,
                          hurried: &mut BTreeSet<u32>) -> bool {
    unlocks.values().filter(|u| !u.synced && hurried.insert(u.id)).count() > 0
}

/// The oldest unlock the server dates. It cuts an older age down to this one,
/// then finds that the signature, made with the real age, does not match: the
/// unlock is dated today and reported as badly signed.
const OLDEST_UNLOCK: u64 = 14 * 24 * 60 * 60;

/// Matches rc_api_init_award_achievement_request, including the original unlock age.
pub(crate) fn award(
    http: &mut impl Transport,
    auth: &Auth,
    unlock: &Unlock,
    now: u64,
) -> Result<(), Failure> {
    let age = now
        .saturating_sub(unlock.earned_at)
        .min(OLDEST_UNLOCK);
    let mut signature = format!("{}{}0", unlock.id, auth.username);
    if age > 0 {
        signature.push_str(&format!("{}{age}", unlock.id));
    }
    let mut extra = vec![
        ("a", unlock.id.to_string()),
        ("h", "0".into()),
        ("m", unlock.hash.clone()),
        ("v", format!("{:x}", md5::compute(signature))),
    ];
    if age > 0 {
        extra.push(("o", age.to_string()));
    }
    let mut fields = vec![
        ("r", "awardachievement".into()),
        ("u", auth.username.clone()),
        ("t", auth.token.clone()),
    ];
    fields.extend(extra);
    let response = http.call(&fields)?;
    // A retry after a lost response may say the server already has this unlock.
    if response["Success"] == true
        || response["Error"]
            .as_str()
            .is_some_and(|s| s.starts_with("User already has"))
    {
        Ok(())
    } else if response["Success"] == false
        && matches!(response["Status"].as_u64(), Some(400 | 403 | 404 | 409 | 410 | 422))
    {
        Err(Failure::Refused)
    } else {
        Err(Failure::Rejected)
    }
}

/// An unlock is waiting for the server, other than those it refused.
fn unlocks_to_send(store: &Mutex<Store>, refused: &BTreeSet<u32>) -> bool {
    store.lock().unwrap().unlocks.values().any(|u| !u.synced && !refused.contains(&u.id))
}

fn unlocked(response: &Value) -> Result<BTreeSet<u32>, Failure> {
    let mut ids = BTreeSet::new();
    for field in ["Unlocks", "HardcoreUnlocks"] {
        // Like rc_api_process_start_session_response, accept omitted empty lists.
        if response[field].is_null() {
            continue;
        }
        let entries = response[field].as_array().ok_or(Failure::Invalid)?;
        for entry in entries {
            let id = entry["ID"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or(Failure::Invalid)?;
            ids.insert(id);
        }
    }
    Ok(ids)
}

/// What can go through now (`Status::work`). Nothing after a failure: the next
/// try is far away, and nobody should keep a handheld awake for it.
fn work_now(status: &Status, unlocks: bool, cache: bool) {
    let stopped = matches!(status.get(), SyncStatus::Offline | SyncStatus::Attention);
    let work = if stopped { 0 } else {
        u8::from(unlocks) * crate::WORK_UNLOCKS + u8::from(cache) * crate::WORK_CACHE
    };
    status.work.store(work, std::sync::atomic::Ordering::Release);
}

struct Active {
    generation: u64,
    hash: String,
    console: u32,
    ready: bool,
    online: bool,
    last_ping: Instant,
}

fn prefetch(
    http: &mut impl Transport,
    auth: &Auth,
    dir: &std::path::Path,
    hash: &str,
    console: u32,
) -> Result<Game, Failure> {
    let resolved = call(http, auth, "gameid", &[("m", hash.into())])?;
    let id = resolved["GameID"].as_u64().ok_or(Failure::Invalid)?;
    let (game, ids) = if id == 0 {
        (
            Game {
                presence: String::new(),
                id: 0,
                console,
                title: "No achievements for this ROM".into(),
                image_icon: String::new(),
                achievements: vec![],
            },
            BTreeSet::new(),
        )
    } else {
        let patch = call(http, auth, "patch", &[("g", id.to_string())])?;
        let game: Game =
            serde_json::from_value(patch["PatchData"].clone()).map_err(|_| Failure::Invalid)?;
        if !same_console(console, game.console) || u64::from(game.id) != id {
            return Err(Failure::Invalid);
        }
        let unlocks = call(
            http,
            auth,
            "unlocks",
            &[("g", id.to_string()), ("h", "0".into())],
        )?;
        let ids: BTreeSet<u32> =
            serde_json::from_value(unlocks["UserUnlocks"].clone()).map_err(|_| Failure::Invalid)?;
        (game, ids)
    };
    storage::write(&dir.join(format!("{hash}.json")), &(&game, ids))
        .map_err(|_| Failure::Invalid)?;
    Ok(game)
}

/// Durable window prevents repeated launches from bypassing the server's
/// bulk-preparation budget. A reservation is persisted before making HTTP calls.
#[derive(Default, Serialize, Deserialize)]
struct PrefetchBudget {
    attempts: Vec<u64>,
}
impl PrefetchBudget {
    const WINDOW: u64 = 30 * 60;
    const LIMIT: usize = 100;

    fn reserve(&mut self, dir: &std::path::Path, at: u64) -> Result<bool, Failure> {
        self.attempts.retain(|t| *t <= at && at.saturating_sub(*t) < Self::WINDOW);
        if self.attempts.len() >= Self::LIMIT { return Ok(false); }
        self.attempts.push(at);
        if storage::write(&dir.join("smart-prefetch-budget.json"), self).is_err() {
            self.attempts.pop();
            return Err(Failure::Invalid);
        }
        Ok(true)
    }

    fn exhausted(&self, at: u64) -> bool {
        self.attempts.iter().filter(|&&t| t <= at && at.saturating_sub(t) < Self::WINDOW)
            .count() >= Self::LIMIT
    }
}

fn already_prepared(dir: &std::path::Path, hash: &str, console: u32) -> bool {
    storage::read::<(Game, BTreeSet<u32>)>(&dir.join(format!("{hash}.json")))
        .is_ok_and(|(game, _)| same_console(console, game.console))
}

/// Older prepared PatchData can lack ImageIcon, although the ROM and award
/// cache are complete. Repair only the missing game icon metadata; never
/// refresh unlocks, create a session, or touch the offline award ledger.
#[derive(Default, Serialize, Deserialize)]
struct IconRefreshJournal {
    // ROM hash -> (RA GameID, last successful check). A game without an
    // official image must not be fetched on every launch.
    checked: BTreeMap<String, (u32, u64)>,
}
impl IconRefreshJournal {
    const FILE: &'static str = "icon-refresh-checks-v1.json";
    const RETRY_AFTER: u64 = 7 * 24 * 60 * 60;

    fn load(dir: &std::path::Path) -> Self {
        storage::read(&dir.join(Self::FILE)).unwrap_or_default()
    }

    fn needs_refresh(&self, dir: &std::path::Path, hash: &str, console: u32, at: u64) -> bool {
        let Ok((game, _)) =
            storage::read::<(Game, BTreeSet<u32>)>(&dir.join(format!("{hash}.json")))
        else { return false };
        same_console(console, game.console) && game.id != 0
            && crate::badges::game_icon_path(dir, &game.image_icon).is_none()
            && self.checked.get(hash).is_none_or(|(id, checked_at)| {
                *id != game.id || at.saturating_sub(*checked_at) >= Self::RETRY_AFTER
            })
    }

    fn record(&mut self, dir: &std::path::Path, hash: &str, id: u32, at: u64)
        -> Result<(), Failure>
    {
        let before = self.checked.insert(hash.into(), (id, at));
        if storage::write(&dir.join(Self::FILE), self).is_err() {
            if let Some(old) = before { self.checked.insert(hash.into(), old); }
            else { self.checked.remove(hash); }
            return Err(Failure::Invalid);
        }
        Ok(())
    }
}

fn repair_missing_game_icon(
    http: &mut impl Transport,
    auth: &Auth,
    dir: &std::path::Path,
    hash: &str,
    console: u32,
) -> Result<Game, Failure> {
    let file = dir.join(format!("{hash}.json"));
    let (mut game, ids): (Game, BTreeSet<u32>) =
        storage::read(&file).map_err(|_| Failure::Invalid)?;
    if !same_console(console, game.console) || game.id == 0 { return Err(Failure::Invalid); }
    let patch = call(http, auth, "patch", &[("g", game.id.to_string())])?;
    let data = &patch["PatchData"];
    if data["ID"].as_u64() != Some(u64::from(game.id))
        || data["ConsoleID"].as_u64() != Some(u64::from(game.console)) {
        return Err(Failure::Invalid);
    }
    let icon = data["ImageIcon"].as_str().unwrap_or_default();
    if crate::badges::game_icon_path(dir, icon).is_some() {
        game.image_icon = icon.into();
        // Keep the existing achievements and server unlock set exactly as-is.
        storage::write(&file, &(&game, &ids)).map_err(|_| Failure::Invalid)?;
    }
    Ok(game)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    root: PathBuf,
    config: Config,
    store: Arc<Mutex<Store>>,
    loads: mpsc::Receiver<Option<Load>>,
    smart_hashes: mpsc::Receiver<(String, u32)>,
    prepared: mpsc::Sender<Prepared>,
    wake: mpsc::SyncSender<()>,
    notices: mpsc::Sender<Notice>,
    status: Arc<Status>,
    shutdown: Arc<std::sync::atomic::AtomicBool>,
    mut http: impl Transport,
) {
    let dir = store.lock().unwrap().dir.clone();
    let mut auth: Option<Auth> = storage::read(&dir.join("auth.json")).ok();
    let mut verified = false;
    let mut active: Option<Active> = None;
    let mut next_attempt = Instant::now();
    let mut delay = 30;
    let mut warned = false;
    let mut last_award = 0;
    let mut deferred_awards: BTreeSet<u32> = store.lock().unwrap().unlocks.values()
        .filter(|u| !u.synced).map(|u| u.id).collect();
    // Unlocks that already cut a wait short: each new one is sent at once,
    // even while the worker waits after an error, but only once.
    let mut hurried: BTreeSet<u32> = BTreeSet::new();
    // Unlocks the server refused for good (an achievement deleted or demoted
    // since): RetroArch drops them. They stay in the ledger and are asked
    // once more the next time slot. starts.
    let mut refused: BTreeSet<u32> = BTreeSet::new();
    // When each unlock was accepted: the server lists it a little later.
    let mut accepted: BTreeMap<u32, Instant> = BTreeMap::new();
    let mut library = crate::library::pending(&root, &dir, now());
    let mut library_total = library.len();
    let mut library_failed = false;
    // The last pass failed only on one ROM of the library, not on the account.
    let mut item_failed;
    let mut rescanned = Instant::now();
    let mut badges = crate::badges::Queue::new(&dir);
    let mut smart_queue: VecDeque<(String, u32)> = VecDeque::new();
    let mut queued_hashes: BTreeSet<String> = BTreeSet::new();
    let mut smart_total = 0usize;
    let mut quota_logged = false;
    let mut icon_refresh = IconRefreshJournal::load(&dir);
    let quota_file = dir.join("smart-prefetch-budget.json");
    let mut budget: PrefetchBudget = if quota_file.exists() {
        // Fail closed if the quota journal is corrupted: repeated restarts
        // must not bypass the server's request budget.
        storage::read(&quota_file).unwrap_or_else(|_| PrefetchBudget {
            attempts: vec![now(); PrefetchBudget::LIMIT],
        })
    } else { PrefetchBudget::default() };
    loop {
        // Stop accepting fresh HTTP work on account logout. An in-flight
        // request may take up to the five-second global ureq timeout, but
        // auth must remain on disk until this worker exits completely.
        if shutdown.load(std::sync::atomic::Ordering::Acquire) { return; }
        // Android SAF fingerprints arrive independently of opening a game.
        // Keep the HTTP queue small and deduplicated, with no ROM bytes retained.
        for (hash, console) in smart_hashes.try_iter().take(32) {
            if !crate::supported_console(console) || hash.len() != 32 ||
                !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let hash = hash.to_ascii_lowercase();
            if (already_prepared(&dir, &hash, console)
                    && !icon_refresh.needs_refresh(&dir, &hash, console, now()))
                || queued_hashes.contains(&hash)
                || smart_queue.len() >= 5000
            {
                continue;
            }
            if smart_queue.is_empty() && !badges.pending() { smart_total = 0; }
            queued_hashes.insert(hash.clone());
            smart_queue.push_back((hash, console));
            smart_total += 1;
        }
        match loads.recv_timeout(Duration::from_millis(200)) {
            Ok(mut load) => {
                while let Ok(newer) = loads.try_recv() {
                    load = newer;
                }
                http.set_core(load.as_ref().and_then(|load| load.core.as_deref()));
                active = load.and_then(|load| {
                    // GBA identification is the MD5 of the complete uncompressed ROM.
                    // File I/O and hashing happen here, never on the emulator/UI threads.
                    let hash = crate::library::hash(&dir, &load.path).ok()?;
                    let mut game = Active {
                        generation: load.generation,
                        hash,
                        console: load.console,
                        ready: false,
                        online: false,
                        last_ping: Instant::now(),
                    };
                    if auth.is_some() {
                        let cache = dir.join(format!("{}.json", game.hash));
                        if let Ok((data, ids)) = storage::read::<(Game, BTreeSet<u32>)>(&cache) {
                            if same_console(game.console, data.console) {
                                badges.prioritize(&data);
                                signal_prepared(&prepared, &wake, Prepared {
                                    generation: game.generation,
                                    hash: game.hash.clone(),
                                    game: data,
                                    unlocked: ids,
                                });
                                game.ready = true;
                            }
                        }
                    }
                    Some(game)
                });
                next_attempt = Instant::now();
                warned = false;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if shutdown.load(std::sync::atomic::Ordering::Acquire) { return; }
        if status.get() == SyncStatus::Offline {
            deferred_awards.extend(store.lock().unwrap().unlocks.values()
                .filter(|u| !u.synced).map(|u| u.id));
        }
        // Metadata preparation and badge downloads each occupy half of a cache refresh.
        status.pending.store(
            !library.is_empty()
                || library_failed
                || !smart_queue.is_empty()
                || badges.pending()
                || unlocks_to_send(&store, &refused)
                || active.as_ref().is_some_and(|game| !game.ready),
            std::sync::atomic::Ordering::Release,
        );
        status.progress.store(
            cache_progress(
                library_total.saturating_add(smart_total),
                library.len().saturating_add(smart_queue.len()),
                badges.pending(),
                badges.percent(),
            )
            .map_or(0, |percent| percent + 1),
            std::sync::atomic::Ordering::Release,
        );
        // The library waits while a game is open.
        macro_rules! tell_work { () => {
            work_now(&status, unlocks_to_send(&store, &refused),
                (active.is_none() && (!library.is_empty()
                    || (!smart_queue.is_empty() && !budget.exhausted(now()))))
                || (badges.pending() && !badges.waiting))
        } }
        tell_work!();
        if status
            .reconnect
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            next_attempt = Instant::now();
        }
        if Instant::now() < next_attempt {
            if !new_unlocks(&store.lock().unwrap().unlocks, &mut hurried) { continue; }
            crate::log("new unlock: sending it now");
        }
        if rescanned.elapsed() >= Duration::from_secs(300) {
            library = crate::library::pending(&root, &dir, now());
            library_total = library.len();
            library_failed = false;
            badges.scan();
            rescanned = Instant::now();
        }
        if !verified
            || !library.is_empty()
            || !smart_queue.is_empty()
            || (badges.pending() && !badges.waiting)
            || unlocks_to_send(&store, &refused)
            || active.as_ref().is_some_and(|game| {
                !game.online || (game.ready && game.last_ping.elapsed() >= Duration::from_secs(120))
            })
        {
            status.explain(
                SyncStatus::Syncing,
                busy_detail(!library.is_empty() || !smart_queue.is_empty(), &badges),
            );
            tell_work!();
        }
        item_failed = false;
        let result = (|| -> Result<(), Failure> {
            if !verified {
                let logged_in = login(&mut http, &config, auth.as_ref()).map_err(|e| {
                    if e == Failure::Rejected {
                        Failure::Authentication
                    } else {
                        e
                    }
                })?;
                storage::write(&dir.join("auth.json"), &logged_in).map_err(|_| Failure::Invalid)?;
                auth = Some(logged_in);
                verified = true;
            }
            let auth = auth.as_ref().ok_or(Failure::Invalid)?;
            // Rotate through pending awards so one rejected/deleted achievement does not
            // prevent other games from syncing or the library from being prepared.
            let mut deferred_error = None;
            let pending = {
                let store = store.lock().unwrap();
                store
                    .unlocks
                    .range((
                        std::ops::Bound::Excluded(last_award),
                        std::ops::Bound::Unbounded,
                    ))
                    .map(|(_, u)| u)
                    .chain(store.unlocks.values())
                    .find(|u| !u.synced && !refused.contains(&u.id))
                    .cloned()
            };
            if let Some(unlock) = pending {
                last_award = unlock.id;
                let result = award(&mut http, auth, &unlock, now());
                crate::log(&match &result {
                    Ok(()) => format!("unlock {} sent, {} s after it was earned",
                        unlock.id, now().saturating_sub(unlock.earned_at)),
                    Err(Failure::Refused) => format!("unlock {} refused by the server", unlock.id),
                    Err(error) => format!("unlock {} not sent yet ({error:?}), {} s after it was earned",
                        unlock.id, now().saturating_sub(unlock.earned_at)),
                });
                match result {
                    Ok(()) => {
                        let mut store = store.lock().unwrap();
                        store.ack(unlock.id).map_err(|_| Failure::Invalid)?;
                        accepted.insert(unlock.id, Instant::now());
                        let deferred = deferred_awards.remove(&unlock.id);
                        let _ = notices.send(Notice {
                            badge: None, generation: 0, title: "Achievements synced".into(),
                            detail: String::new(),
                            kind: crate::NoticeKind::Synced { id: unlock.id, deferred },
                            award_id: Some(unlock.id),
                        });
                    }
                    Err(Failure::Network) => return Err(Failure::Network),
                    Err(Failure::Refused) => { refused.insert(unlock.id); }
                    Err(error) => deferred_error = Some(error),
                }
            }
            if let Some(game) = active.as_mut() {
                if !game.online {
                    let resolved = call(&mut http, auth, "gameid", &[("m", game.hash.clone())])?;
                    let id = resolved["GameID"].as_u64().ok_or(Failure::Invalid)?;
                    if id == 0 {
                        let _ = notices.send(Notice::status(
                            game.generation,
                            "No achievements for this ROM",
                        ));
                        game.online = true;
                        game.ready = false;
                    } else {
                        let patch = call(&mut http, auth, "patch", &[("g", id.to_string())])?;
                        let data: Game = serde_json::from_value(patch["PatchData"].clone())
                            .map_err(|_| Failure::Invalid)?;
                        if !same_console(game.console, data.console) || u64::from(data.id) != id {
                            return Err(Failure::Invalid);
                        }
                        let session = call(
                            &mut http,
                            auth,
                            "startsession",
                            &[
                                ("g", id.to_string()),
                                ("h", "0".into()),
                                ("m", game.hash.clone()),
                                ("l", VERSION.into()),
                            ],
                        )?;
                        let ids = unlocked(&session)?;
                        // Progress reset on the site: those achievements are
                        // to be earned again, as RetroArch, which only knows
                        // the server's list, lets them be.
                        if session["Unlocks"].is_array() {
                            let gone: Vec<u32> = {
                                let store = store.lock().unwrap();
                                data.achievements.iter().map(|a| a.id)
                                    .filter(|id| !ids.contains(id)
                                        && store.unlocks.get(id).is_some_and(|u| u.synced)
                                        && accepted.get(id).is_none_or(|at| at.elapsed() >= LISTED_AFTER))
                                    .collect()
                            };
                            if !gone.is_empty() {
                                crate::log(&format!("{} achievements to earn again (reset on the site)", gone.len()));
                                store.lock().unwrap().forget(&gone).map_err(|_| Failure::Invalid)?;
                            }
                        }
                        storage::write(&dir.join(format!("{}.json", game.hash)), &(&data, &ids))
                            .map_err(|_| Failure::Invalid)?;
                        badges.prioritize(&data);
                        // A failed presence ping must not prevent a game
                        // whose definitions and unlocks are ready from activating.
                        signal_prepared(&prepared, &wake, Prepared {
                            generation: game.generation,
                            hash: game.hash.clone(),
                            game: data,
                            unlocked: ids,
                        });
                        game.ready = true;
                        game.online = true;
                        game.last_ping = Instant::now();
                        let cached: (Game, BTreeSet<u32>) =
                            storage::read(&dir.join(format!("{}.json", game.hash)))
                                .map_err(|_| Failure::Invalid)?;
                        ping(&mut http, auth, &status, game, &cached.0)?;
                    }
                } else if game.ready && game.last_ping.elapsed() >= Duration::from_secs(120) {
                    let cached: (Game, BTreeSet<u32>) =
                        storage::read(&dir.join(format!("{}.json", game.hash)))
                            .map_err(|_| Failure::Invalid)?;
                    ping(&mut http, auth, &status, game, &cached.0)?;
                    game.last_ping = Instant::now();
                }
            }
            // Prefer gameplay and pending unlocks over Smart Cache background work.
            // Preparing a hash uses gameid/patch/unlocks, never starts a session.
            // Only bulk metadata reservations obey the rolling quota. Do not
            // turn that quota into a sleep for the whole network worker.
            let quota_wait = !smart_queue.is_empty() && budget.exhausted(now());
            if quota_wait != quota_logged {
                crate::log(if quota_wait {
                    "Smart Cache: 100-game/30-minute quota reached; gameplay and badges continue"
                } else { "Smart Cache: bulk preparation resumed" });
                quota_logged = quota_wait;
            }
            if active.is_none() && !quota_wait {
                if let Some(hash) = smart_queue.front() {
                    let repair = icon_refresh.needs_refresh(&dir, &hash.0, hash.1, now());
                    if already_prepared(&dir, &hash.0, hash.1) && !repair {
                        let done = smart_queue.pop_front().unwrap();
                        queued_hashes.remove(&done.0);
                    } else if budget.reserve(&dir, now())? {
                        let result = if repair {
                            // One PatchData call only; preserve previously earned
                            // unlocks and current offline progress unmodified.
                            repair_missing_game_icon(&mut http, auth, &dir, &hash.0, hash.1)
                                .and_then(|game| {
                                    icon_refresh.record(&dir, &hash.0, game.id, now())?;
                                    Ok(game)
                                })
                        } else {
                            prefetch(&mut http, auth, &dir, &hash.0, hash.1)
                        };
                        match result {
                            Ok(game) => {
                                badges.enqueue(&game);
                                let done = smart_queue.pop_front().unwrap();
                                queued_hashes.remove(&done.0);
                            }
                            Err(Failure::Network) => return Err(Failure::Network),
                            Err(error) => {
                                // A rejected/bad ROM must not spin on a live queue.
                                // The next SAF pass may offer it again, rate limited.
                                let failed = smart_queue.pop_front().unwrap();
                                queued_hashes.remove(&failed.0);
                                // A refusal may be the account's (an expired
                                // token), not this ROM's: log in again on the
                                // next pass, without the error backoff that
                                // would hold back awards. If that login fails,
                                // the usual error path stops the queue after
                                // this one game instead of spending the quota.
                                if matches!(error, Failure::Rejected | Failure::Authentication) {
                                    verified = false;
                                }
                                crate::log(&format!("Smart Cache: game preparation deferred ({error:?})"));
                            }
                        }
                    }
                }
            }
            // One ROM per pass, with a one-second gap. Prefetch uses `unlocks`, not
            // `startsession`, so preparing a library doesn't claim the user played it.
            if let Some(path) = library.front().filter(|_| active.is_none()) {
                if let Ok(hash) = crate::library::hash(&dir, path) {
                    match prefetch(&mut http, auth, &dir, &hash, 5) {
                        Ok(game) => {
                            crate::library::checked(&dir, path, now());
                            badges.enqueue(&game);
                        }
                        Err(Failure::Network) => return Err(Failure::Network),
                        Err(error) => {
                            library_failed = true;
                            item_failed |= deferred_error.is_none();
                            deferred_error = Some(error);
                        }
                    }
                } else {
                    library_failed = true;
                }
                // Removed/unreadable ROMs are reconsidered on the next library scan.
                library.pop_front();
                if library.is_empty() && !library_failed && !badges.pending() {
                    let _ = notices.send(Notice::status(0, "Offline achievement cache ready"));
                }
            }
            badges.step(&mut http);
            deferred_error.map_or(Ok(()), Err)
        })();
        status.pending.store(
            !library.is_empty()
                || library_failed
                || !smart_queue.is_empty()
                || badges.pending()
                || unlocks_to_send(&store, &refused)
                || active.as_ref().is_some_and(|game| !game.ready),
            std::sync::atomic::Ordering::Release,
        );
        status.progress.store(
            cache_progress(
                library_total.saturating_add(smart_total),
                library.len().saturating_add(smart_queue.len()),
                badges.pending(),
                badges.percent(),
            )
            .map_or(0, |percent| percent + 1),
            std::sync::atomic::Ordering::Release,
        );
        match result {
            Ok(()) => {
                // One ROM or one badge that failed is retried later on its own:
                // it never turns the whole account status into an error.
                if !library.is_empty()
                    || !smart_queue.is_empty()
                    || badges.pending()
                    || unlocks_to_send(&store, &refused)
                {
                    status.explain(
                        SyncStatus::Syncing,
                        busy_detail(!library.is_empty() || !smart_queue.is_empty(), &badges),
                    );
                } else {
                    status.explain(SyncStatus::Ready, SyncDetail::None);
                }
                delay = 30;
                warned = false;
                // Keep the normal paced loop for awards, presence and badges.
                // The quota is checked only at the bulk-preparation call site.
                next_attempt = Instant::now() + Duration::from_secs(1);
            }
            Err(error) => {
                match error {
                    Failure::Network => {
                        deferred_awards.extend(store.lock().unwrap().unlocks.values()
                            .filter(|u| !u.synced).map(|u| u.id));
                        status.explain(SyncStatus::Offline, SyncDetail::None);
                    }
                    // A single ROM the server could not prepare: retried on the
                    // next library scan, after a fresh login.
                    _ if item_failed => status.explain(SyncStatus::Syncing, SyncDetail::Retrying),
                    Failure::Rejected | Failure::Refused => status.explain(SyncStatus::Attention, SyncDetail::Server),
                    Failure::Authentication => status.explain(SyncStatus::Attention, SyncDetail::Login),
                    Failure::Invalid => status.explain(SyncStatus::Attention, SyncDetail::Storage),
                }
                // Reauthenticate after errors. No rejected or malformed response consumes an award.
                verified = false;
                let quiet_offline = error == Failure::Network
                    && (active.as_ref().is_some_and(|g| g.ready)
                        || (active.is_none() && auth.is_some()));
                if !warned && !quiet_offline && !item_failed {
                    let generation = active.as_ref().map_or(0, |g| g.generation);
                    let title = match error {
                        Failure::Network if active.as_ref().is_some_and(|g| g.ready) => {
                            "Achievements offline - sync later"
                        }
                        Failure::Network => "Achievements need internet once",
                        Failure::Rejected | Failure::Refused => "Achievement sync needs attention",
                        Failure::Authentication => "Achievements: check account config",
                        Failure::Invalid => "Achievements: data or storage error",
                    };
                    let _ = notices.send(Notice::status(generation, title));
                    warned = true;
                }
                next_attempt = Instant::now() + Duration::from_secs(delay);
                delay = (delay * 2).min(300);
            }
        }
        tell_work!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn smart_cache_quota_persists_and_refuses_101st_new_game() {
        let root = tempfile::tempdir().unwrap();
        let mut budget = PrefetchBudget::default();
        for i in 0..PrefetchBudget::LIMIT {
            assert!(budget.reserve(root.path(), 42_000 + i as u64).unwrap());
        }
        let mut reloaded: PrefetchBudget =
            storage::read(&root.path().join("smart-prefetch-budget.json")).unwrap();
        assert!(!reloaded.reserve(root.path(), 42_100).unwrap());
        assert_eq!(reloaded.attempts.len(), 100);
        assert!(reloaded.reserve(root.path(), 43_800).unwrap());
        assert_eq!(reloaded.attempts.len(), 100);
    }

    #[test]
    fn smart_cache_only_skips_valid_prepared_gba_patches() {
        let root = tempfile::tempdir().unwrap();
        let hash = "0123456789abcdef0123456789abcdef";
        assert!(!already_prepared(root.path(), hash, 5));
        storage::write(&root.path().join(format!("{hash}.json")),
            &(Game {
                presence: String::new(),
                id: 1,
                console: 5,
                title: "fixture".into(),
                image_icon: String::new(),
                achievements: Vec::new(),
            }, BTreeSet::<u32>::new())).unwrap();
        assert!(already_prepared(root.path(), hash, 5));
        std::fs::write(root.path().join(format!("{hash}.json")), b"broken").unwrap();
        assert!(!already_prepared(root.path(), hash, 5));
    }


    #[test]
    fn old_prepared_patch_without_icon_is_repaired_once_and_unrecognized_rom_is_skipped() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let hash = "0123456789abcdef0123456789abcdef";
        let file = dir.join(format!("{hash}.json"));
        let game = Game {
            presence: String::new(), id: 123, console: 5,
            title: "Old prepared game".into(), image_icon: String::new(),
            achievements: Vec::new(),
        };
        storage::write(&file, &(&game, BTreeSet::<u32>::new())).unwrap();
        let mut journal = IconRefreshJournal::load(dir);
        assert!(already_prepared(dir, hash, 5));
        assert!(journal.needs_refresh(dir, hash, 5, 10_000_000));
        journal.record(dir, hash, 123, 10_000_000).unwrap();
        assert!(!IconRefreshJournal::load(dir).needs_refresh(dir, hash, 5, 10_000_001));
        assert!(IconRefreshJournal::load(dir).needs_refresh(
            dir, hash, 5, 10_000_000 + IconRefreshJournal::RETRY_AFTER));
        let unknown = Game { id: 0, ..game };
        storage::write(&file, &(&unknown, BTreeSet::<u32>::new())).unwrap();
        assert!(!journal.needs_refresh(dir, hash, 5, 10_000_000));
    }

    #[test]
    fn icon_repair_uses_patch_only_and_preserves_achievements_and_unlocks() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let hash = "fedcba9876543210fedcba9876543210";
        let file = dir.join(format!("{hash}.json"));
        let original = Game {
            presence: "Presence".into(), id: 42, console: 5,
            title: "Test".into(), image_icon: String::new(),
            achievements: vec![storage::Achievement {
                badge: "12345".into(), id: 7, title: "Won".into(),
                description: "Earned offline".into(), points: 5, flags: 3,
                definition: "0xH000000=1".into(),
            }],
        };
        let unlocks = BTreeSet::from([7u32, 11u32]);
        storage::write(&file, &(&original, &unlocks)).unwrap();
        let mut transport = Fake {
            reply: json!({"Success": true, "PatchData": {
                "ID": 42, "ConsoleID": 5, "ImageIcon": "/Images/067895.png"
            }}),
            fields: vec![],
        };
        let auth = Auth { username: "Player".into(), token: "redacted".into() };
        let repaired = repair_missing_game_icon(&mut transport, &auth, dir, hash, 5).unwrap();
        assert_eq!(repaired.image_icon, "/Images/067895.png");
        assert!(transport.fields.contains(&("r".into(), "patch".into())));
        assert!(!transport.fields.iter().any(|(_, value)| value == "unlocks" || value == "startsession"));
        let (saved, saved_unlocks): (Game, BTreeSet<u32>) = storage::read(&file).unwrap();
        assert_eq!(saved_unlocks, unlocks);
        assert_eq!(saved.achievements.len(), 1);
        assert_eq!(saved.achievements[0].id, 7);
        assert_eq!(saved.presence, "Presence");
        assert!(!IconRefreshJournal::default().needs_refresh(dir, hash, 5, 10_000_000));
    }

    #[test]
    fn icon_repair_rejects_wrong_game_id_without_changing_cache() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let file = dir.join(format!("{hash}.json"));
        let original = Game {
            presence: String::new(), id: 42, console: 6,
            title: "Test".into(), image_icon: String::new(),
            achievements: vec![],
        };
        storage::write(&file, &(&original, BTreeSet::<u32>::new())).unwrap();
        let mut transport = Fake {
            reply: json!({"Success": true, "PatchData": {
                "ID": 43, "ConsoleID": 6, "ImageIcon": "/Images/234.png"
            }}),
            fields: vec![],
        };
        let auth = Auth { username: "Player".into(), token: "redacted".into() };
        assert_eq!(repair_missing_game_icon(&mut transport, &auth, dir, hash, 6)
            .map(|_| ()), Err(Failure::Invalid));
        let (saved, _): (Game, BTreeSet<u32>) = storage::read(&file).unwrap();
        assert!(saved.image_icon.is_empty());
    }

    #[test]
    fn empty_session_unlock_lists_may_be_omitted() {
        assert!(unlocked(&json!({"Success":true})).unwrap().is_empty());
        assert_eq!(
            unlocked(&json!({"Unlocks":[{"ID":7,"When":123}]})).unwrap(),
            [7].into()
        );
        assert!(unlocked(&json!({"Unlocks":"invalid"})).is_err());
    }
    struct Fake {
        reply: Value,
        fields: Vec<(String, String)>,
    }
    impl Transport for Fake {
        fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, Failure> {
            self.fields = fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect();
            Ok(self.reply.clone())
        }
    }
    #[test]
    fn a_colourised_game_boy_hack_plays_the_game_boy_set() {
        // #117: RetroAchievements files a DX hack (.gbc) under the Game Boy game.
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let hash = "00112233445566778899aabbccddeeff";
        let auth = Auth { username: "Player".into(), token: "secret".into() };
        let reply = json!({"Success": true, "GameID": 42, "UserUnlocks": [],
            "PatchData": {"ID": 42, "ConsoleID": 4, "Title": "Link's Awakening",
                "Achievements": []}});
        let mut http = Fake { reply: reply.clone(), fields: vec![] };
        let game = prefetch(&mut http, &auth, dir, hash, 6).unwrap();
        assert_eq!((game.id, game.console), (42, 4));
        assert!(already_prepared(dir, hash, 6));
        assert!(IconRefreshJournal::load(dir).needs_refresh(dir, hash, 6, 10_000_000));
        assert!(crate::same_console(6, 4) && crate::same_console(4, 4));
        // Only that way round, and no other console is let through.
        assert!(!crate::same_console(4, 6));
        assert!(!already_prepared(dir, hash, 5));
        let mut http = Fake { reply, fields: vec![] };
        assert!(prefetch(&mut http, &auth, dir, hash, 5).is_err());
    }
    #[test]
    fn a_new_unlock_cuts_the_wait_after_an_error_once() {
        let unlock = |id, synced| (id, crate::storage::Unlock {
            id, hash: "abcdef".into(), earned_at: 1000, synced });
        let mut unlocks: std::collections::BTreeMap<_, _> = [unlock(1, true)].into();
        let mut hurried = BTreeSet::new();
        assert!(!new_unlocks(&unlocks, &mut hurried), "nothing to send");
        unlocks.extend([unlock(2, false), unlock(3, false)]);
        assert!(new_unlocks(&unlocks, &mut hurried));
        assert!(!new_unlocks(&unlocks, &mut hurried), "the same unlocks wait for the retry");
        unlocks.extend([unlock(4, false)]);
        assert!(new_unlocks(&unlocks, &mut hurried));
    }

    #[test]
    fn delayed_awards_use_original_time_and_softcore_signature() {
        let mut http = Fake {
            reply: json!({"Success":true}),
            fields: vec![],
        };
        let auth = Auth {
            username: "Player".into(),
            token: "secret".into(),
        };
        let unlock = Unlock {
            id: 123,
            hash: "abcdef".into(),
            earned_at: 1000,
            synced: false,
        };
        award(&mut http, &auth, &unlock, 1060).unwrap();
        let fields: std::collections::BTreeMap<_, _> = http.fields.into_iter().collect();
        assert_eq!(fields["o"], "60");
        assert_eq!(fields["h"], "0");
        assert_eq!(
            fields["v"],
            format!("{:x}", md5::compute("123Player012360"))
        );
    }
    #[test]
    fn an_unlock_synced_after_a_month_offline_keeps_the_oldest_date_the_site_takes() {
        let auth = Auth { username: "Player".into(), token: "secret".into() };
        let day = 24 * 60 * 60;
        for (days, sent) in [(13, 13), (14, 14), (30, 14), (20_000, 14)] {
            let unlock = Unlock { id: 123, hash: "abcdef".into(), earned_at: 1000, synced: false };
            let mut http = Fake { reply: json!({"Success":true}), fields: vec![] };
            award(&mut http, &auth, &unlock, 1000 + days * day).unwrap();
            let fields: std::collections::BTreeMap<_, _> = http.fields.into_iter().collect();
            let age = sent * day;
            assert_eq!(fields["o"], age.to_string(), "{days} days");
            assert_eq!(fields["v"], format!("{:x}", md5::compute(format!("123Player0123{age}"))));
        }
    }
    #[test]
    fn an_http_success_is_not_an_award_acknowledgment() {
        let auth = Auth {
            username: "Player".into(),
            token: "secret".into(),
        };
        let unlock = Unlock {
            id: 1,
            hash: "a".into(),
            earned_at: 100,
            synced: false,
        };
        for reply in [json!({"Success":false,"Error":"Expired token"}), json!({})] {
            let mut http = Fake {
                reply,
                fields: vec![],
            };
            assert_eq!(award(&mut http, &auth, &unlock, 50), Err(Failure::Rejected));
            assert!(!http.fields.iter().any(|(k, _)| k == "o"));
        }
    }
}

fn ping(
    http: &mut impl Transport,
    auth: &Auth,
    status: &Status,
    active: &Active,
    game: &Game,
) -> Result<(), Failure> {
    let presence = status
        .presence
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(generation, text)| *generation == active.generation && !text.is_empty())
        .map(|(_, text)| text.clone())
        .unwrap_or_else(|| format!("Playing {}", game.title));
    call(
        http,
        auth,
        "ping",
        &[
            ("g", game.id.to_string()),
            ("h", "0".into()),
            ("x", active.hash.clone()),
            ("m", presence),
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod presence_tests {
    use super::*;
    #[test]
    fn heartbeat_uses_current_generation_and_separate_hash_field() {
        struct Capture(Vec<(String, String)>);
        impl Transport for Capture {
            fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, Failure> {
                self.0 = fields
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect();
                Ok(serde_json::json!({"Success":true}))
            }
        }
        let mut http = Capture(vec![]);
        let auth = Auth {
            username: "test".into(),
            token: "fixture".into(),
        };
        let status = Status::default();
        let active = Active {
            generation: 2,
            hash: "rom-hash".into(),
            console: 5,
            ready: true,
            online: true,
            last_ping: Instant::now(),
        };
        let game = Game {
            id: 1,
            console: 5,
            title: "Test".into(),
                image_icon: String::new(),
            presence: String::new(),
            achievements: vec![],
        };
        for (generation, text, expected) in [
            (1, "Old game", "Playing Test"),
            (2, "Level 3", "Level 3"),
            (2, "", "Playing Test"),
        ] {
            *status.presence.lock().unwrap() = Some((generation, text.into()));
            ping(&mut http, &auth, &status, &active, &game).unwrap();
            assert!(http.0.contains(&("m".into(), expected.into())));
            assert!(http.0.contains(&("x".into(), "rom-hash".into())));
        }
    }
}

// A fixed phase split keeps newly discovered badges from moving progress backwards.
/// What a busy pass is working on: game metadata first, then images.
fn busy_detail(games: bool, badges: &crate::badges::Queue) -> SyncDetail {
    if games {
        SyncDetail::Games
    } else if badges.waiting {
        SyncDetail::Retrying
    } else if badges.pending() {
        SyncDetail::Badges
    } else {
        SyncDetail::None
    }
}

fn cache_progress(
    total: usize,
    remaining: usize,
    badges_pending: bool,
    badge_percent: u8,
) -> Option<u8> {
    if remaining > 0 {
        Some((total.saturating_sub(remaining) as u64 * 50 / total.max(1) as u64) as u8)
    } else if badges_pending {
        Some(if total > 0 {
            50 + badge_percent / 2
        } else {
            badge_percent
        })
    } else {
        None
    }
}

#[cfg(test)]
mod cache_progress_tests {
    use super::cache_progress;
    #[test]
    fn progress_covers_metadata_then_badges_and_hides_when_finished() {
        assert_eq!(cache_progress(10, 10, false, 100), Some(0));
        assert_eq!(cache_progress(10, 5, true, 20), Some(25));
        assert_eq!(cache_progress(10, 1, true, 10), Some(45));
        assert_eq!(cache_progress(10, 0, true, 20), Some(60));
        assert_eq!(cache_progress(10, 0, false, 100), None);
        assert_eq!(cache_progress(0, 0, true, 62), Some(62));
        assert_eq!(cache_progress(0, 0, false, 100), None);
    }
}

#[cfg(test)]
mod user_agent_tests {
    use super::{core_clause, user_agent};

    #[test]
    fn retroachievements_sees_the_core_that_runs_the_game() {
        let core = core_clause("mGBA", "0.11-dev 7a1b2c3").unwrap();
        assert_eq!(core, "mGBA/0.11-dev_7a1b2c3");
        let agent = user_agent(Some(&core));
        assert!(agent.starts_with("slot/"));
        assert!(agent.ends_with(" (Android) mGBA/0.11-dev_7a1b2c3 rcheevos/12.5.0"));
        assert_eq!(core_clause("Genesis Plus GX", "v1.7.4"), Some("GenesisPlusGX/v1.7.4".into()));
        assert_eq!(core_clause("gpSP", ""), Some("gpSP".into()));
        assert_eq!(core_clause("  ", "1.0"), None);
        assert!(user_agent(None).ends_with(" (Android) rcheevos/12.5.0"));
    }
}
