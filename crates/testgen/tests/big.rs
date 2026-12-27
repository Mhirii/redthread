use redthread_testgen::{Scenario, generate, write_big};

fn big(seed: u64, bytes: u64) -> Vec<u8> {
    let mut out = Vec::new();
    write_big(seed, bytes, &mut out).expect("writes");
    out
}

#[test]
fn the_same_seed_gives_the_same_bytes() {
    assert_eq!(big(3, 100_000), big(3, 100_000));
    assert_ne!(big(3, 100_000), big(4, 100_000));
}

#[test]
fn it_stops_at_the_first_whole_line_past_the_size() {
    let out = big(1, 100_000);
    assert!(out.ends_with(b"\n"));
    let last = out[..out.len() - 1]
        .iter()
        .rposition(|byte| *byte == b'\n')
        .expect("lines");
    assert!(last + 1 < 100_000 && out.len() >= 100_000);
}

#[test]
fn it_repeats_the_login_cascade_one_run_later() {
    let once = generate(Scenario::LoginCascade, 1)
        .expect("generates")
        .results;
    let twice = big(1, once.len() as u64 * 3 / 2);
    assert!(twice.starts_with(&once));

    let first_line = |bytes: &[u8]| {
        let line = std::str::from_utf8(bytes).expect("UTF-8").lines().next();
        let (time, rest) = line.expect("line").split_once(',').expect("fields");
        (time.parse::<i64>().expect("time"), rest.to_owned())
    };
    let header = once.iter().position(|byte| *byte == b'\n').expect("header") + 1;
    let (start, row) = first_line(&once[header..]);
    let (later, again) = first_line(&twice[once.len()..]);
    assert_eq!(later - start, 20 * 60 * 1000);
    assert_eq!(again, row);
}
