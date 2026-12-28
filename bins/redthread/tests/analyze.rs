//! `redthread analyze` as a process of its own, without anything else running.
#![allow(clippy::unwrap_used, reason = "test helpers")]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use redthread_testgen::{Scenario, generate};
use tempfile::TempDir;

/// Whether it worked, and what it printed.
fn analyze(folder: &Path, arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_redthread"))
        .env_clear()
        .arg("analyze")
        .arg(folder)
        .args(arguments)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success() || error.is_empty(), "{error}");
    (output.status.success(), text + &error)
}

/// Every file with its content.
fn content(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            let inside = content(&path).into_iter();
            files.extend(inside.map(|(file, content)| (format!("{name}/{file}"), content)));
        } else {
            files.insert(name, fs::read(path).unwrap());
        }
    }
    files
}

/// The text of each scenario, looked at by a person when it changes.
#[test]
fn the_scenarios_print_what_they_show() {
    for (scenario, name, expected) in [
        (
            Scenario::CleanRun,
            "clean-run",
            include_str!("analyze/clean-run.txt"),
        ),
        (
            Scenario::LoginCascade,
            "login-cascade",
            include_str!("analyze/login-cascade.txt"),
        ),
        (
            Scenario::ErrorBurst,
            "error-burst",
            include_str!("analyze/error-burst.txt"),
        ),
        (
            Scenario::GeneralOutage,
            "general-outage",
            include_str!("analyze/general-outage.txt"),
        ),
        (
            Scenario::Regression,
            "regression",
            include_str!("analyze/regression.txt"),
        ),
        (
            Scenario::LoadOnly,
            "load-only",
            include_str!("analyze/load-only.txt"),
        ),
        (
            Scenario::PoolSaturation,
            "pool-saturation",
            include_str!("analyze/pool-saturation.txt"),
        ),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let run = folder.path().join(name);
        generate(scenario, 1).unwrap().write_to(&run).unwrap();
        let before = content(folder.path());
        let slas = run.join("slas.yaml");
        // The folder of the run, and the one around it.
        for folder in [&run, folder.path()] {
            let (worked, text) = analyze(folder, &["--slas", slas.to_str().unwrap()]);
            assert!(worked, "{text}");
            assert_eq!(text, expected, "{name}");
        }
        assert_eq!(content(folder.path()), before);
    }
}

#[test]
fn a_run_is_compared_with_the_baseline() {
    let folder = tempfile::tempdir().unwrap();
    for (scenario, name) in [
        (Scenario::CleanRun, "clean-run"),
        (Scenario::Regression, "regression"),
    ] {
        let data = generate(scenario, 1).unwrap();
        data.write_to(&folder.path().join(name)).unwrap();
    }
    let slas = folder.path().join("clean-run/slas.yaml");
    let analyze = |baseline: &str| {
        let slas = slas.to_str().unwrap();
        analyze(folder.path(), &["--slas", slas, "--baseline", baseline])
    };
    let (worked, text) = analyze("clean-run");
    assert!(worked, "{text}");
    let expected = include_str!("analyze/regression-against-clean-run.txt");
    let (_, regression) = text.split_once("Run regression").unwrap();
    let (_, against) = regression.split_once("Against the baseline\n").unwrap();
    let (against, _) = against.split_once("\n\n").unwrap();
    assert_eq!(against.to_owned() + "\n", expected);
    assert_eq!(text.matches("Against the baseline").count(), 1);
    assert!(!text.contains("The scripts differ"), "{text}");

    let (worked, text) = analyze("monday");
    assert!(!worked);
    let message = "no run monday to compare with. The runs are: clean-run, regression";
    assert!(text.contains(message), "{text}");

    let script = folder.path().join("clean-run/script.jmx");
    let changed = fs::read_to_string(&script).unwrap() + "\n";
    fs::write(script, changed).unwrap();
    let (worked, text) = analyze("clean-run");
    assert!(worked && text.contains("The scripts differ"), "{text}");
}

const SCRIPT: &str = r#"<jmeterTestPlan><hashTree>
  <TestPlan testname="Plan" enabled="true"/><hashTree>
    <ThreadGroup testname="Users" enabled="true">
      <stringProp name="ThreadGroup.num_threads">50</stringProp>
      <stringProp name="ThreadGroup.ramp_time">60</stringProp>
      <boolProp name="ThreadGroup.scheduler">true</boolProp>
      <stringProp name="ThreadGroup.duration">600</stringProp>
    </ThreadGroup><hashTree>
      <TransactionController testname="Search" enabled="true"/><hashTree/>
    </hashTree>
  </hashTree>
</hashTree></jmeterTestPlan>"#;
const SLAS: &str = "default: { avg_ms: 1000 }";
const HEADER: &str = "timeStamp,elapsed,label,responseMessage,threadName,success\n";

/// One user action per second, slow in the first minute.
fn results() -> String {
    let line = |second: i64| {
        let start = 1_772_528_400_000 + second * 1_000;
        let elapsed = if second < 60 { 3_000 } else { 400 };
        let action = "\"Number of samples in transaction : 1, number of failing samples : 0\"";
        format!("{start},{elapsed},Search,{action},Users 1-1,true\n")
    };
    HEADER.to_owned() + &(0..600).map(line).collect::<String>()
}

fn folder(files: &[(&str, &str)]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, content) in files {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    folder
}

/// The text for this folder and its `slas.yaml`.
fn text(folder: &TempDir, arguments: &[&str]) -> (bool, String) {
    let slas = folder.path().join("slas.yaml");
    let slas = ["--slas", slas.to_str().unwrap()];
    analyze(folder.path(), &[&slas, arguments].concat())
}

#[test]
fn a_limit_that_only_the_ramp_up_breaks_is_printed_like_that() {
    let folder = folder(&[
        ("slas.yaml", SLAS),
        ("script.jmx", SCRIPT),
        ("results.jtl", &results()),
    ]);
    let (worked, text) = text(&folder, &[]);
    assert!(worked, "{text}");
    // 42 users at the start of the last 10 s of the ramp-up.
    let expected = "
Limits that only a phase breaks
  Users > Search
    average, limit 1 s: passes with 660 ms
      ramp-up, up to 42 users: fails with 3 s
      steady load, 50 users: passes with 400 ms
";
    assert!(text.contains(expected), "{text}");
    assert!(!text.contains("Broken limits"), "{text}");
}

#[test]
fn each_folder_is_a_run_and_named_files_are_one() {
    let results = results();
    let folder = folder(&[
        ("slas.yaml", SLAS),
        ("script.jmx", SCRIPT),
        ("one/results.jtl", &results),
        ("two/results.jtl", &results),
        ("two/more.jtl", &results.replace("Users 1-1", "Users 1-2")),
        ("notes/read me.txt", "Nothing."),
    ]);
    let (worked, text) = text(&folder, &[]);
    assert!(worked, "{text}");
    let runs: Vec<&str> = (text.lines())
        .filter(|line| line.starts_with("Run "))
        .collect();
    assert_eq!(runs, ["Run one", "Run two"]);
    assert!(text.contains("active threads of these files are added up"));

    let named = "--run=Monday=one/results.jtl,script.jmx";
    let (worked, text) = self::text(&folder, &[named, "--timezone", "Europe/Zurich"]);
    assert!(worked, "{text}");
    assert!(text.starts_with("Run Monday\n"), "{text}");
    assert!(
        text.contains("3 Mar 2026, 10:00:00 to 10:09:59 CET"),
        "{text}"
    );
}

#[test]
fn what_stops_it_says_what_to_do() {
    let good = results();
    let of = |date: &str| {
        let header = "timeStamp,elapsed,label,threadName,success\n";
        format!("{header}{date} 09:00:00,400,Search,Users 1-1,true\n")
    };
    let unclear = of("03/04/2026");
    let broken = good.clone() + &"broken\n".repeat(30);
    let files = |results: &str| {
        folder(&[
            ("slas.yaml", SLAS),
            ("script.jmx", SCRIPT),
            ("results.jtl", results),
        ])
    };
    let stops = |folder: &TempDir, arguments: &[&str], message: &str| {
        let (worked, text) = text(folder, arguments);
        assert!(!worked, "{text}");
        assert!(text.contains(message), "{text}");
    };

    let folder = files(&good);
    let (worked, text) = analyze(folder.path(), &[]);
    assert!(!worked);
    assert!(text.contains("limits are required"), "{text}");
    assert!(text.contains("--slas"), "{text}");
    fs::remove_file(folder.path().join("results.jtl")).unwrap();
    stops(
        &folder,
        &[],
        "holds no results. Give a folder with .jtl files",
    );

    stops(&files(&unclear), &[], "--date-order");
    let order = ["--date-order", "day-first"];
    let (worked, text) = self::text(&files(&unclear), &order);
    assert!(worked, "{text}");
    assert!(text.contains("3 Apr 2026"), "{text}");
    assert!(
        text.contains("read as UTC. Set it with --timezone"),
        "{text}"
    );
    assert!(text.contains("Search: too few to say, 1 sample"), "{text}");

    stops(&files(&broken), &[], "--accept-broken");
    let (worked, text) = self::text(&files(&broken), &["--accept-broken"]);
    assert!(worked, "{text}");
    assert!(text.contains("30 broken lines left out"), "{text}");

    let folder = files(&good);
    fs::write(folder.path().join("other.jmx"), SCRIPT).unwrap();
    stops(
        &folder,
        &[],
        "other.jmx, script.jmx. Name only the files it used with --run",
    );
    fs::remove_file(folder.path().join("other.jmx")).unwrap();
    fs::remove_file(folder.path().join("script.jmx")).unwrap();
    stops(
        &folder,
        &[],
        "has no script. Put its .jmx file next to its results",
    );
}

#[test]
fn no_results_are_left_out_or_counted_twice_without_a_word() {
    let results = results();
    // The folder itself is a run too.
    let folder = folder(&[
        ("slas.yaml", SLAS),
        ("script.jmx", SCRIPT),
        ("results.jtl", &results),
        ("older/results.jtl", &results),
    ]);
    let (worked, text) = text(&folder, &[]);
    assert!(worked, "{text}");
    assert_eq!(text.matches("Run ").count(), 2, "{text}");
    assert!(!text.contains("overlap"), "{text}");

    let stops = |folder: &TempDir, arguments: &[&str], message: &str| {
        let (worked, text) = self::text(folder, arguments);
        assert!(!worked && !text.contains("Phases"), "{text}");
        assert!(text.contains(message), "{text}");
    };
    let twice = "are the same results, so every request would count twice";
    fs::write(folder.path().join("results.jtl.gz"), "packed").unwrap();
    stops(&folder, &[], twice);
    fs::rename(
        folder.path().join("results.jtl.gz"),
        folder.path().join("copy.jtl"),
    )
    .unwrap();
    fs::write(folder.path().join("copy.jtl"), &results).unwrap();
    stops(&folder, &[], twice);
    stops(
        &folder,
        &["--run", "Monday=script.jmx"],
        "Monday names no results",
    );
    stops(
        &folder,
        &["--run", "Monday=results.jtl"],
        "or name it in --run",
    );

    // Another test, later on the same day.
    let later = results.replace("17725", "17726");
    fs::write(folder.path().join("copy.jtl"), later).unwrap();
    let (worked, text) = self::text(&folder, &[]);
    assert!(worked, "{text}");
    assert!(text.contains("These files don't overlap in time"), "{text}");
}

#[test]
fn what_nobody_can_judge_is_said() {
    // Without the thread name, and with a label that isn't in the script.
    let mut results = "timeStamp,elapsed,label,responseMessage,success\n".to_owned();
    for second in 0..3_000 {
        let start = 1_772_528_400_000 + i64::from(second) * 1_000;
        // 1000.3 ms and 1.0003% on average, both just over the limit.
        let elapsed = 1_000 + i64::from(second % 10 < 3);
        if second < 2_999 {
            results += &format!("{start},{elapsed},Search,OK,{}\n", second >= 30);
        }
        results += &format!("{start},5,Unknown,OK,true\n");
    }
    let script = r#"<jmeterTestPlan><hashTree>
      <TestPlan testname="Plan" enabled="true"/><hashTree>
        <ThreadGroup testname="Users" enabled="true"/><hashTree>
          <HTTPSamplerProxy testname="Search" enabled="true"/><hashTree/>
          <HTTPSamplerProxy testname="Never" enabled="true"/><hashTree/>
          <HTTPSamplerProxy testname="Off" enabled="false"/><hashTree/>
          <TestAction testname="Think time" enabled="true"/><hashTree/>
          <IncludeController testname="Shared" enabled="true">
            <stringProp name="IncludeController.includepath">parts/shared.jmx</stringProp>
          </IncludeController><hashTree/>
          <IncludeController testname="Lost" enabled="true">
            <stringProp name="IncludeController.includepath">lost.jmx</stringProp>
          </IncludeController><hashTree/>
        </hashTree>
        <com.example.SpikeThreadGroup testname="Spike" enabled="true"/><hashTree/>
      </hashTree>
    </hashTree></jmeterTestPlan>"#;
    let shared = r#"<jmeterTestPlan><hashTree>
      <TestPlan testname="Plan" enabled="true"/><hashTree>
        <TestFragmentController testname="Fragment" enabled="true"/><hashTree>
          <HTTPSamplerProxy testname="Pay" enabled="true"/><hashTree/>
        </hashTree>
      </hashTree>
    </hashTree></jmeterTestPlan>"#;
    let slas = "
default: { avg_ms: 1000, error_rate: 0.01 }
overrides: { Off: { avg_ms: 5 }, Users > Search: { avg_ms: 5 } }";
    let folder = folder(&[
        ("slas.yaml", slas),
        ("script.jmx", script),
        ("shared.jmx", shared),
        ("results.jtl", &results),
    ]);
    let (worked, text) = text(&folder, &[]);
    assert!(worked, "{text}");
    for line in [
        "    Without threadName, this is off: telling thread groups apart",
        "Neither the script nor the results say how the load changed",
        "    average, limit 1 s: fails with just over 1 s",
        "    errors, limit 1%: fails with just over 1%",
        "  Users > Never: not in the results",
        "Pay: not in the results",
        "  The limits for \"Off\": no user action or request that runs in the script has this name\n",
        "has this name. Write only the last part, without what is around it\n",
        "  The planned load of Spike: this kind of thread group isn't known",
        "  Users > Lost: it includes lost.jmx, which isn't there",
        "  3,000 rows of \"Unknown\": nothing in the script has this name",
    ] {
        assert!(text.contains(line), "{line}\n\n{text}");
    }
    assert!(!text.contains("Think time"), "{text}");
}

#[test]
fn times_are_read_as_the_flags_say() {
    let line = "05/04/2026 09:00:10,10000,Search,Users 1-1,true\n";
    let results = format!("timeStamp,elapsed,label,threadName,success\n{line}");
    let folder = folder(&[
        ("slas.yaml", SLAS),
        ("script.jmx", SCRIPT),
        ("results.jtl", &results),
    ]);
    for (arguments, time) in [
        (["month-first", "start"], "4 May 2026, 09:00:10 to 09:00:20"),
        (["day-first", "end"], "5 Apr 2026, 09:00:00 to 09:00:10"),
    ] {
        let [order, row] = arguments;
        let flags = ["--date-order", order, "--row-time", row];
        let (worked, text) = text(&folder, &flags);
        assert!(worked, "{text}");
        assert!(text.contains(time), "{text}");
    }
}
