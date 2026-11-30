//@ rules: test-cannot-fail, tautological-assert, assert-in-detached-task, masked-test-failure, cfg-test-in-production, fixed-temp-path
//@ file: src/bad.rs
#[test]
fn early_return_in_let_else() {
    let index = parse(&file);
    let Some(index) = index else {
        return; //~ test-cannot-fail
    };
    assert_eq!(index.len, 1, "len");
}

#[test]
fn early_return_in_if() {
    if skip() {
        return; //~ test-cannot-fail
    }
    assert!(run(), "runs");
}

#[test]
fn return_in_nested_trait_impl() {
    struct Chunks { at: usize }
    impl std::io::Read for Chunks {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            if self.at > 3 {
                return Ok(0);
            }
            self.at += 1;
            Ok(1)
        }
    }
    assert_eq!(read_all(Chunks { at: 0 }), 4, "chunks");
}

#[test]
fn return_after_nested_impl_is_still_reported() {
    struct Chunks;
    impl Chunks {
        fn size(&self) -> usize { 1 }
    }
    if skip() {
        return; //~ test-cannot-fail
    }
    assert_eq!(Chunks.size(), 1, "size");
}

#[test]
fn return_after_waiting_helper() {
    let Some(into) = pick() else {
        session.send_enter();
        session.wait_for(&ran(into));
        return;
    };
    assert!(into.ready(), "ready");
}

#[test]
fn return_after_plain_calls() {
    let Some(into) = pick() else {
        session.send_enter();
        session.flush(&ran(into));
        return; //~ test-cannot-fail
    };
    assert!(into.ready(), "ready");
}

#[test]
fn early_ok_return() -> Result<(), Failure> {
    if skip() {
        return Ok(()); //~ test-cannot-fail
    }
    assert!(run(), "runs");
    Ok(())
}

#[test]
fn conditional_assert() {
    if let Some(found) = run() { //~ test-cannot-fail
        assert_eq!(found, 1, "found");
    }
}

#[test]
fn trivial_arm() {
    match run() {
        Ok(found) => assert_eq!(found, 1, "found"),
        Err(_) => {} //~ test-cannot-fail
    }
}

fn tautologies() {
    assert_eq!(width, width, "same"); //~ tautological-assert
    assert_ne!(state.count, state.count, "differ"); //~ tautological-assert
    assert_eq!(1, 1, "one"); //~ tautological-assert
    assert_eq!(2 + 2, 4, "sum"); //~ tautological-assert
    assert!(width == width, "same"); //~ tautological-assert
    assert!(a.b != a.b, "differ"); //~ tautological-assert
    assert!(total_damage(2, 3) > 0 || true); //~ tautological-assert
    assert!((x > 0) || (true), "paren"); //~ tautological-assert
    debug_assert!(!(ready() && false), "never"); //~ tautological-assert
    assert!(true); //~ tautological-assert
    assert!(total_damage(2, 3) > 0 && true, "real");
    assert!(ready() || other(), "real");
    assert!(false || ready(), "real");
}

#[test]
fn detached() {
    std::thread::spawn(|| { //~ assert-in-detached-task
        assert!(run(), "runs");
    });
    let _handle = tokio::spawn(async { //~ assert-in-detached-task
        assert!(run().await, "runs");
    });
    let _ = std::thread::spawn(|| assert!(run(), "runs")); //~ assert-in-detached-task
}

fn background() {
    tokio::task::spawn_blocking(|| assert!(run(), "runs")); //~ assert-in-detached-task
}

#[test]
fn masked() {
    assert_eq!(parse(&text).unwrap_or_default(), 0, "count"); //~ masked-test-failure
    let size = read(&text).unwrap_or_default();
    assert_eq!(size, "", "size"); //~ masked-test-failure
    assert_eq!(parse(&text).unwrap_or(5), 5, "five"); //~ masked-test-failure
    assert_eq!(parse(&text).unwrap_or_else(|_| 5), 5, "five"); //~ masked-test-failure
    assert_eq!(parse(&text).map_or(5, |v| v), 5, "five"); //~ masked-test-failure
    assert_eq!(parse(&a).unwrap_or(1), parse(&b).unwrap_or(2), "same"); //~ masked-test-failure
    assert!(parse(&text).unwrap_or_default() == Vec::new(), "empty"); //~ masked-test-failure
}

fn production() {
    if cfg!(test) { //~ cfg-test-in-production
        shortcut();
    }
}

#[cfg(not(test))] //~ cfg-test-in-production
fn real_only() {}

#[test]
fn names_that_only_look_unique() {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let a = std::env::temp_dir().join(format!("counted-{n}")); //~ fixed-temp-path
    let b = std::env::temp_dir().join("tempfile_test.txt"); //~ fixed-temp-path
    let c = std::env::temp_dir().join("instant-cache"); //~ fixed-temp-path
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let d = std::env::temp_dir().join(format!("stamped-{secs}")); //~ fixed-temp-path
    let e = std::env::temp_dir().join(format!("run-{}", Uuid::nil())); //~ fixed-temp-path
}

#[test]
fn first_sharer() {
    let a = std::env::temp_dir().join("shared-cache"); //~ fixed-temp-path: shared by every test
}

#[test]
fn second_sharer() {
    let a = std::env::temp_dir().join("shared-cache"); //~ fixed-temp-path: shared by every test
}

#[test]
fn bindings_named_like_markers() {
    let helper = std::env::temp_dir().join(format!("{}", tempfile())); //~ fixed-temp-path
    let own = tempdir();
    let a0 = std::env::temp_dir().join(format!("{}", tempdir())); //~ fixed-temp-path
    let tempdir = "cache";
    let a = std::env::temp_dir().join(tempdir); //~ fixed-temp-path
    let tempfile = "state";
    let b = std::env::temp_dir().join(format!("{tempfile}.db")); //~ fixed-temp-path
}

#[test]
fn writes_to_tmp() {
    std::fs::write("/tmp/ytm-out", b"x").expect("writes"); //~ fixed-temp-path: persists between runs
    let file = std::fs::File::create("/tmp/ytm-file").expect("creates"); //~ fixed-temp-path
    let dir = std::env::temp_dir().join(format!("ytmusic-tui-test-{}", std::process::id())); //~ fixed-temp-path
    let base = std::env::temp_dir();
    let other = base.join("fixed"); //~ fixed-temp-path
}

//@ file: src/clean.rs
#[test]
fn unique_temp_names() {
    let t = std::env::temp_dir().join(format!("{}", tempfile::tempdir().unwrap().path().display()));
    let a = std::env::temp_dir().join(format!("lrclib-{}", Uuid::new_v4()));
    let unique = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let b = std::env::temp_dir().join(format!("lrclib-{}-{unique}.sqlite3", std::process::id()));
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let c = std::env::temp_dir().join(format!("lrclib-{}-{n}", std::process::id()));
    std::fs::write(format!("/tmp/job-{}", Uuid::new_v4()), b"x").expect("writes");
}

#[test]
fn returns_an_error() -> Result<(), Failure> {
    if bad() {
        return Err(Failure);
    }
    Ok(())
}

#[test]
fn asserts_before_returning() {
    assert!(run(), "runs");
    if done() {
        return;
    }
}

#[test]
fn loops_are_not_judged() {
    for item in items() {
        if item.ready {
            assert!(item.ok, "ok");
        }
        if item.skip {
            return;
        }
    }
    assert!(run(), "runs");
}

#[test]
fn closures_are_not_judged() {
    let f = |x: u8| {
        if x > 1 {
            return;
        }
    };
    f(1);
    assert!(run(), "runs");
}

#[test]
fn both_branches_assert() {
    if flag() {
        assert!(a(), "a");
    } else {
        assert!(b(), "b");
    }
}

#[test]
fn every_arm_fails_or_asserts() {
    match run() {
        Ok(v) => assert_eq!(v, 1, "v"),
        Err(_) => panic!("failed"),
    }
}

fn not_a_test() {
    if flag() {
        assert!(a(), "a");
    }
    return;
}

fn real_checks() {
    assert_eq!(hash(&x), hash(&x), "stable");
    assert_eq!(a.clone(), a, "clone");
    assert_eq!(width, 4, "width");
    assert_eq!(x.len(), 1, "len");
    assert!(width == limit, "fits");
    assert_eq!(a.b, a.c, "fields");
}

#[test]
fn joined() {
    let handle = std::thread::spawn(|| assert!(run(), "runs"));
    handle.join().expect("thread ends");
    let task = tokio::spawn(async { assert!(run().await, "runs") });
    task.await.expect("task ends");
    std::thread::spawn(|| assert!(run(), "runs")).join().expect("joins");
    tokio::task::spawn_blocking(|| assert!(run(), "runs")).await.expect("ends");
    handles.push(std::thread::spawn(|| assert!(run(), "runs")));
    std::thread::spawn(|| run());
}

#[test]
fn honest_fallbacks() {
    assert_eq!(parse(&text).unwrap_or_default(), 7, "seven");
    assert_eq!(parse(&text).unwrap_or(5), 6, "six");
    assert_eq!(parse(&text).expect("parses"), 0, "zero");
}

#[cfg_attr(test, derive(Debug))]
struct Shown;

#[cfg(any(test, feature = "x"))]
fn maybe() {}

#[cfg(test)]
use helper::Thing;

#[cfg(test)]
mod tests {
    fn gated() {
        if cfg!(test) {}
    }

    #[cfg(not(test))]
    fn unused() {}
}

#[test]
fn names_its_dir() {
    let dir = std::env::temp_dir().join(format!("{}-{}", "names_its_dir", std::process::id()));
    let again = std::env::temp_dir().join(module_path!());
    let scratch = tempfile::tempdir().expect("tempdir");
    std::fs::write(scratch.path().join("out"), b"x").expect("writes");
    let name = format!("names_its_dir-{}", std::process::id());
    let named = std::env::temp_dir().join(name);
}

fn not_a_test_either() {
    std::fs::write("/tmp/x", b"x");
}

#[test]
fn unconditional_assert_excuses_the_extra_one() {
    assert!(cfg.valid(), "valid");
    if cfg!(windows) {
        assert!(out.contains("\r\n"), "crlf");
    }
}

#[test]
fn unwrap_excuses_the_extra_one() {
    let out = run().unwrap();
    if out.long {
        assert!(out.ok, "ok");
    }
}

#[test]
fn skip_when_the_shell_is_missing() {
    if !installed("fish") {
        eprintln!("skipping: fish is not installed");
        return;
    }
    assert!(run(), "runs");
}

#[test]
fn skip_with_println() -> Result<(), Failure> {
    if !installed("fish") {
        println!("Skip: no fish");
        return Ok(());
    }
    assert!(run(), "runs");
    Ok(())
}

//@ file: src/skips_bad.rs
#[test]
fn silent_return_is_not_a_skip() {
    if !ready("fish") {
        eprintln!("fish is missing");
        return; //~ test-cannot-fail
    }
    assert!(run(), "runs");
}

#[test]
fn a_method_of_the_value_under_test_is_not_a_probe() {
    let outcome = run();
    if !outcome.is_ready() {
        return; //~ test-cannot-fail
    }
    assert!(outcome.ok, "ok");
}

#[rstest]
fn rstest_conditional_assert() {
    if let Some(found) = run() { //~ test-cannot-fail
        assert_eq!(found, 1, "found");
    }
}

//@ file: src/env_skips.rs
#[test]
fn skips_without_a_probe_hit() {
    if !has_command("fish") {
        return;
    }
    assert!(run(), "runs");
}

#[test]
fn skips_on_a_platform() {
    if cfg!(not(windows)) {
        return;
    }
    assert!(run(), "runs");
}

#[test]
fn skips_on_an_old_server() -> Result<(), Failure> {
    if matches!(server_version_num(), Some(v) if v < 110000) {
        return Ok(());
    }
    assert!(run(), "runs");
    Ok(())
}

#[test]
fn skips_without_a_variable() {
    if std::env::var("DATABASE").is_err() {
        return;
    }
    assert!(run(), "runs");
}

#[test]
fn leaves_on_a_result_of_the_code() {
    if parse(&text).is_err() {
        return; //~ test-cannot-fail
    }
    assert!(run(), "runs");
}

#[test]
fn leaves_on_an_ordinary_condition() {
    let rows = load();
    if rows.len() > 3 {
        return; //~ test-cannot-fail
    }
    assert!(run(), "runs");
}

//@ file: src/reflexive.rs
#[test]
fn partial_eq_floats() {
    let map = Map::default();
    assert_eq!(map, map);
}

#[test]
fn reflexive_with_the_other_cases() {
    let (a, b) = (queue(1), queue(2));
    assert!(a == a);
    assert_ne!(a, b, "differ");
}

#[test]
fn bare_self_comparison() {
    let width = measure();
    assert_eq!(width, width, "same"); //~ tautological-assert
}

//@ file: src/option_field.rs
#[test]
fn field_defaults_are_not_failed_calls() {
    let after = snapshot();
    assert_eq!(after.usage.output.unwrap_or(0), 0, "no output");
    let count = after.usage.input;
    assert_eq!(count.unwrap_or_default(), 0, "no input");
    assert_eq!(parse(&text).unwrap_or(0), 0, "zero"); //~ masked-test-failure
}

//@ file: src/skip_comments.rs
#[test]
fn comment_above_the_guard() {
    // The probe may be missing here, so skip this test.
    if !ready() {
        return;
    }
    assert!(run(), "runs");
}

#[test]
fn comment_inside_the_branch() {
    if !ready() {
        // skipped when nothing is mounted
        return;
    }
    assert!(run(), "runs");
}

#[test]
fn comment_above_let_else() {
    // Skipping: no index yet.
    let Some(index) = load() else {
        return;
    };
    assert_eq!(index.len, 1, "len");
}

#[test]
fn comment_without_the_word() {
    // the probe may be missing
    if !ready() {
        return; //~ test-cannot-fail
    }
    assert!(run(), "runs");
}

#[test]
fn skip_comment_too_far_above() {
    // skip this test
    let ready = true;

    if !ready() {
        return; //~ test-cannot-fail
    }
    assert!(ready, "ready");
}

//@ file: src/setup_helpers.rs
#[test]
fn needs_a_shell() {
    let Some(shell) = Shell::open_session(&setup) else {
        return;
    };
    assert!(shell.ready(), "ready");
}

#[test]
fn needs_a_locked_tree() {
    let Some(_locked) = support::ReadOnlyTree::lock_tree(&dir) else {
        return;
    };
    assert!(run(), "runs");
}

#[test]
fn production_setup_stays_reported() {
    let Some(engine) = Engine::open_engine(&setup) else {
        return; //~ test-cannot-fail
    };
    assert!(engine.ready(), "ready");
}

#[test]
fn helper_with_more_than_a_return_stays_reported() {
    let Some(shell) = Shell::open_session(&setup) else {
        log();
        return; //~ test-cannot-fail
    };
    assert!(shell.ready(), "ready");
}

pub struct Engine;

impl Engine {
    pub fn open_engine(setup: &Setup) -> Option<Self> {
        Some(Self)
    }
}

//@ file: src/test_utils/shell.rs
pub struct Shell;

impl Shell {
    pub fn open_session(setup: &Setup) -> Option<Self> {
        Some(Self)
    }
}

pub struct ReadOnlyTree;

impl ReadOnlyTree {
    pub fn lock_tree(dir: &Path) -> Option<Self> {
        Some(Self)
    }
}
