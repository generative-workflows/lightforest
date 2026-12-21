use std::path::Path;

use anyhow::Result;
use criterion::{BatchSize, BenchmarkId, Criterion, Throughput};
use futures_lite::future::block_on;
use gpui::TestAppContext;
use lightforest_luau_ui::{Event, Instance, View, library};
use lightforest_runtime::mlua::Table;
use lightforest_runtime::{InstanceConfig, Runtime};
use tokio::sync::mpsc;

fn main() -> Result<()> {
    let mut criterion = Criterion::default().configure_from_args();
    let runtime = Runtime::builder().library("app", library()).build()?;
    let module =
        runtime.load_module(Path::new(env!("CARGO_MANIFEST_DIR")).join("benches/trees"))?;
    let mut app = TestAppContext::single();
    app.skip_drawing();

    let mut group = criterion.benchmark_group("build");
    for workload in ["textColumn", "buttonGrid", "mixedGrid"] {
        for size in [100_u64, 1_000, 10_000] {
            let mut instance = Instance::new(module.instantiate(InstanceConfig::new())?);
            let factory = instance.exports().get(workload)?;
            let view: Table = block_on(instance.call(factory, size))?;
            let (tx, mut rx) = mpsc::unbounded_channel();
            let mut previous = None;
            group.throughput(Throughput::Elements(size));
            group.bench_function(BenchmarkId::new(workload, size), |b| {
                b.iter_batched(
                    || {
                        // GPUI releases the previous entity outside the timed routine.
                        app.run_until_parked();
                        let sender = tx.clone();
                        let (entity, connection) = app.update(|cx| {
                            View::new(Default::default(), cx, move |event| {
                                let _ = sender.send(event);
                            })
                        });
                        let closed = rx.try_recv().ok();
                        assert_eq!(closed.as_ref().and_then(Event::closed_view), previous);
                        previous = Some(connection.id());
                        (entity, connection, view.clone(), closed)
                    },
                    |(entity, connection, view, closed)| {
                        // Retire the previous view without shutting down the VM.
                        if let Some(event) = closed {
                            let result = block_on(instance.dispatch(event));
                            assert!(result.is_ok(), "closing view failed: {result:?}");
                        }
                        let result = block_on(instance.attach(view, connection));
                        assert!(result.is_ok(), "building view failed: {result:?}");
                        entity
                    },
                    BatchSize::PerIteration,
                );
            });
        }
    }
    group.finish();
    app.quit();
    criterion.final_summary();
    Ok(())
}
