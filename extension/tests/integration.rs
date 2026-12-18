use std::fs;
use std::path::Path;

use anyhow::Result;
use futures_lite::future::block_on;
use lightforest_extension::ExtensionHost;
use tempfile::tempdir;

#[test]
fn start_multiple_instances_from_one_host() -> Result<()> {
    block_on(async {
        let host = ExtensionHost::new()?;
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/01-counter");
        let first = host.start(&path).await?;
        let second = host.start(&path).await?;
        drop(first);
        drop(second);
        Ok(())
    })
}

#[test]
fn startup_reports_errors_and_reloads_the_source() -> Result<()> {
    block_on(async {
        let host = ExtensionHost::new()?;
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
            local app = require("@extension/app")
            return {
                init = function() assert(type(app) == "table") end,
                createView = function() end,
            }
        "#,
        )?;
        let _replacement = host.start(dir.path()).await?;
        Ok(())
    })
}
