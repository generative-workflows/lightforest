//! Exercise the real worker through Luau and a GPUI test window.

use std::fs;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use futures_lite::future::block_on;
use gpui::{
    Context, Entity, IntoElement, ParentElement, Render, TestAppContext, VisualTestContext, Window,
    div,
};
use lightforest_runtime::{InstanceConfig, Runtime};
use tempfile::tempdir;

use crate::{AppHost, AppInstance, View, library};

const TIMEOUT: Duration = Duration::from_secs(3);

fn start(script: &str) -> (AppInstance, Receiver<String>) {
    let (send, events) = mpsc::channel();
    let library = library().native("log", move |lua| {
        let log = lua.create_table()?;
        let send = send.clone();
        log.set(
            "write",
            lua.create_function(move |_, value: String| {
                send.send(value).ok();
                Ok(())
            })?,
        )?;
        Ok(log)
    });
    let runtime = Runtime::builder().library("app", library).build().unwrap();
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("init.luau"), script).unwrap();
    let app = block_on(AppHost::new(runtime).start(dir.path(), InstanceConfig::new())).unwrap();
    (app, events)
}

#[test]
fn timers_run_without_views_and_can_cancel_other_timers() {
    let (_app, events) = start(
        r#"
        local time = require("@app/time")
        local log = require("@app/log").write
        return { init = function()
            local start = time.now()
            local cancel
            time.after(0.002, function()
                assert(time.now() - start >= 0.002)
                log("first")
                cancel()
                cancel()
                time.after(0, function() log("last") end)
            end)
            cancel = time.after(0.002, function() log("cancelled") end)
        end }
    "#,
    );
    assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), "first");
    assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), "last");
}

#[derive(Default)]
struct Host(Vec<Entity<View>>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.0.iter().cloned())
    }
}

#[gpui::test]
fn frame_subscriptions_share_timestamps_and_stop_requesting_frames(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (app, events) = start(
        r#"
        local time = require("@app/time")
        local log = require("@app/log").write
        return { init = function()
            local first, second, stamp, count = nil, nil, 0, 0
            first = time.onFrame(function(now)
                count += 1
                assert(now >= stamp and now <= time.now())
                stamp = now
                if count == 2 then
                    first()
                    first()
                    second()
                    log("stopped")
                end
            end)
            second = time.onFrame(function(now)
                assert(now == stamp)
                log("tick")
            end)
        end }
    "#,
    );
    let (_, cx) = cx.add_window_view(|_, _| Host::default());
    let _frames = cx.update(|window, cx| app.drive_frames(&window.to_async(cx)));
    for expected in ["tick", "stopped"] {
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.simulate_next_frame(cx)) > 0);
        cx.run_until_parked();
        assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), expected);
    }
    // A request already submitted to GPUI may still be outstanding.
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
    assert!(events.try_recv().is_err());
}

#[gpui::test]
fn handles_target_one_mount_and_expire_without_keeping_it_alive(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (app, events) = start(
        r#"
        local app = require("@app/runtime")
        local ui = require("@app/ui")
        local time = require("@app/time")
        local log = require("@app/log").write
        local saved, registration
        local count, tick = 0, 0
        local function create(view)
            assert(not pcall(app.registerView, {id = "late", name = "Late", create = create}))
            count += 1
            local id = count
            if id == 1 then saved = view end
            return {
                build = function()
                    local text = `{id}/{tick}`
                    log(text)
                    return ui.text(text)
                end,
                dispose = function() log(`closed {id}`) end,
            }
        end
        return { init = function()
            registration = app.registerView { id = "test", name = "Test", create = create }
            time.onFrame(function()
                tick += 1
                if tick == 1 then
                    saved:notify()
                    saved:notify()
                elseif tick == 2 then
                    registration:notify()
                else
                    saved:notify()
                    log("stale")
                end
            end)
        end }
    "#,
    );
    let (host, cx) = cx.add_window_view(|_, _| Host::default());
    let _frames = cx.update(|window, cx| app.drive_frames(&window.to_async(cx)));
    let open = |cx: &mut VisualTestContext| {
        let view =
            block_on(cx.update(|_, cx| app.open_view("test", Default::default(), cx))).unwrap();
        host.update(cx, |host, cx| {
            host.0.push(view);
            cx.notify();
        });
    };
    let next = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    };
    let read = || events.recv_timeout(TIMEOUT).unwrap();
    open(cx);
    open(cx);
    assert_eq!([read(), read()], ["1/0", "2/0"]);
    next(cx);
    assert_eq!(read(), "1/1");
    next(cx);
    let mut both = [read(), read()];
    both.sort();
    assert_eq!(both, ["1/2", "2/2"]);
    host.update(cx, |host, cx| {
        host.0.remove(0);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(read(), "closed 1");
    open(cx);
    assert_eq!(read(), "3/2");
    next(cx);
    assert_eq!(read(), "stale");
    next(cx);
    assert_eq!(read(), "stale");
}

#[gpui::test]
fn a_failed_first_build_disposes_the_view_and_leaves_the_app_running(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (app, events) = start(
        r#"
        local app = require("@app/runtime")
        local ui = require("@app/ui")
        local log = require("@app/log").write
        local failed = false
        local function create(view)
            if failed then return {build = function() return ui.text("ready") end} end
            return {
                build = function() error("cannot build") end,
                dispose = function()
                    failed = true
                    view:notify()
                    log("disposed")
                end,
            }
        end
        return {init = function()
            app.registerView {id = "test", name = "Test", create = create}
        end}
    "#,
    );
    let open = |cx: &mut TestAppContext| {
        block_on(cx.update(|cx| app.open_view("test", Default::default(), cx)))
    };
    let error = open(cx).err().unwrap();
    assert!(format!("{error:#}").contains("cannot build"));
    assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), "disposed");
    let _view = open(cx).unwrap();
    cx.run_until_parked();
    assert!(events.try_recv().is_err());
}
