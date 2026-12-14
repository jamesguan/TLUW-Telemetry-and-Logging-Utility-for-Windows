use super::*;
use std::fs;

fn finish(state: &mut State) {
    let start = Instant::now();
    while state.job.is_some() {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
        state.poll();
    }
}

#[test]
fn known_hashes_and_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample");
    fs::write(&path, b"abc").unwrap();
    for (method,expected) in [
        ("SHA256","ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        ("SHA512","ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"),
        ("SHA384","cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"),
        ("SHA1","a9993e364706816aba3e25717850c26c9cd0d89d"),
        ("MD5","900150983cd24fb0d6963f7d28e17f72")
    ]{
        assert_eq!(files::algorithm(expected),Some(method));
        assert_eq!(files::hash(&path,method,&AtomicBool::new(false),|_|{}).unwrap(),expected);
    }
    assert_eq!(
        files::hash(&path, "SHA256", &AtomicBool::new(true), |_| {})
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::Interrupted
    );
}

#[test]
fn verify_mixed_list_and_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("empty file"), []).unwrap();
    let list = dir.path().join("hashes.txt");
    fs::write(&list,format!("\u{feff}# comment\r\n; ignored\nD41D8CD98F00B204E9800998ECF8427E *empty file\n{}  empty file\n{} *missing", "0".repeat(64),"1".repeat(40))).unwrap();
    let mut state = State::default();
    state.select(vec![list], true);
    state.run();
    finish(&mut state);
    assert!(
        state
            .notice
            .contains("1 matched   ·   1 mismatched   ·   1 errors"),
        "{}",
        state.notice
    );
    assert!(state.entries[1].mismatch());
    assert_eq!(state.entries[2].actual, Some(Err("Missing".into())));
    assert!(!state.can_save());
}

#[test]
fn paste_then_save_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test file.bin");
    fs::write(&path, b"abc").unwrap();
    let mut state = State::default();
    state.select(vec![path], false);
    let _ = state.update(Action::Expected("invalid".into()));
    state.run();
    assert!(state.job.is_none());
    let _ = state.update(Action::Expected(
        " 900150983CD24FB0D6963F7D28E17F72 ".into(),
    ));
    state.run();
    finish(&mut state);
    assert!(state.can_save());
    let list = dir.path().join("test.md5");
    files::save(&list, &state.entries).unwrap();
    assert!(files::save(&list, &state.entries).is_err());
    state.select(vec![list], true);
    state.run();
    finish(&mut state);
    assert!(state.notice.contains("1 matched"));
}

#[test]
fn reject_bad_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.txt");
    for line in [
        "# empty".into(),
        "bad *foo".into(),
        format!("{} *C:\\file", "0".repeat(32)),
        format!("{} *\\\\host\\share", "0".repeat(32)),
        format!("{} *foo\n", "a".repeat(32)).repeat(10001),
    ] {
        fs::write(&path, line).unwrap();
        assert!(files::load(&path).is_err());
    }
}
