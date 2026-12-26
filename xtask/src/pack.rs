//! Builds the release files of one architecture.

use crate::Result;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Names that installed copies rely on to find and start their updates; see docs/releasing.md.
const PACK_ID: &str = "Salt.er";
const MAIN_EXE: &str = "Salter.App.exe";

/// The marker of a portable copy, which doubles as its instructions.
const PORTABLE_NOTE: &str = "\
This file makes Salt.er portable: it keeps its settings, logs, API key and downloaded\r
wallpapers in the \"data\" folder next to the program and writes nothing to your Windows\r
profile. Keep this file together with Salter.App.exe.\r
\r
To update, replace Salter.App.exe with the one from a newer portable ZIP and keep \"data\".\r
";

/// Builds the app and packs it as an installer, update packages and a portable ZIP, with checksums.
pub fn run(version: &str, arch: &str) -> Result {
    let numbers = version.split(['-', '+']).next().unwrap_or_default();
    let valid = numbers.split('.').count() == 3 && numbers.split('.').all(|n| n.parse::<u16>().is_ok());
    if !valid || numbers == "0.0.0" {
        return Err(format!("{version} is not a version such as 2.0.0 (the installer needs at least 0.0.1)").into());
    }
    let target = match arch {
        "x64" => "x86_64-pc-windows-msvc",
        "arm64" => "aarch64-pc-windows-msvc",
        _ => return Err(format!("unknown architecture {arch}; use x64 or arm64").into()),
    };
    let runtime = format!("win-{arch}");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("no workspace folder")?;
    let publish = empty(root.join("artifacts/publish").join(arch))?;
    let output = empty(root.join("artifacts/releases").join(arch))?;

    println!("Building Salt.er {version} for {runtime}");
    let mut build = Command::new("cargo");
    build.args(["build", "--release", "--locked", "--package", "salter-app", "--target", target]);
    check(build.env("SALTER_VERSION", version).current_dir(root))?;
    fs::copy(root.join("target").join(target).join("release/salter-app.exe"), publish.join(MAIN_EXE))?;
    fs::copy(root.join("LICENSE"), publish.join("LICENSE.txt"))?;

    println!("Creating the portable ZIP");
    portable(&publish, &output.join(format!("Salt.er-{version}-{runtime}-portable.zip")))?;

    println!("Packing with Velopack");
    let icon = root.join("crates/salter-app/assets/AppIcon.ico");
    let mut vpk = Command::new(velopack(root)?);
    vpk.arg("pack");
    for (option, value) in [
        ("--packId", PACK_ID.as_ref()),
        ("--packTitle", PACK_ID.as_ref()),
        ("--packAuthors", "tampleer981".as_ref()),
        ("--packVersion", version.as_ref()),
        ("--packDir", publish.as_os_str()),
        ("--mainExe", MAIN_EXE.as_ref()),
        ("--icon", icon.as_os_str()),
        ("--runtime", runtime.as_ref()),
        ("--channel", runtime.as_ref()),
        ("--outputDir", output.as_os_str()),
    ] {
        vpk.arg(option).arg(value);
    }
    check(vpk.arg("--noPortable"))?;

    checksums(&output)?;
    println!("Release files in {}:", output.display());
    for file in files(&output)? {
        println!("  {:>10}  {}", fs::metadata(&file)?.len(), name(&file));
    }
    Ok(())
}

fn check(command: &mut Command) -> Result {
    let status = command.status().map_err(|e| format!("{command:?} could not be started: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{command:?} failed: {status}").into()) }
}

fn empty(folder: PathBuf) -> Result<PathBuf> {
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Installs the Velopack command line at the version of the library the app uses, and returns its path.
fn velopack(root: &Path) -> Result<PathBuf> {
    let manifest = fs::read_to_string(root.join("Cargo.toml"))?;
    let line = manifest.lines().find(|l| l.starts_with("velopack =")).ok_or("Cargo.toml has no velopack version")?;
    let version = line.split("\"=").nth(1).and_then(|v| v.split('"').next()).ok_or("velopack is not pinned")?;
    let folder = root.join("artifacts/tools").join(format!("vpk-{version}"));
    let tool = folder.join("vpk.exe");
    if !tool.exists() {
        let install = ["tool", "install", "vpk", "--version", version, "--tool-path"];
        check(Command::new("dotnet").args(install).arg(&folder))?;
    }
    Ok(tool)
}

fn portable(publish: &Path, target: &Path) -> Result {
    let mut zip = zip::ZipWriter::new(File::create(target)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for file in files(publish)? {
        zip.start_file(name(&file), options)?;
        zip.write_all(&fs::read(&file)?)?;
    }
    zip.start_file("portable.txt", options)?;
    zip.write_all(PORTABLE_NOTE.as_bytes())?;
    zip.finish()?;
    Ok(())
}

/// Writes SHA256SUMS.txt in the format of `sha256sum`.
fn checksums(folder: &Path) -> Result {
    let mut sums = String::new();
    for file in files(folder)? {
        let digest = Sha256::digest(fs::read(&file)?);
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        sums.push_str(&format!("{hex}  {}\n", name(&file)));
    }
    Ok(fs::write(folder.join("SHA256SUMS.txt"), sums)?)
}

fn files(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)?.map(|e| e.map(|e| e.path())).collect::<std::io::Result<_>>()?;
    files.retain(|f| f.is_file());
    files.sort();
    Ok(files)
}

fn name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_versions_and_architectures_are_refused() {
        for (version, arch) in [("1.2", "x64"), ("v1.2.3", "x64"), ("0.0.0", "x64"), ("1.2.3", "x86")] {
            assert!(run(version, arch).is_err());
        }
    }
}
