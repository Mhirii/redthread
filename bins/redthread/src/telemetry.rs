//! Logs on standard output as JSON. Logs, metrics and traces over OTLP, only when configured.

use opentelemetry::global;
use opentelemetry::trace::TracerProvider;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter, WithExportConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::{
    Aggregation, Instrument, InstrumentKind, SdkMeterProvider, Stream,
};
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use crate::run::Result;

/// The queue's own messages hold the content of jobs, those of the S3 client hold addresses,
/// those of DataFusion can hold a query, and those of the MCP server hold what an agent says about
/// itself.
/// Ours say how each one ended.
const LEVELS: &str = "info,h2=off,hyper=off,tonic=off,tower=off,graphile_worker=off,object_store=off,datafusion=off,rmcp=off,opentelemetry=warn";
/// Without the exporter's own messages, or sending a log would create another one.
const SENT_LEVELS: &str = "info,h2=off,hyper=off,tonic=off,tower=off,graphile_worker=off,object_store=off,datafusion=off,rmcp=off,opentelemetry=off";

/// In seconds. The library's own start at 5, so nearly every request would fall into the first one.
const DURATIONS: [f64; 15] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0,
];
const LINES_PER_SECOND: [f64; 10] = [
    10_000.0,
    25_000.0,
    50_000.0,
    100_000.0,
    250_000.0,
    500_000.0,
    1_000_000.0,
    2_500_000.0,
    5_000_000.0,
    10_000_000.0,
];

/// The steps in which a histogram counts. The others name their own where they are recorded.
fn steps(instrument: &Instrument) -> Option<Stream> {
    if instrument.kind() != InstrumentKind::Histogram {
        return None;
    }
    let boundaries = match (instrument.name(), instrument.unit()) {
        ("redthread.read.lines_per_second", _) => LINES_PER_SECOND.to_vec(),
        (_, "s") => DURATIONS.to_vec(),
        _ => return None,
    };
    let aggregation = Aggregation::ExplicitBucketHistogram {
        boundaries,
        record_min_max: true,
    };
    let stream = Stream::builder().with_aggregation(aggregation).build();
    // Only wrong steps make it fail, and then the library's own are used.
    stream.ok()
}

pub struct Telemetry {
    traces: SdkTracerProvider,
    metrics: SdkMeterProvider,
    logs: SdkLoggerProvider,
}

impl Telemetry {
    pub fn start(endpoint: Option<&str>) -> Result<Self> {
        let resource = Resource::builder().with_service_name("redthread").build();
        // Without an endpoint these have no exporter. Spans still get their trace ID for the logs.
        let mut traces = SdkTracerProvider::builder().with_resource(resource.clone());
        let mut metrics = SdkMeterProvider::builder()
            .with_resource(resource.clone())
            .with_view(steps);
        let mut logs = SdkLoggerProvider::builder().with_resource(resource);
        if let Some(endpoint) = endpoint {
            traces = traces.with_batch_exporter(
                SpanExporter::builder()
                    .with_tonic()
                    .with_endpoint(endpoint)
                    .build()?,
            );
            metrics = metrics.with_periodic_exporter(
                MetricExporter::builder()
                    .with_tonic()
                    .with_endpoint(endpoint)
                    .build()?,
            );
            logs = logs.with_batch_exporter(
                LogExporter::builder()
                    .with_tonic()
                    .with_endpoint(endpoint)
                    .build()?,
            );
        }
        let this = Self {
            traces: traces.build(),
            metrics: metrics.build(),
            logs: logs.build(),
        };
        global::set_meter_provider(this.metrics.clone());

        let sent_logs = endpoint
            .is_some()
            .then(|| OpenTelemetryTracingBridge::new(&this.logs));
        tracing_subscriber::registry()
            .with(
                tracing_opentelemetry::layer()
                    .with_tracer(this.traces.tracer("redthread"))
                    .with_filter(EnvFilter::try_new(LEVELS)?),
            )
            .with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .flatten_event(true)
                    .with_span_list(false)
                    .with_filter(EnvFilter::try_new(LEVELS)?),
            )
            .with(sent_logs.with_filter(EnvFilter::try_new(SENT_LEVELS)?))
            .try_init()?;
        Ok(this)
    }

    /// Sends what is left. Blocks, so it runs off the async threads.
    pub fn stop(self) {
        let results = [
            ("traces", self.traces.shutdown()),
            ("logs", self.logs.shutdown()),
            ("metrics", self.metrics.shutdown()),
        ];
        for (kind, result) in results {
            if let Err(error) = result {
                eprintln!("redthread: the last {kind} weren't sent: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use opentelemetry::metrics::MeterProvider;
    use opentelemetry_sdk::error::OTelSdkResult;
    use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData, ResourceMetrics};
    use opentelemetry_sdk::metrics::{Temporality, exporter::PushMetricExporter};

    use super::*;

    /// The name of each histogram, and how many values are in each of its steps.
    type Counts = Vec<(String, Vec<u64>)>;

    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Counts>>);

    impl PushMetricExporter for Kept {
        async fn export(&self, metrics: &ResourceMetrics) -> OTelSdkResult {
            let mut kept = self.0.lock().unwrap();
            for metric in metrics.scope_metrics().flat_map(|scope| scope.metrics()) {
                if let AggregatedMetrics::F64(MetricData::Histogram(histogram)) = metric.data() {
                    for point in histogram.data_points() {
                        kept.push((metric.name().to_owned(), point.bucket_counts().collect()));
                    }
                }
            }
            Ok(())
        }

        fn force_flush(&self) -> OTelSdkResult {
            Ok(())
        }

        fn shutdown_with_timeout(&self, _: Duration) -> OTelSdkResult {
            Ok(())
        }

        fn temporality(&self) -> Temporality {
            Temporality::Cumulative
        }
    }

    #[test]
    fn a_short_and_a_long_request_fall_into_different_steps() {
        let kept = Kept::default();
        let provider = SdkMeterProvider::builder()
            .with_periodic_exporter(kept.clone())
            .with_view(steps)
            .build();
        let meter = provider.meter("test");
        let requests = meter
            .f64_histogram("http.server.request.duration")
            .with_unit("s")
            .build();
        requests.record(0.02, &[]);
        requests.record(2.0, &[]);
        let lines = meter
            .f64_histogram("redthread.read.lines_per_second")
            .build();
        lines.record(60_000.0, &[]);
        lines.record(600_000.0, &[]);
        provider.force_flush().unwrap();

        let kept = kept.0.lock().unwrap();
        assert_eq!(kept.len(), 2);
        for (name, counts) in kept.iter() {
            let used = counts.iter().filter(|count| **count > 0).count();
            assert_eq!(used, 2, "{name}: {counts:?}");
        }
    }
}
