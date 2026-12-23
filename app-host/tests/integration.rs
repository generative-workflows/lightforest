use std::fs;
use std::path::Path;

use anyhow::Result;
use futures_lite::future::block_on;
use gpui::TestAppContext;
use lightforest_app_host::{AppHost, library};
use lightforest_runtime::{InstanceConfig, Runtime};
use tempfile::tempdir;

fn host() -> Result<AppHost> {
    let runtime = Runtime::builder()
        .library("app", library())
        .library("media", lightforest_media_luau::library())
        .build()?;
    Ok(AppHost::new(runtime))
}

#[gpui::test]
fn bundled_extensions_open_every_registration(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let host = host().unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.lightforest/extensions");
    for (directory, ids) in [
        ("01-counter", &["counter", "summary"][..]),
        ("02-controls", &["controls"][..]),
        ("03-signals", &["signals"][..]),
        ("04-timeline", &["timeline"][..]),
        ("05-video-player", &["video-player"][..]),
        ("06-webcam", &["webcam"][..]),
    ] {
        let app =
            block_on(host.start(&examples.join(directory).join("app"), InstanceConfig::new()))
                .unwrap();
        assert!(
            app.views()
                .iter()
                .map(|view| view.id.as_str())
                .eq(ids.iter().copied())
        );
        for id in ids {
            let _view =
                block_on(cx.update(|cx| app.open_view(id, Default::default(), cx))).unwrap();
        }
        cx.run_until_parked();
    }
}

#[test]
fn start_multiple_instances_from_one_host() -> Result<()> {
    block_on(async {
        let host = host()?;
        let dir = tempdir()?;
        fs::write(
            dir.path().join("init.luau"),
            "return {init = function() end}",
        )?;
        let first = host.start(dir.path(), InstanceConfig::new()).await?;
        let second = host.start(dir.path(), InstanceConfig::new()).await?;
        assert!(first.views().is_empty());
        drop(first);
        drop(second);
        Ok(())
    })
}

#[test]
fn startup_reports_errors_and_reloads_the_source() -> Result<()> {
    block_on(async {
        let host = host()?;
        let dir = tempdir()?;
        let path = dir.path().join("init.luau");
        fs::write(&path, "return {init = function() error('failed init') end}")?;
        let error = host
            .start(dir.path(), InstanceConfig::new())
            .await
            .err()
            .unwrap();
        assert!(format!("{error:#}").contains("failed init"));
        fs::write(
            &path,
            r#"
            local app = require("@app/runtime")
            local function register()
                app.registerView { id = "one", name = "View", create = function() end }
            end
            return { init = function() register() register() end }
        "#,
        )?;
        let error = host
            .start(dir.path(), InstanceConfig::new())
            .await
            .err()
            .unwrap();
        assert!(format!("{error:#}").contains("duplicate view"));
        fs::write(
            &path,
            r#"
            local app = require("@app/runtime")
            local icons = require("@app/icons")
            local function create() error("opened during registration") end
            return { init = function()
                app.registerView { id = "two", name = "Preview", description = "Video", icon = icons.tabler.play, create = create }
                app.registerView { id = "one", name = "Timeline", create = create }
            end }
        "#,
        )?;
        let replacement = host.start(dir.path(), InstanceConfig::new()).await?;
        let [preview, timeline] = replacement.views() else {
            panic!("expected two registrations")
        };
        assert_eq!(preview.id, "two");
        assert_eq!(preview.name, "Preview");
        assert_eq!(preview.description.as_deref(), Some("Video"));
        assert!(preview.icon.is_some());
        assert_eq!(timeline.id, "one");
        assert!(timeline.icon.is_none());
        Ok(())
    })
}

#[test]
fn apps_can_schedule_and_cancel_during_init() -> Result<()> {
    block_on(async {
        let dir = tempdir()?;
        fs::write(
            dir.path().join("init.luau"),
            r#"
            local time = require("@app/time")
            local start = time.now()
            return {init = function()
                assert(time.now() >= start)
                assert(not pcall(time.after, -1, error))
                assert(not pcall(time.after, 0/0, error))
                assert(not pcall(time.after, math.huge, error))
                local cancel = time.after(0.001, error)
                cancel()
                cancel()
                local stop = time.onFrame(error)
                stop()
                stop()
            end}
        "#,
        )?;
        let _app = host()?.start(dir.path(), InstanceConfig::new()).await?;
        Ok(())
    })
}

#[test]
fn apps_can_use_media_buffers_without_file_access() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("pixel.ppm");
    let ppm = "P6\n1 1\n255\nrgb";
    fs::write(&path, ppm)?;
    fs::write(
        dir.path().join("init.luau"),
        format!(
            r#"
            local image = require("@media/image")
            local video = require("@media/video")
            local audio = require("@media/audio")
            return {{init = function()
                local bytes = buffer.fromstring({ppm:?})
                assert(image.decode(bytes).width == 1)
                assert(video.reader(bytes):read())
                assert(#audio.fromBuffer(buffer.create(8), 8000, 1) == 2)
                assert(not pcall(image.decode, {path:?}))
            end}}
        "#
        ),
    )?;
    let _app = block_on(host()?.start(dir.path(), InstanceConfig::new()))?;
    Ok(())
}
