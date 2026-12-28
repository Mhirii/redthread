//! The load each thread group makes.

use std::time::Duration;

use redthread_core::{ElementId, GroupLoad, LoadShape, Loops, OnError, Setting, Stage};
use redthread_ingest::jmx::{Element, Value};

use crate::variables::Variables;

pub(crate) fn load(id: ElementId, group: &Element, variables: &Variables) -> GroupLoad {
    let stage = match group.short_class() {
        "SetupThreadGroup" => Stage::SetUp,
        "PostThreadGroup" => Stage::TearDown,
        _ => Stage::Main,
    };
    let on_error = match group.text("ThreadGroup.on_sample_error") {
        Some("startnextloop") => OnError::StartNextLoop,
        Some("stopthread") => OnError::StopThread,
        Some("stoptest") => OnError::StopTest,
        Some("stoptestnow") => OnError::StopTestNow,
        _ => OnError::Continue,
    };
    let own = matches!(
        group.short_class(),
        "ThreadGroup" | "SetupThreadGroup" | "PostThreadGroup"
    );
    GroupLoad {
        element: id,
        stage,
        on_error,
        shape: own.then(|| shape(group, variables)),
    }
}

fn shape(group: &Element, variables: &Variables) -> LoadShape {
    let written = |name: &str| group.text(name).unwrap_or_default();
    let seconds = |name: &str| variables.setting(written(name), seconds);
    let loops = group
        .property("ThreadGroup.main_controller")
        .and_then(|controller: &Value| controller.text("LoopController.loops"))
        .unwrap_or_default();
    // Without the schedule, JMeter ignores both, whatever they hold.
    let scheduled = |name: &str| -> Option<Setting<Duration>> {
        let on = group.text("ThreadGroup.scheduler") == Some("true");
        (on && !written(name).is_empty()).then(|| seconds(name))
    };
    LoadShape {
        threads: variables.setting(written("ThreadGroup.num_threads"), |text| text.parse().ok()),
        ramp_up: seconds("ThreadGroup.ramp_time"),
        loops: variables.setting(loops, |text| match text.parse::<i64>().ok()? {
            -1 => Some(Loops::Forever),
            times => u32::try_from(times).ok().map(Loops::Times),
        }),
        delay: scheduled("ThreadGroup.delay"),
        duration: scheduled("ThreadGroup.duration"),
    }
}

fn seconds(text: &str) -> Option<Duration> {
    let seconds = text.parse::<u32>().ok()?;
    Some(Duration::from_secs(seconds.into()))
}
