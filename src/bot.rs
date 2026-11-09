use crate::{cache::TimedSet, config::Settings, github, http::Fetcher, twitter};
use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};
use serenity::{
    all::*,
    async_trait,
    http::{LightMethod, Request, Route},
};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::sync::{RwLock, Semaphore};

struct Gate {
    cooldown: TimedSet,
    seen: TimedSet,
    pending: HashSet<String>,
}

impl Gate {
    fn new(settings: &Settings) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            cooldown: TimedSet::new(settings.cooldown, 2048),
            seen: TimedSet::new(settings.dedup, 4096),
            pending: HashSet::new(),
        }))
    }
}

// Removes the reservation on success, failure or task cancellation.
struct Reservation {
    gate: Arc<Mutex<Gate>>,
    key: String,
}

impl Reservation {
    fn acquire(gate: &Arc<Mutex<Gate>>, key: String) -> Option<Self> {
        {
            let mut state = gate.lock().unwrap();
            if state.seen.contains(&key) || !state.pending.insert(key.clone()) {
                return None;
            }
        }
        Some(Self {
            gate: gate.clone(),
            key,
        })
    }
    fn sent(&self) {
        self.gate.lock().unwrap().seen.insert(self.key.clone());
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.gate.lock().unwrap().pending.remove(&self.key);
    }
}

struct Runtime {
    settings: Settings,
    http: Fetcher,
    github: Arc<Mutex<Gate>>,
    twitter: Arc<Mutex<Gate>>,
}

impl Runtime {
    fn new(settings: Settings) -> Result<Self> {
        Ok(Self {
            http: Fetcher::new(settings.timeout, settings.retries)?,
            github: Gate::new(&settings),
            twitter: Gate::new(&settings),
            settings,
        })
    }
}

pub struct Handler {
    runtime: RwLock<Arc<Runtime>>,
    owners: HashSet<UserId>,
    shards: OnceLock<Arc<ShardManager>>,
    work: Semaphore,
}

fn cached_permissions(ctx: &Context, message: &Message) -> Option<Permissions> {
    let guild = ctx.cache.guild(message.guild_id?)?;
    let channel = guild.channels.get(&message.channel_id)?;
    if is_thread(channel.kind) {
        return None;
    }
    let member = guild.members.get(&ctx.cache.current_user().id)?;
    Some(guild.user_permissions_in(channel, member))
}

fn is_thread(kind: ChannelType) -> bool {
    matches!(
        kind,
        ChannelType::PublicThread | ChannelType::PrivateThread | ChannelType::NewsThread
    )
}

// Threads inherit their parent's overwrites. When cache data is missing, fetch
// the authoritative channel, member and guild instead of guessing permissions.
async fn permissions(ctx: &Context, message: &Message) -> Result<Permissions> {
    if message.guild_id.is_none() {
        return Ok(Permissions::SEND_MESSAGES | Permissions::READ_MESSAGE_HISTORY);
    }
    if let Some(permissions) = cached_permissions(ctx, message) {
        return Ok(permissions);
    }
    let Channel::Guild(channel) = message.channel_id.to_channel(&ctx.http).await? else {
        bail!("Expected a guild channel");
    };
    let guild_id = message.guild_id.unwrap();
    let bot_id = ctx.cache.current_user().id;
    let member = guild_id.member(&ctx.http, bot_id).await?;
    let guild = guild_id.to_partial_guild(&ctx.http).await?;
    let permissions_channel = if is_thread(channel.kind) {
        let parent = channel.parent_id.context("Thread has no parent")?;
        match parent.to_channel(&ctx.http).await? {
            Channel::Guild(parent) => parent,
            _ => bail!("Invalid thread parent"),
        }
    } else {
        channel.clone()
    };
    let mut permissions = guild.user_permissions_in(&permissions_channel, &member);
    if is_thread(channel.kind) {
        permissions.set(
            Permissions::SEND_MESSAGES,
            permissions.send_messages_in_threads(),
        );
    }
    Ok(permissions)
}

async fn send(ctx: &Context, channel_id: ChannelId, payload: &Value) -> Result<()> {
    send_http(&ctx.http, channel_id, payload).await
}

async fn send_http(http: &Http, channel_id: ChannelId, payload: &Value) -> Result<()> {
    // Use Serenity's rate limiter, but skip deserializing Components V2 responses
    // into the older model types. A successful HTTP response is sufficient.
    let request = Request::new(Route::ChannelMessages { channel_id }, LightMethod::Post)
        .body(Some(serde_json::to_vec(payload)?));
    http.request(request).await?;
    Ok(())
}

async fn send_tweet(
    http: &Http,
    channel_id: ChannelId,
    message_id: u64,
    post: &twitter::Post,
    max_chars: usize,
    reply: bool,
) -> Result<()> {
    let payload = twitter::payload(post, message_id, max_chars, reply);
    if send_http(http, channel_id, &payload).await.is_ok() {
        return Ok(());
    }
    tracing::warn!("Failed to send tweet card; using the fallback");
    let content = twitter::fallback(post, max_chars);
    send_http(
        http,
        channel_id,
        &json!({"content": content, "allowed_mentions": {"parse": [], "replied_user": false}}),
    )
    .await
}

fn plain(content: String, message: &Message, reply: bool) -> Value {
    let mut payload =
        json!({"content": content, "allowed_mentions": {"parse": [], "replied_user": false}});
    if reply {
        payload["message_reference"] =
            json!({"message_id": message.id.to_string(), "fail_if_not_exists": false});
    }
    payload
}

async fn sync(ctx: &Context) -> Result<usize> {
    // The Python bot has no slash commands; preserve that command tree.
    Ok(Command::set_global_commands(&ctx.http, vec![]).await?.len())
}

impl Handler {
    async fn command(&self, ctx: &Context, message: &Message, runtime: &Runtime) -> Result<()> {
        let Some(input) = message
            .content
            .strip_prefix(&runtime.settings.command_prefix)
        else {
            return Ok(());
        };
        let mut words = input.split_whitespace();
        let Some(command) = words.next() else {
            return Ok(());
        };
        if !["ping", "help", "reload", "sync"].contains(&command) {
            return Ok(());
        }
        let permissions = permissions(ctx, message).await?;
        if !permissions.send_messages() {
            return Ok(());
        }
        let owner = runtime.settings.owner_id.map_or_else(
            || self.owners.contains(&message.author.id),
            |id| id == message.author.id.get(),
        );
        let content = if matches!(command, "reload" | "sync") && !owner {
            "This command is owner only.".to_owned()
        } else {
            match command {
                "ping" => {
                    let latency = if let Some(shards) = self.shards.get() {
                        shards
                            .runners
                            .lock()
                            .await
                            .get(&ctx.shard_id)
                            .and_then(|runner| runner.latency)
                    } else {
                        None
                    };
                    latency.map_or_else(
                        || "Pong! Gateway latency is not available yet.".into(),
                        |latency| format!("Pong! `{} ms`", latency.as_millis()),
                    )
                }
                "help" => {
                    let p = &runtime.settings.command_prefix;
                    format!("Commands: `{p}help`, `{p}ping`, `{p}reload`, `{p}sync`")
                }
                "sync" => format!("Synced {} application command(s).", sync(ctx).await?),
                "reload" => {
                    let extension = words.next().unwrap_or_default().trim_start_matches("cogs.");
                    if !["admin", "git_listener", "x_listener"].contains(&extension) {
                        "Usage: reload <admin|git_listener|x_listener>. Rust code changes require a rebuild and restart.".into()
                    } else {
                        match Settings::from_env().and_then(Runtime::new) {
                            Ok(next) if next.settings.token == runtime.settings.token => {
                                // Replace atomically only after all configuration and HTTP setup succeeds.
                                *self.runtime.write().await = Arc::new(next);
                                format!(
                                    "Reloaded `cogs.{extension}` settings and caches. Rust code changes require a rebuild and restart."
                                )
                            }
                            Ok(_) => {
                                "Token changes require a restart; current settings retained.".into()
                            }
                            Err(_) => {
                                "Could not reload configuration; current settings retained.".into()
                            }
                        }
                    }
                }
                _ => unreachable!(),
            }
        };
        send(
            ctx,
            message.channel_id,
            &plain(content, message, permissions.read_message_history()),
        )
        .await
    }

    async fn github(
        &self,
        ctx: &Context,
        message: &Message,
        runtime: &Runtime,
        permissions: Permissions,
    ) -> Result<()> {
        let urls = github::extract_urls(&message.content);
        if urls.is_empty() {
            return Ok(());
        }
        let key = format!("{}:{}", message.channel_id, message.author.id);
        if !runtime.github.lock().unwrap().cooldown.insert(key) {
            return Ok(());
        }
        for reference in urls
            .iter()
            .take(runtime.settings.max_links)
            .filter_map(|url| github::parse_url(url))
        {
            // Include branch: two branches can point to different content at the same path.
            let key = format!(
                "{}:{}/{}/{}:{}-{}",
                message.channel_id,
                reference.owner,
                reference.repo,
                reference.location(),
                reference.start,
                reference.end
            );
            let Some(reservation) = Reservation::acquire(&runtime.github, key) else {
                continue;
            };
            let Some(snippet) = github::fetch(
                reference,
                &runtime.http,
                runtime.settings.github_token.as_deref(),
                runtime.settings.snippet_lines,
                runtime.settings.snippet_chars,
            )
            .await
            else {
                continue;
            };
            let content = github::format(&snippet, runtime.settings.snippet_chars);
            match send(
                ctx,
                message.channel_id,
                &plain(content, message, permissions.read_message_history()),
            )
            .await
            {
                Ok(()) => reservation.sent(),
                Err(_) => tracing::warn!("Failed to send GitHub snippet"),
            }
        }
        Ok(())
    }

    async fn twitter(
        &self,
        ctx: &Context,
        message: &Message,
        runtime: &Runtime,
        permissions: Permissions,
    ) -> Result<()> {
        let references = twitter::extract_urls(&message.content);
        if references.is_empty() {
            return Ok(());
        }
        let key = format!("{}:{}", message.channel_id, message.author.id);
        if !runtime.twitter.lock().unwrap().cooldown.insert(key) {
            return Ok(());
        }
        if permissions.manage_messages() {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if ctx
                .http
                .edit_message(
                    message.channel_id,
                    message.id,
                    &json!({"flags": message.flags.unwrap_or_default().bits() | 4}),
                    vec![],
                )
                .await
                .is_err()
            {
                tracing::debug!("Could not suppress the original embeds");
            }
        }
        for reference in references.iter().take(runtime.settings.max_links) {
            let key = format!("{}:{}", message.channel_id, reference.id);
            let Some(reservation) = Reservation::acquire(&runtime.twitter, key) else {
                continue;
            };
            let Some(post) = twitter::fetch(reference, &runtime.http).await else {
                continue;
            };
            if send_tweet(
                &ctx.http,
                message.channel_id,
                message.id.get(),
                &post,
                runtime.settings.tweet_chars,
                permissions.read_message_history(),
            )
            .await
            .is_ok()
            {
                reservation.sent();
            } else {
                tracing::warn!("Failed to send tweet fallback");
            }
        }
        Ok(())
    }
}

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, _ctx: Context, ready: Ready) {
        tracing::info!(user_id = %ready.user.id, "Logged in");
    }

    async fn message(&self, ctx: Context, message: Message) {
        if message.author.bot || message.content.is_empty() {
            return;
        }
        // Bound expensive concurrent requests; dropping excess work avoids an unbounded queue.
        let Ok(_permit) = self.work.try_acquire() else {
            tracing::warn!("Message processing capacity reached");
            return;
        };
        let runtime = self.runtime.read().await.clone();
        if self.command(&ctx, &message, &runtime).await.is_err() {
            tracing::warn!("Command failed");
        }
        if message.guild_id.is_none() {
            return;
        }
        // Resolve permissions only for messages containing relevant links.
        if github::extract_urls(&message.content).is_empty()
            && twitter::extract_urls(&message.content).is_empty()
        {
            return;
        }
        let permissions = match permissions(&ctx, &message).await {
            Ok(p) if p.send_messages() && p.view_channel() => p,
            Ok(_) => return,
            Err(_) => {
                tracing::warn!("Could not resolve channel permissions");
                return;
            }
        };
        let (github, twitter) = tokio::join!(
            self.github(&ctx, &message, &runtime, permissions),
            self.twitter(&ctx, &message, &runtime, permissions)
        );
        if github.is_err() || twitter.is_err() {
            tracing::warn!("Link processing failed");
        }
    }
}

async fn initialize_application(http: &Http, owner_id: Option<u64>) -> Result<HashSet<UserId>> {
    let application = http
        .get_current_application_info()
        .await
        .context("Could not read Discord application information")?;
    // Startup sync runs before gateway READY can initialize this ID. Fetch it
    // even when OWNER_ID bypasses automatic owner discovery.
    http.set_application_id(application.id);
    let mut owners = HashSet::new();
    if owner_id.is_none() {
        if let Some(team) = application.team {
            owners.insert(team.owner_user_id);
            owners.extend(
                team.members
                    .into_iter()
                    .filter(|m| {
                        m.membership_state == MembershipState::Accepted
                            && matches!(m.role, TeamMemberRole::Admin | TeamMemberRole::Developer)
                    })
                    .map(|m| m.user.id),
            );
        } else if let Some(owner) = application.owner {
            owners.insert(owner.id);
        }
    }
    Ok(owners)
}

pub async fn run(settings: Settings) -> Result<()> {
    let http = Http::new(&settings.token);
    let owners = initialize_application(&http, settings.owner_id).await?;
    let handler = Arc::new(Handler {
        runtime: RwLock::new(Arc::new(Runtime::new(settings)?)),
        owners,
        shards: OnceLock::new(),
        work: Semaphore::new(32),
    });
    let intents = GatewayIntents::GUILDS
        | GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::DIRECT_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT;
    let mut client = ClientBuilder::new_with_http(http, intents)
        .event_handler_arc(handler.clone())
        .await?;
    handler.shards.set(client.shard_manager.clone()).ok();
    // Do this once at startup, rather than on every gateway reconnect.
    if Command::set_global_commands(&client.http, vec![])
        .await
        .is_err()
    {
        tracing::warn!("Failed to sync application commands");
    }
    tokio::select! {
        result = client.start() => result.context("Discord client stopped"),
        result = shutdown_signal() => {
            result?;
            tracing::info!("Shutting down");
            client.shard_manager.shutdown_all().await;
            Ok(())
        }
    }
}

async fn shutdown_signal() -> Result<()> {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! { result = tokio::signal::ctrl_c() => result?, _ = term.recv() => () }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reservations_release_on_failure_and_deduplicate_success() {
        let settings =
            Settings::load(|name| (name == "DISCORD_TOKEN").then(|| "test".into())).unwrap();
        let gate = Gate::new(&settings);
        let reservation = Reservation::acquire(&gate, "a".into()).unwrap();
        assert!(Reservation::acquire(&gate, "a".into()).is_none());
        drop(reservation);
        let reservation = Reservation::acquire(&gate, "a".into()).unwrap();
        reservation.sent();
        drop(reservation);
        assert!(Reservation::acquire(&gate, "a".into()).is_none());
    }

    #[tokio::test]
    async fn discord_card_failure_sends_safe_plain_fallback() {
        use crate::http::tests::{response, server};
        let (url, server) = server(vec![
            response(400, r#"{"code":50035,"message":"Invalid form body"}"#),
            response(200, "{}"),
        ])
        .await;
        let base = format!("http://{}:{}", url.host_str().unwrap(), url.port().unwrap());
        let http = serenity::http::HttpBuilder::new("fake-token")
            .proxy(base)
            // Serenity's default limiter has its own Discord URL; the mock must
            // route directly to localhost. Production keeps the limiter enabled.
            .ratelimiter_disabled(true)
            .client(reqwest::Client::builder().no_proxy().build().unwrap())
            .build();
        let reference = twitter::parse_url("https://x.com/alice/status/123").unwrap();
        let post = twitter::Post::from_api(
            &json!({"tweet":{"text":"@everyone hello","author":{"name":"Alice"}}}),
            &reference,
        )
        .unwrap();
        send_tweet(&http, ChannelId::new(1), 42, &post, 4000, false)
            .await
            .unwrap();
        let requests = server.await.unwrap();
        let card: Value =
            serde_json::from_str(requests[0].split_once("\r\n\r\n").unwrap().1).unwrap();
        let fallback: Value =
            serde_json::from_str(requests[1].split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(card["flags"], 32768);
        assert!(card.get("message_reference").is_none());
        assert!(fallback.get("components").is_none());
        assert_eq!(fallback["allowed_mentions"]["parse"], json!([]));
        assert!(!fallback["content"].as_str().unwrap().contains("@everyone"));
    }

    #[test]
    fn plain_reply_never_mentions_author_and_history_is_optional() {
        let mut message = Message::default();
        message.id = MessageId::new(42);
        let reply = plain("hello".into(), &message, true);
        assert_eq!(reply["message_reference"]["message_id"], "42");
        assert_eq!(reply["allowed_mentions"]["replied_user"], false);
        assert!(
            plain("hello".into(), &message, false)
                .get("message_reference")
                .is_none()
        );
    }

    #[tokio::test]
    async fn startup_sync_works_before_ready_with_and_without_owner_override() {
        use crate::http::tests::{response, server};
        let mut owner = User::default();
        owner.id = UserId::new(7);
        let application = json!({
            "id": "123", "name": "test", "icon": null, "description": "",
            "bot_public": true, "bot_require_code_grant": false,
            "owner": owner, "verify_key": "", "team": null
        });
        for owner_id in [None, Some(42)] {
            let (url, server) = server(vec![
                response(200, &application.to_string()),
                response(200, "[]"),
            ])
            .await;
            let base = format!("http://{}:{}", url.host_str().unwrap(), url.port().unwrap());
            let http = serenity::http::HttpBuilder::new("fake-token")
                .proxy(base)
                .ratelimiter_disabled(true)
                .client(reqwest::Client::builder().no_proxy().build().unwrap())
                .build();
            assert_eq!(http.application_id(), None);
            assert!(matches!(
                Command::set_global_commands(&http, vec![]).await,
                Err(serenity::Error::Http(
                    serenity::http::HttpError::ApplicationIdMissing
                ))
            ));
            let owners = initialize_application(&http, owner_id).await.unwrap();
            assert_eq!(http.application_id(), Some(ApplicationId::new(123)));
            assert_eq!(owners.contains(&UserId::new(7)), owner_id.is_none());
            // No gateway connection or READY event has occurred.
            assert!(
                Command::set_global_commands(&http, vec![])
                    .await
                    .unwrap()
                    .is_empty()
            );
            let requests = server.await.unwrap();
            assert!(requests[0].starts_with("GET /api/v10/oauth2/applications/@me "));
            assert!(requests[1].starts_with("PUT /api/v10/applications/123/commands "));
        }
    }

    #[tokio::test]
    async fn failed_application_lookup_does_not_initialize_id() {
        use crate::http::tests::{response, server};
        let (url, server) = server(vec![response(
            401,
            r#"{"code":0,"message":"Unauthorized"}"#,
        )])
        .await;
        let base = format!("http://{}:{}", url.host_str().unwrap(), url.port().unwrap());
        let http = serenity::http::HttpBuilder::new("fake-token")
            .proxy(base)
            .ratelimiter_disabled(true)
            .client(reqwest::Client::builder().no_proxy().build().unwrap())
            .build();
        assert!(initialize_application(&http, Some(42)).await.is_err());
        assert_eq!(http.application_id(), None);
        assert_eq!(server.await.unwrap().len(), 1);
    }
}
