//! Test helpers: a real `App` over a throwaway record, a way to feed it the same events a run
//! produces, and a text dump of the screen. `dump_screens` and `bench_frames` are ignored by
//! default: run them with `--ignored --nocapture` to see the screens and the timings.

use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use cortexos::cortex::models;

pub fn app() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let record = Arc::new(Record::open(&dir.path().join("r.db")).unwrap());
    let mut config = Config::default();
    config.setup_done = true;
    config.models = vec![models::custom("opus", "claude", "opus"), models::custom("sonnet", "claude", "sonnet"), models::custom("codex-5", "codex", "gpt-5")];
    config.budget_usd_day = Some(5.0);
    let mut app = App::new(config, record, PathBuf::from("/work/cortexos"), vec![], None);
    app.branch = "main".into();
    app.day_spent = 1.29;
    app.week = vec![0, 12_000, 40_000, 3_000, 90_000, 21_000, 58_000];
    (app, dir)
}

pub fn dump(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..height {
        let mut row = String::new();
        for x in 0..width {
            row.push_str(buffer[(x, y)].symbol());
        }
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

pub const ANSWER: &str = "## Result\n\nThe cache was keyed on the **path**, not the content, so a touched file went stale.\n\n- `store::get` now hashes the bytes\n- the old key stays readable for one release\n- 1 new test covers the rename case\n\n```rust\nfn key(bytes: &[u8]) -> u64 {\n    seahash::hash(bytes)\n}\n```\n\n| file | change |\n|---|---|\n| src/store.rs | hash by content |\n| tests/cache.rs | rename case |\n\n> Run `cargo test` to see it pass.\n\n1. read the diff\n2. approve it";

pub fn feed_run(app: &mut App, finish: bool) {
    app.apply_user("fix the stale cache bug in store.rs");
    for event in [
        Event::RunStarted { run: 1, level: Level::Heavy, score: 6, reasons: vec!["multi-file".into(), "needs a test".into()], mode: "balanced".into() },
        Event::Planned { subtasks: vec![("s1".into(), "find where the cache key is built".into(), 2), ("s2".into(), "change the key and add a test".into(), 3)] },
        Event::AgentStarted { agent: "s1".into(), role: "worker".into(), model: "sonnet".into(), level: 2, task: "find".into() },
        Event::Activity { agent: "s1".into(), kind: "read".into(), detail: "src/store.rs".into() },
        Event::Activity { agent: "s1".into(), kind: "search".into(), detail: "cache_key in src/".into() },
        Event::AgentDone { agent: "s1".into(), ok: true, text: "found".into(), tokens_in: 4200, tokens_out: 600, cost: 0.012, millis: 4100, cached: false },
        Event::AgentStarted { agent: "s2".into(), role: "worker".into(), model: "opus".into(), level: 3, task: "change".into() },
        Event::Activity { agent: "s2".into(), kind: "edit".into(), detail: "src/store.rs".into() },
        Event::Activity { agent: "s2".into(), kind: "shell".into(), detail: "cargo test cache".into() },
    ] {
        app.apply(event);
    }
    if finish {
        app.apply(Event::AgentDone { agent: "s2".into(), ok: true, text: "done".into(), tokens_in: 9000, tokens_out: 2200, cost: 0.19, millis: 21_000, cached: false });
        app.apply(Event::Finished { run: 1, ok: true, text: ANSWER.into(), cost: 0.202, baseline: 0.61, tokens: 16_000 });
    }
}

impl App {
    pub fn apply_user(&mut self, text: &str) {
        self.push(Item::User(text.into()));
        self.push(Item::Run(Box::new(Run { started: Instant::now(), ended: None, assessed: None, plan: vec![], agents: vec![], notes: vec![], memory: None, result: None, footer: None, totals: None })));
        self.running = true;
    }
}

fn long_app(runs: usize) -> (App, tempfile::TempDir) {
    let (mut app, dir) = app();
    for i in 0..runs {
        feed_run(&mut app, true);
        app.push(Item::Notice(format!("note {i}")));
        app.push(Item::Text(ANSWER.repeat(2)));
    }
    app.running = false;
    (app, dir)
}

#[test]
#[ignore]
fn dump_screens() {
    let (mut app, _dir) = app();
    app.anim_until = Instant::now();
    println!("=== welcome 100x30\n{}", dump(&app, 100, 30));
    let (mut app, _dir) = app_with_run();
    println!("=== run in progress 110x34\n{}", dump(&app, 110, 34));
    app.running = false;
    for event in [Event::AgentDone { agent: "s2".into(), ok: true, text: "done".into(), tokens_in: 9000, tokens_out: 2200, cost: 0.19, millis: 21_000, cached: false }, Event::Finished { run: 1, ok: true, text: ANSWER.into(), cost: 0.202, baseline: 0.61, tokens: 16_000 }] {
        app.apply(event);
    }
    println!("=== run finished 110x44\n{}", dump(&app, 110, 44));
    app.input.insert_str("/mo");
    app.refresh_popup();
    println!("=== popup 100x30\n{}", dump(&app, 100, 30));
    let (mut wide, _d) = app_with_run();
    wide.dash = Dash::On;
    println!("=== dashboard 150x34\n{}", dump(&wide, 150, 34));
}

fn app_with_run() -> (App, tempfile::TempDir) {
    let (mut app, dir) = app();
    app.anim_until = Instant::now();
    feed_run(&mut app, false);
    (app, dir)
}

#[test]
#[ignore]
fn bench_frames() {
    let (mut app, _dir) = long_app(60);
    app.anim_until = Instant::now();
    let lines = app.transcript(120).len();
    let time = |app: &App, n: u32| {
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let start = Instant::now();
        for _ in 0..n { terminal.draw(|f| app.draw(f)).unwrap(); }
        start.elapsed().as_secs_f64() * 1000.0 / n as f64
    };
    println!("transcript: {} items, {lines} lines", app.items.len());
    println!("frame, long transcript, idle:    {:.3} ms", time(&app, 100));
    app.scroll = 500;
    println!("frame, long transcript, scrolled: {:.3} ms", time(&app, 100));
    app.scroll = 0;
    feed_run(&mut app, false);
    println!("frame, long transcript + live run: {:.3} ms", time(&app, 100));
}
