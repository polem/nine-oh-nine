use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, ensure};

const PACKAGE: &str = "tr909_plugin";
const NAME: &str = "nine-oh-nine";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Set in `.cargo/config.toml`.
const MINIMUM_MACOS: &str = env!("MACOSX_DEPLOYMENT_TARGET");
/// Each plugin bundle's extension and its folder in `~/Library/Audio/Plug-Ins`.
const PLUGINS: [(&str, &str); 3] = [("clap", "CLAP"), ("vst3", "VST3"), ("component", "Components")];

/// `cargo xtask bundle [--install]` builds the CLAP and VST3 bundles, then the AUv2 component around the
/// CLAP. `cargo xtask package` adds the app and the licences, and zips them all for a release; it needs
/// `cargo-bundle-licenses`. Other commands go to nih-plug's xtask.
fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str);
    if !matches!(command, Some("bundle" | "package")) {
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
    if command == Some("package") {
        package(root, &bundled)?;
    }
    Ok(())
}

fn package(root: &Path, bundled: &Path) -> Result<()> {
    let folder = root.join("target/package").join(NAME);
    if folder.exists() {
        std::fs::remove_dir_all(&folder)?;
    }
    build_app(root, &folder.join(format!("{NAME}.app")))?;
    for (extension, _) in PLUGINS {
        let name = format!("{NAME}.{extension}");
        copy_bundle(&bundled.join(&name), &folder.join(&name))?;
    }
    let licenses = folder.join("Licenses");
    std::fs::create_dir_all(&licenses)?;
    for (file, name) in [
        ("LICENSE", "nine-oh-nine (MIT).txt"),
        ("plugin/LICENSE-GPL-3.0", "Plugins (GPL-3.0).txt"),
        ("panel/assets/fonts/DSEG-LICENSE.txt", "DSEG font (OFL-1.1).txt"),
        ("panel/assets/fonts/Orbitron-OFL.txt", "Orbitron font (OFL-1.1).txt"),
    ] {
        std::fs::copy(root.join(file), licenses.join(name))?;
    }
    let deps = plugin_deps()?;
    for (file, name) in [("clap-wrapper/LICENSE", "clap-wrapper"), ("clap/LICENSE", "CLAP"), ("AudioUnitSDK/LICENSE.txt", "AudioUnitSDK")] {
        std::fs::copy(Path::new(&deps).join(file), licenses.join(format!("{name}.txt")))?;
    }
    for package in ["app", "plugin"] {
        run(Command::new("cargo")
            .current_dir(root.join(package))
            .args(["bundle-licenses", "--format", "yaml", "--output"])
            .arg(licenses.join(format!("Rust libraries ({package}).yml"))))?;
    }
    let zip = root.join(format!("target/{NAME}-{VERSION}-macos-arm64.zip"));
    run(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&folder).arg(zip))
}

fn build_app(root: &Path, app: &Path) -> Result<()> {
    run(Command::new("cargo").args(["build", "--release", "--package", "tr909_app", "--bin", "tr909"]))?;
    let contents = app.join("Contents");
    std::fs::create_dir_all(contents.join("MacOS"))?;
    std::fs::copy(root.join("target/release/tr909"), contents.join("MacOS").join(NAME))?;
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>{NAME}</string>
    <key>CFBundleIdentifier</key><string>org.tr909-emulation.app</string>
    <key>CFBundleName</key><string>{NAME}</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>{VERSION}</string>
    <key>CFBundleVersion</key><string>{VERSION}</string>
    <key>LSMinimumSystemVersion</key><string>{MINIMUM_MACOS}</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#
    );
    std::fs::write(contents.join("Info.plist"), plist)?;
    run(Command::new("codesign").args(["--force", "-s", "-"]).arg(app))
}

fn plugin_deps() -> Result<String> {
    match std::env::var("PLUGIN_DEPS") {
        Ok(deps) => Ok(deps),
        Err(_) => Ok(format!("{}/.tr909/plugin-deps", std::env::var("HOME").context("HOME is not set")?)),
    }
}

fn build_component(root: &Path, bundled: &Path) -> Result<()> {
    let deps = plugin_deps()?;
    let build = root.join("target/au");
    let clap = bundled.join(format!("{NAME}.clap"));
    run(Command::new("cmake")
        .args(["-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release", "-S", "plugin/au", "-B"])
        .arg(&build)
        .arg(format!("-DCMAKE_OSX_DEPLOYMENT_TARGET={MINIMUM_MACOS}"))
        .arg(format!("-DTR909_VERSION={VERSION}"))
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
    for (extension, folder) in PLUGINS {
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
