use std::fs;

use anyhow::Result;
use futures_lite::future::block_on;
use lightforest_app_host::AppHost;
use tempfile::tempdir;

#[test]
fn start_multiple_instances_from_one_host() -> Result<()> {
    block_on(async {
        let host = AppHost::new()?;
        let dir = tempdir()?;
        fs::write(
            dir.path().join("init.luau"),
            "return {init = function() end, createView = function() end}",
        )?;
        let first = host.start(dir.path()).await?;
        let second = host.start(dir.path()).await?;
        drop(first);
        drop(second);
        Ok(())
    })
}

#[test]
fn startup_reports_errors_and_reloads_the_source() -> Result<()> {
    block_on(async {
        let host = AppHost::new()?;
        let dir = tempdir()?;
        let path = dir.path().join("init.luau");
        fs::write(&path, "return {init = function() error('failed init') end}")?;
        let error = host.start(dir.path()).await.err().unwrap();
        assert!(format!("{error:#}").contains("failed init"));
        fs::write(&path, "return {init = function() end}")?;
        let error = host.start(dir.path()).await.err().unwrap();
        assert!(error.to_string().contains("createView"));
        fs::write(
            &path,
            r#"
            local ui = require("@app/ui")
            local icons = require("@app/icons")
            return {
                init = function() assert(type(ui.button) == "function" and type(icons) == "table") end,
                createView = function() end,
            }
        "#,
        )?;
        let _replacement = host.start(dir.path()).await?;
        Ok(())
    })
}
