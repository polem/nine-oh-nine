use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};

const PACKAGE: &str = "tr909_plugin";
const NAME: &str = "TR-909";

/// `cargo xtask bundle [--install]` builds the CLAP and VST3 bundles, then the AUv2 component around the
/// CLAP. Other commands go to nih-plug's xtask.
fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("bundle") {
        return nih_plug_xtask::main_with_args("cargo xtask", args);
    }
    // nih-plug's xtask takes the outermost Cargo.toml as the workspace root, the main checkout's in a git worktree.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().context("workspace root")?;
    std::env::set_current_dir(root)?;
    let release = ["--release".to_string()];
    nih_plug_xtask::build(&[PACKAGE.into()], &release)?;
    nih_plug_xtask::bundle(&root.join("target"), PACKAGE, &release, false)?;
    let bundled = root.join("target/bundled");
    build_component(root, &bundled)?;
    if args.iter().any(|arg| arg == "--install") {
        install(&bundled)?;
    }
    Ok(())
}

fn build_component(root: &Path, bundled: &Path) -> Result<()> {
    let deps = match std::env::var("PLUGIN_DEPS") {
        Ok(deps) => deps,
        Err(_) => format!(
            "{}/.tr909/plugin-deps",
            std::env::var("HOME").context("HOME is not set")?
        ),
    };
    let build = root.join("target/au");
    let clap = bundled.join(format!("{NAME}.clap"));
    run(Command::new("cmake")
        .args(["-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release", "-S", "plugin/au", "-B"])
        .arg(&build)
        .arg(format!("-DPLUGIN_DEPS={deps}"))
        .arg(format!("-DCLAP_BUNDLE={}", clap.display())))?;
    run(Command::new("cmake").arg("--build").arg(&build))?;
    let component = bundled.join(format!("{NAME}.component"));
    copy_bundle(&build.join(format!("{NAME}.component")), &component)?;
    // The wrapper writes its Info.plist and embeds the CLAP only when it relinks, and reconfiguring puts
    // CMake's plist back, so both are copied on every build.
    copy_bundle(&clap, &component.join(format!("Contents/PlugIns/{NAME}.clap")))?;
    std::fs::copy(build.join("tr909_auv2-build-helper-output/auv2_Info.plist"), component.join("Contents/Info.plist"))?;
    run(Command::new("codesign").args(["--force", "--deep", "-s", "-"]).arg(&component))
}

fn install(bundled: &Path) -> Result<()> {
    let plug_ins = Path::new(&std::env::var("HOME")?).join("Library/Audio/Plug-Ins");
    for (extension, folder) in [("clap", "CLAP"), ("vst3", "VST3"), ("component", "Components")] {
        let name = format!("{NAME}.{extension}");
        copy_bundle(&bundled.join(&name), &plug_ins.join(folder).join(&name))?;
    }
    // The AU registry caches components until its daemon restarts; it is not running when nothing used AUs.
    let _ = Command::new("killall").args(["-9", "AudioComponentRegistrar"]).status();
    Ok(())
}

fn copy_bundle(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    run(Command::new("ditto").arg(from).arg(to))
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status().with_context(|| format!("{command:?}"))?;
    ensure!(status.success(), "{command:?} failed: {status}");
    Ok(())
}
