//! JavaScript engines, each on a thread of its own.

use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use deno_core::{JsRuntime, RuntimeOptions, op2, url::Url, url::quirks, v8};
use serde::Deserialize;
use tokio::sync::oneshot;

use super::{Config, Error};

/// An engine that had nothing to do for this long stops, unless it is the last.
const IDLE: Duration = Duration::from_secs(60);
/// Another engine starts when a job waits longer than this. Most renders are done
/// sooner, and then one engine is enough for many visitors.
const PATIENCE: Duration = Duration::from_millis(5);
/// A render that needs more memory than this is stopped.
const MAX_HEAP: usize = 512 * 1024 * 1024;

pub(super) struct Job {
    pub page: String,
    pub props: String,
    pub reply: oneshot::Sender<Result<Rendered, String>>,
    pub sent: Instant,
}

/// `[head, body, islands]`
#[derive(Deserialize)]
pub(super) struct Rendered(pub String, pub String, #[serde(default)] pub Vec<UsedIsland>);

/// Its name, and when it wakes up.
#[derive(Deserialize)]
pub(super) struct UsedIsland(pub String, pub String);

/// Stops the engines when it is dropped.
pub(super) struct Engines(Arc<Pool>);

struct Pool {
    script: String,
    config: Config,
    state: Mutex<State>,
    /// There is a job, or the pool is closed.
    work: Condvar,
    /// The first render started, a job has to wait, or the pool is closed.
    watch: Condvar,
}

#[derive(Default)]
struct State {
    jobs: VecDeque<Job>,
    engines: usize,
    idle: usize,
    running: Vec<Running>,
    next_id: u64,
    closed: bool,
}

struct Running {
    id: u64,
    until: Instant,
    engine: v8::IsolateHandle,
    stopped: bool,
}

impl Engines {
    /// Starts one engine, to find mistakes in the script. Others follow when
    /// there is work for them.
    pub fn start(script: String, config: Config) -> Result<Self, Error> {
        let pool = Arc::new(Pool {
            script,
            config,
            state: Mutex::default(),
            work: Condvar::new(),
            watch: Condvar::new(),
        });
        let engines = Self(pool.clone());
        let (started, start) = mpsc::channel();
        pool.lock().engines = 1;
        pool.spawn(Some(started));
        start.recv().map_err(|_| Error("the JavaScript engine crashed".into()))??;
        thread::spawn(move || pool.watch());
        Ok(engines)
    }

    pub fn send(&self, job: Job) {
        let mut state = self.0.lock();
        state.jobs.push_back(job);
        if state.idle == 0 && state.engines < self.0.config.engines.max(1) {
            self.0.watch.notify_one();
        }
        drop(state);
        self.0.work.notify_one();
    }
}

impl Drop for Engines {
    fn drop(&mut self) {
        self.0.lock().closed = true;
        self.0.work.notify_all();
        self.0.watch.notify_all();
    }
}

impl Pool {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The caller has already counted this engine.
    fn spawn(self: &Arc<Self>, started: Option<mpsc::Sender<Result<(), Error>>>) {
        let pool = self.clone();
        // an engine cannot move to another thread
        thread::spawn(move || {
            let _gone = Gone(&pool);
            pool.run(started);
        });
    }

    fn run(&self, mut started: Option<mpsc::Sender<Result<(), Error>>>) {
        loop {
            let mut engine = match Engine::new(&self.script) {
                Ok(engine) => engine,
                Err(error) => {
                    match started {
                        Some(started) => _ = started.send(Err(error)),
                        None => tracing::error!(%error, "a JavaScript engine did not start"),
                    }
                    return;
                }
            };
            if let Some(started) = started.take() {
                let _ = started.send(Ok(()));
            }
            loop {
                let Some(job) = self.next() else { return };
                let id = self.begin(engine.runtime.v8_isolate().thread_safe_handle());
                let result = engine.render(&job.page, &job.props);
                let late = self.end(id);
                let broken = late || engine.runtime.v8_isolate().is_execution_terminating();
                let _ = job.reply.send(match result {
                    _ if late => {
                        let limit = self.config.render_timeout;
                        Err(format!("stopped after {limit:?}, is there a loop that never ends?"))
                    }
                    Err(_) if broken => Err("stopped, it needed too much memory".into()),
                    result => result,
                });
                if broken {
                    // stopped halfway, so what the script remembers may be wrong
                    break;
                }
            }
        }
    }

    /// The next job, or nothing when this engine should stop.
    fn next(&self) -> Option<Job> {
        let mut state = self.lock();
        loop {
            if state.closed {
                return None;
            }
            while let Some(job) = state.jobs.pop_front() {
                // nobody waits for it any more
                if !job.reply.is_closed() {
                    return Some(job);
                }
            }
            state.idle += 1;
            let (back, waited) =
                self.work.wait_timeout(state, IDLE).unwrap_or_else(PoisonError::into_inner);
            state = back;
            state.idle -= 1;
            if waited.timed_out() && state.jobs.is_empty() && state.engines > 1 {
                return None;
            }
        }
    }

    fn begin(&self, engine: v8::IsolateHandle) -> u64 {
        let mut state = self.lock();
        state.next_id += 1;
        let id = state.next_id;
        // a limit so far away that there is no such time means the same as this one
        let until = Instant::now() + self.config.render_timeout.min(Duration::from_secs(86_400));
        state.running.push(Running { id, until, engine, stopped: false });
        if state.running.len() == 1 || !state.jobs.is_empty() {
            self.watch.notify_one();
        }
        id
    }

    /// Whether the render was stopped.
    fn end(&self, id: u64) -> bool {
        let mut state = self.lock();
        let index = state.running.iter().position(|running| running.id == id);
        index.is_some_and(|index| state.running.swap_remove(index).stopped)
    }

    /// Stops renders that take too long, and starts engines when jobs have to wait.
    fn watch(self: &Arc<Self>) {
        let mut state = self.lock();
        let mut started = Instant::now();
        while !state.closed {
            let now = Instant::now();
            for running in &mut state.running {
                if running.until <= now && !running.stopped {
                    running.stopped = true;
                    running.engine.terminate_execution();
                }
            }
            let mut next =
                state.running.iter().filter(|running| !running.stopped).map(|one| one.until).min();
            if let Some(job) = state.jobs.front()
                && state.engines < self.config.engines.max(1)
            {
                // one after another, the first may already be enough
                let mut due = job.sent.max(started) + PATIENCE;
                if due <= now || state.engines == 0 {
                    state.engines += 1;
                    self.spawn(None);
                    started = now;
                    due = now + PATIENCE;
                }
                next = Some(next.map_or(due, |next| next.min(due)));
            }
            state = match next {
                Some(at) => {
                    let wait = self.watch.wait_timeout(state, at - now);
                    wait.unwrap_or_else(PoisonError::into_inner).0
                }
                None => self.watch.wait(state).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }
}

/// Counts an engine out, also when it panicked.
struct Gone<'a>(&'a Pool);

impl Drop for Gone<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.engines -= 1;
        if state.engines == 0 {
            // it could not start, or it panicked: whoever waits should hear that
            state.jobs.clear();
        }
    }
}

struct Engine {
    runtime: JsRuntime,
    render: v8::Global<v8::Value>,
}

impl Engine {
    fn new(script: &str) -> Result<Self, Error> {
        let mut runtime = JsRuntime::new(RuntimeOptions {
            extensions: vec![svelte_isr::init()],
            create_params: Some(v8::CreateParams::default().heap_limits(0, MAX_HEAP)),
            ..Default::default()
        });
        runtime
            .execute_script("runtime.js", include_str!("runtime.js"))
            .map_err(|error| Error(format!("runtime.js: {error}")))?;
        let render = runtime
            .execute_script("server.js", script.to_owned())
            .and_then(|_| runtime.execute_script("render.js", "svelteIsrRender"))
            .map_err(|error| Error(format!("server/server.js: {error}")))?;
        Ok(Self { runtime, render })
    }

    fn render(&mut self, page: &str, props: &str) -> Result<Rendered, String> {
        deno_core::scope!(scope, self.runtime);
        v8::tc_scope!(let scope, scope);
        let render = v8::Local::new(scope, &self.render).cast::<v8::Function>();
        let receiver = v8::undefined(scope).into();
        let args = [page, props].map(|arg| v8::String::new(scope, arg).map(Into::into));
        let [Some(page), Some(props)] = args else {
            return Err("the props are too large".into());
        };
        let Some(output) = render.call(scope, receiver, &[page, props]) else {
            return Err(match scope.exception() {
                Some(error) => error.to_rust_string_lossy(scope),
                None => "the render was stopped".into(),
            });
        };
        let output = output.to_rust_string_lossy(scope);
        serde_json::from_str(&output).map_err(|error| error.to_string())
    }
}

deno_core::extension!(svelte_isr, ops = [op_url_parse, op_url_set]);

/// `new URL(href, base)`, as the parts that runtime.js shows.
#[op2]
#[serde]
fn op_url_parse(#[string] href: &str, #[string] base: Option<String>) -> Option<Vec<String>> {
    let base = match base {
        Some(base) => Some(Url::parse(&base).ok()?),
        None => None,
    };
    Url::options().base_url(base.as_ref()).parse(href).ok().map(|url| parts(&url))
}

/// `url.pathname = value` and the like. What is not valid changes nothing.
#[op2]
#[serde]
fn op_url_set(
    #[string] href: &str,
    #[string] name: &str,
    #[string] value: &str,
) -> Option<Vec<String>> {
    let mut url = Url::parse(href).ok()?;
    let _ = match name {
        "protocol" => quirks::set_protocol(&mut url, value),
        "username" => quirks::set_username(&mut url, value),
        "password" => quirks::set_password(&mut url, value),
        "host" => quirks::set_host(&mut url, value),
        "hostname" => quirks::set_hostname(&mut url, value),
        "port" => quirks::set_port(&mut url, value),
        "pathname" => {
            quirks::set_pathname(&mut url, value);
            Ok(())
        }
        "search" => {
            quirks::set_search(&mut url, value);
            Ok(())
        }
        "hash" => {
            quirks::set_hash(&mut url, value);
            Ok(())
        }
        _ => Err(()),
    };
    Some(parts(&url))
}

fn parts(url: &Url) -> Vec<String> {
    let origin = quirks::origin(url);
    let parts = [
        quirks::href(url),
        &origin,
        quirks::protocol(url),
        quirks::username(url),
        quirks::password(url),
        quirks::host(url),
        quirks::hostname(url),
        quirks::port(url),
        quirks::pathname(url),
        quirks::search(url),
        quirks::hash(url),
    ];
    parts.map(str::to_owned).into()
}
