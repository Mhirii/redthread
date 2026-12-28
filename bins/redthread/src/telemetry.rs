//! Logs on standard output as JSON. Logs, metrics and traces over OTLP, only when configured.

use opentelemetry::global;
use opentelemetry::trace::TracerProvider;
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter, WithExportConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use crate::run::Result;

/// The queue's own messages hold the content of jobs, and those of the S3 client hold addresses.
/// Ours say how each one ended.
const LEVELS: &str = "info,h2=off,hyper=off,tonic=off,tower=off,graphile_worker=off,object_store=off,opentelemetry=warn";
/// Without the exporter's own messages, or sending a log would create another one.
const SENT_LEVELS: &str = "info,h2=off,hyper=off,tonic=off,tower=off,graphile_worker=off,object_store=off,opentelemetry=off";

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
        let mut metrics = SdkMeterProvider::builder().with_resource(resource.clone());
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
