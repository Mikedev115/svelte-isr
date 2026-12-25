//! Each test is a way in which page caches go wrong in production.
//! Time is simulated, so the waits are exact and the suite is fast.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
    },
    time::Duration,
};

use svelte_box::isr::{BoxError, Config, Isr, Page, RenderError, Revalidate, Served, Status};
use tokio::time::{Instant, sleep};

const RENDER: Duration = Duration::from_millis(200);

/// A renderer that reads its data first and is slow afterwards.
#[derive(Clone, Default)]
struct Origin(Arc<State>);

#[derive(Default)]
struct State {
    renders: AtomicU32,
    running: AtomicU32,
    peak: AtomicU32,
    data: AtomicU32,
    down: AtomicBool,
    panics: AtomicBool,
    hangs: AtomicBool,
    not_found: AtomicBool,
}

impl Origin {
    fn render(
        &self,
    ) -> impl Fn() -> std::pin::Pin<Box<dyn Future<Output = Result<Page, BoxError>> + Send>>
    + Send
    + Sync
    + 'static {
        let state = self.0.clone();
        move || {
            let state = state.clone();
            Box::pin(async move {
                state.renders.fetch_add(1, SeqCst);
                let running = state.running.fetch_add(1, SeqCst) + 1;
                state.peak.fetch_max(running, SeqCst);
                let data = state.data.load(SeqCst);
                sleep(RENDER).await;
                state.running.fetch_sub(1, SeqCst);
                if state.hangs.load(SeqCst) {
                    std::future::pending::<()>().await;
                }
                assert!(!state.panics.load(SeqCst), "boom");
                if state.down.load(SeqCst) {
                    return Err("database is down".into());
                }
                let mut page = Page::html(format!("data={data}")).tag("products");
                if state.not_found.load(SeqCst) {
                    page.status = http::StatusCode::NOT_FOUND;
                }
                Ok(page)
            })
        }
    }
    fn renders(&self) -> u32 {
        self.0.renders.load(SeqCst)
    }
}

async fn get(isr: &Isr, origin: &Origin) -> (Result<Served, RenderError>, Duration) {
    let start = Instant::now();
    (isr.get("/p", origin.render()).await, start.elapsed())
}

async fn ok(isr: &Isr, origin: &Origin) -> (String, Status, Duration) {
    let (served, waited) = get(isr, origin).await;
    let served = served.unwrap();
    (
        String::from_utf8(served.page.body.to_vec()).unwrap(),
        served.status,
        waited,
    )
}

fn setup() -> (Isr, Origin) {
    (Isr::default(), Origin::default())
}

const EXPIRY: Duration = Duration::from_secs(61);

#[tokio::test(start_paused = true)]
async fn a_hundred_visitors_cause_one_render() {
    let (isr, origin) = setup();
    let visits = (0..100).map(|_| {
        let (isr, origin) = (isr.clone(), origin.clone());
        tokio::spawn(async move { ok(&isr, &origin).await.0 })
    });
    for visit in visits.collect::<Vec<_>>() {
        assert_eq!(visit.await.unwrap(), "data=0");
    }
    assert_eq!(origin.renders(), 1);
}

#[tokio::test(start_paused = true)]
async fn nobody_waits_when_a_page_expires() {
    let (isr, origin) = setup();
    ok(&isr, &origin).await;
    origin.0.data.store(1, SeqCst);
    sleep(EXPIRY).await;
    for _ in 0..10 {
        assert_eq!(
            ok(&isr, &origin).await,
            ("data=0".into(), Status::Stale, Duration::ZERO)
        );
    }
    sleep(RENDER * 2).await;
    assert_eq!(
        ok(&isr, &origin).await,
        ("data=1".into(), Status::Hit, Duration::ZERO)
    );
    assert_eq!(origin.renders(), 2);
}

#[tokio::test(start_paused = true)]
async fn expiring_during_a_render_does_not_store_old_data() {
    let (isr, origin) = setup();
    let first = tokio::spawn({
        let (isr, origin) = (isr.clone(), origin.clone());
        async move { ok(&isr, &origin).await }
    });
    sleep(RENDER / 2).await;
    origin.0.data.store(1, SeqCst);
    isr.expire_tag("products");
    // both the visitor already waiting and the one joining get the new data
    assert_eq!(ok(&isr, &origin).await.0, "data=1");
    assert_eq!(first.await.unwrap().0, "data=1");
    assert_eq!(ok(&isr, &origin).await.1, Status::Hit);
}

#[tokio::test(start_paused = true)]
async fn revalidating_during_a_render_refreshes_again() {
    let (isr, origin) = setup();
    let first = tokio::spawn({
        let (isr, origin) = (isr.clone(), origin.clone());
        async move { ok(&isr, &origin).await }
    });
    sleep(RENDER / 2).await;
    origin.0.data.store(1, SeqCst);
    isr.revalidate_tag("products");
    first.await.unwrap();
    assert_eq!(ok(&isr, &origin).await.1, Status::Stale);
    sleep(RENDER * 2).await;
    assert_eq!(
        ok(&isr, &origin).await,
        ("data=1".into(), Status::Hit, Duration::ZERO)
    );
}

#[tokio::test(start_paused = true)]
async fn data_that_never_stops_changing_still_gets_an_answer() {
    let (isr, origin) = setup();
    let editor = tokio::spawn({
        let isr = isr.clone();
        async move {
            loop {
                isr.expire_tag("products");
                sleep(RENDER / 4).await;
            }
        }
    });
    assert_eq!(ok(&isr, &origin).await.1, Status::Miss);
    assert_eq!(origin.renders(), 3);
    editor.abort();
}

#[tokio::test(start_paused = true)]
async fn the_old_page_survives_an_outage() {
    let (isr, origin) = setup();
    ok(&isr, &origin).await;
    for fault in [&origin.0.down, &origin.0.panics, &origin.0.hangs] {
        fault.store(true, SeqCst);
        sleep(EXPIRY).await;
        assert_eq!(
            ok(&isr, &origin).await,
            ("data=0".into(), Status::Stale, Duration::ZERO)
        );
        sleep(Duration::from_secs(31)).await;
        assert_eq!(ok(&isr, &origin).await.0, "data=0");
        fault.store(false, SeqCst);
        sleep(Duration::from_secs(40)).await;
    }
    // and even past max_stale, where visitors normally wait
    origin.0.down.store(true, SeqCst);
    sleep(Duration::from_secs(3 * 24 * 60 * 60)).await;
    assert_eq!(
        ok(&isr, &origin).await,
        ("data=0".into(), Status::Stale, RENDER)
    );
}

#[tokio::test(start_paused = true)]
async fn an_outage_is_not_hammered() {
    let (isr, origin) = setup();
    ok(&isr, &origin).await;
    origin.0.down.store(true, SeqCst);
    sleep(EXPIRY).await;
    // 10 visits a second for 20 s, against one try per 5 s
    for _ in 0..200 {
        ok(&isr, &origin).await;
        sleep(Duration::from_millis(100)).await;
    }
    assert!(origin.renders() <= 5, "{}", origin.renders());
}

#[tokio::test(start_paused = true)]
async fn an_error_without_an_old_page_is_reported_and_not_cached() {
    let (isr, origin) = setup();
    origin.0.down.store(true, SeqCst);
    assert!(matches!(
        get(&isr, &origin).await.0,
        Err(RenderError::Failed(_))
    ));
    origin.0.down.store(false, SeqCst);
    origin.0.panics.store(true, SeqCst);
    assert!(matches!(
        get(&isr, &origin).await.0,
        Err(RenderError::Panicked)
    ));
    origin.0.panics.store(false, SeqCst);
    assert_eq!(ok(&isr, &origin).await.0, "data=0");
}

#[tokio::test(start_paused = true)]
async fn an_expired_page_never_returns_even_in_an_outage() {
    let (isr, origin) = setup();
    ok(&isr, &origin).await;
    origin.0.down.store(true, SeqCst);
    isr.expire_path("/p");
    assert!(get(&isr, &origin).await.0.is_err());
}

#[tokio::test(start_paused = true)]
async fn a_visitor_who_leaves_does_not_waste_the_render() {
    let (isr, origin) = setup();
    let visit = tokio::spawn({
        let (isr, origin) = (isr.clone(), origin.clone());
        async move { ok(&isr, &origin).await }
    });
    sleep(RENDER / 2).await;
    visit.abort();
    sleep(RENDER).await;
    assert_eq!(ok(&isr, &origin).await.1, Status::Hit);
    assert_eq!(origin.renders(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_page_nobody_visited_for_days_is_not_served_old() {
    let (isr, origin) = setup();
    ok(&isr, &origin).await;
    origin.0.data.store(1, SeqCst);
    sleep(Duration::from_secs(3 * 24 * 60 * 60)).await;
    assert_eq!(
        ok(&isr, &origin).await,
        ("data=1".into(), Status::Miss, RENDER)
    );
}

#[tokio::test(start_paused = true)]
async fn a_deleted_product_replaces_its_page() {
    let (isr, origin) = setup();
    ok(&isr, &origin).await;
    origin.0.not_found.store(true, SeqCst);
    sleep(EXPIRY).await;
    ok(&isr, &origin).await;
    sleep(RENDER * 2).await;
    let (served, _) = get(&isr, &origin).await;
    assert_eq!(served.unwrap().page.status, http::StatusCode::NOT_FOUND);
}

#[tokio::test(start_paused = true)]
async fn one_tag_on_many_pages_does_not_flood_the_origin() {
    let (isr, origin) = setup();
    let keys: Vec<_> = (0..500).map(|i| format!("/p/{i}")).collect();
    for key in &keys {
        isr.get(key, origin.render()).await.unwrap();
    }
    origin.0.peak.store(0, SeqCst);
    isr.revalidate_tag("products");
    for key in &keys {
        assert_eq!(
            isr.get(key, origin.render()).await.unwrap().status,
            Status::Stale
        );
    }
    // a visitor who has to wait overtakes the queue
    isr.expire_path("/p/499");
    let start = Instant::now();
    isr.get("/p/499", origin.render()).await.unwrap();
    assert!(start.elapsed() <= RENDER, "{:?}", start.elapsed());

    sleep(Duration::from_secs(30)).await;
    assert_eq!(origin.0.peak.load(SeqCst), 9);
    assert_eq!(origin.renders(), 1000);
}

#[tokio::test(start_paused = true)]
async fn revalidate_modes() {
    let isr = Isr::default();
    let renders = Arc::new(AtomicU32::new(0));
    for (mode, wait, expected) in [
        (Revalidate::OnDemand, 1_000_000, Status::Hit),
        (
            Revalidate::After(Duration::from_secs(10)),
            11,
            Status::Stale,
        ),
        (Revalidate::After(Duration::from_secs(10)), 9, Status::Hit),
        (Revalidate::NoStore, 0, Status::Miss),
    ] {
        let key = format!("/{mode:?}/{wait}");
        let render = || {
            let renders = renders.clone();
            move || {
                renders.fetch_add(1, SeqCst);
                async move { Ok(Page::html("x").revalidate(mode)) }
            }
        };
        isr.get(&key, render()).await.unwrap();
        sleep(Duration::from_secs(wait)).await;
        assert_eq!(
            isr.get(&key, render()).await.unwrap().status,
            expected,
            "{key}"
        );
    }
}

#[tokio::test]
async fn memory_stays_within_the_limit() {
    let isr = Isr::new(Config {
        max_bytes: 1024 * 1024,
        ..Config::default()
    });
    let hits = async |range: std::ops::Range<u32>| {
        let mut hits = 0;
        for i in range {
            let key = format!("/{i}");
            let served = isr
                .get(&key, || async { Ok(Page::html(vec![b'x'; 10_000])) })
                .await;
            hits += u32::from(served.unwrap().status == Status::Hit);
        }
        hits
    };
    assert_eq!(hits(0..1000).await, 0);
    sleep(Duration::from_millis(500)).await;
    let kept = hits(0..1000).await;
    assert!(kept <= 105, "{kept} pages of 10 kB in 1 MiB");
}
