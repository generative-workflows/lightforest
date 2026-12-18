use std::path::Path;

use anyhow::Result;
use criterion::{BatchSize, BenchmarkId, Criterion, Throughput};
use futures_lite::future::block_on;
use gpui::TestAppContext;
use lightforest_luau_ui::{View, Views, library};
use lightforest_runtime::mlua::Table;
use lightforest_runtime::{InstanceConfig, Runtime};

fn main() -> Result<()> {
    let mut criterion = Criterion::default().configure_from_args();
    let runtime = Runtime::builder().library("extension", library()).build()?;
    let module =
        runtime.load_module(Path::new(env!("CARGO_MANIFEST_DIR")).join("benches/trees"))?;
    let mut app = TestAppContext::single();
    app.skip_drawing();

    let mut group = criterion.benchmark_group("build");
    for workload in ["textColumn", "buttonGrid", "mixedGrid"] {
        for size in [100_u64, 1_000, 10_000] {
            let mut instance = module.instantiate(InstanceConfig::new())?;
            let factory = instance.exports().get(workload)?;
            let view: Table = block_on(instance.call(factory, size))?;
            group.throughput(Throughput::Elements(size));
            group.bench_function(BenchmarkId::new(workload, size), |b| {
                b.iter_batched(
                    || {
                        // Drain the previous entity's tasks outside the measurement.
                        app.run_until_parked();
                        let (entity, connection) =
                            app.update(|cx| View::new(Default::default(), cx, |_| {}));
                        (entity, connection, view.clone(), Views::new())
                    },
                    |(entity, connection, view, mut views)| {
                        let result = block_on(views.attach(&mut instance, view, connection));
                        assert!(result.is_ok(), "build failed: {result:?}");
                        // Release VM-local callbacks now. Criterion drops the GPUI
                        // entity and its queued tree outside the timed routine.
                        drop(views);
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
