use super::*;

#[test]
fn comments_aliases_and_dual_stack() {
    let r = analyze(
        "\u{feff}# example\r\n  127.0.0.1\tLOCALHOST localhost.test # Note\r\n::1 localhost.\n",
        None,
    )
    .unwrap();
    assert_eq!(r.mappings.len(), 3);
    assert_eq!(r.priority.count + r.errors.count, 0);
    assert_eq!(r.review.count, 1);
    assert!(r.review.lines[0].starts_with("Line 2 "));
}

#[test]
fn flags_bad_lines_and_conflicts() {
    let r = analyze(
        "bad host\n10.1.1.1\n::1 *.domain\n10.1.1.1 server\n10.1.1.2 SERVER.\n10.1.1.2 server\n",
        None,
    )
    .unwrap();
    assert_eq!(r.errors.count, 3);
    assert_eq!(r.priority.count, 1);
    assert!(r.priority.lines[0].contains("line 4"));
    assert!(r.review.lines.last().unwrap().contains("duplicates line 5"));
}

#[test]
fn protected_names_use_domain_boundaries() {
    let r=analyze("0.0.0.0 LOGIN.Live.com. a.windowsupdate.com notpaypal.com\n192.0.2.1 localhost\n::ffff:127.0.0.1 dev.localhost",None).unwrap();
    assert_eq!(r.priority.count, 3);
    assert_eq!(r.review.count, 1);
    assert!(r.review.lines[0].contains("notpaypal.com"));
}

#[test]
fn compares_mappings_and_ignores_cosmetic_changes() {
    let old = analyze("127.0.0.1 dev\n::1 localhost", None).unwrap();
    assert!(old.changes.is_none());
    let new = analyze("::1 LOCALHOST # comment\n127.0.0.1 DEV.", Some(&old)).unwrap();
    assert_eq!(new.changes.as_ref().unwrap().count, 0);
    let next = analyze("::1 localhost\n192.0.2.1 dev", Some(&new)).unwrap();
    let diff = next.changes.unwrap();
    assert_eq!(diff.count, 2);
    assert!(diff.lines[0].contains("Added dev"));
    assert!(diff.lines[1].contains("Removed dev"));
}

#[test]
fn priority_findings_survive_long_blocklists() {
    let mut input = (0..200)
        .map(|i| format!("0.0.0.0 test{i}.example\n"))
        .collect::<String>();
    input.push_str("0.0.0.0 update.microsoft.com");
    let r = analyze(&input, None).unwrap();
    assert_eq!(r.review.lines.len(), DISPLAY);
    assert_eq!(r.review.count, 200);
    assert_eq!(r.priority.count, 1);
}

#[test]
#[ignore = "reads the local Windows hosts file"]
fn local_report() {
    let r = scan(None).unwrap();
    println!(
        "{} mappings, {} errors, {} priority, {} review",
        r.mappings.len(),
        r.errors.count,
        r.priority.count,
        r.review.count
    );
}
