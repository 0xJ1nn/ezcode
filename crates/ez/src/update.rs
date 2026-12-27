//! `ez update`: puts the newest release in the place of the running program.
//!
//! A release has the tag `v0.2.0` and one file per system, such as `ez-macos-aarch64.tar.gz`,
//! `ez-linux-x86_64.tar.gz` or `ez-windows-x86_64.tar.gz`, with the program at its top level.

use std::env::consts::{ARCH, OS};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, bail, ensure};
use ez_tools::NO_CLIENT;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const NEWEST: &str = "https://api.github.com/repos/0xJ1nn/ezcode/releases/latest";

/// The tools that print the SHA-256 digest of a file: the first is on macOS, the second on Linux.
#[cfg(not(windows))]
const DIGEST_TOOLS: [(&str, &[&str]); 2] = [("shasum", &["-a", "256"]), ("sha256sum", &[])];

/// A release as GitHub describes it.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:` and the digest.
    digest: Option<String>,
}

/// Updates the running program and says what it did.
pub(crate) async fn update() -> anyhow::Result<String> {
    // The file itself and not a link to it, so that the link stays.
    let program = std::env::current_exe()?.canonicalize()?;
    update_from(NEWEST, env!("CARGO_PKG_VERSION"), &program).await
}

async fn update_from(newest: &str, version: &str, program: &Path) -> anyhow::Result<String> {
    if let Some(advice) = managed(program) {
        return Ok(advice);
    }
    let client = Client::builder()
        .user_agent(format!("ez/{version}"))
        .build()
        .context(NO_CLIENT)?;
    let reply = client.get(newest).send().await.context("cannot reach GitHub")?;
    if reply.status() == StatusCode::NOT_FOUND {
        return Ok(format!("ez {version}. There is no release yet."));
    }
    let release = reply.error_for_status()?.bytes().await?;
    let release: Release = serde_json::from_slice(&release).context("GitHub sent an unknown answer")?;
    let next = release.tag_name.trim_start_matches('v');
    if numbers(next)? <= numbers(version)? {
        return Ok(format!("ez {version} is up to date."));
    }
    let wanted = format!("ez-{OS}-{ARCH}.tar.gz");
    let Some(asset) = release.assets.iter().find(|asset| asset.name == wanted) else {
        bail!("ez {next} has no file for this system ({wanted})");
    };
    let dir = program.parent().context("the program is in no folder")?;
    // In the same folder, since only a move inside one disk is a single step.
    let work = dir.join(format!(".ez-update-{}", std::process::id()));
    fs::create_dir(&work)
        .await
        .with_context(|| format!("cannot write to {}", dir.display()))?;
    let installed = install(&client, asset, next, &work, program).await;
    let _ = fs::remove_dir_all(&work).await;
    installed?;
    Ok(format!("Updated ez {version} to {next}."))
}

/// What to do instead when a package manager put the program there. It would not know about the new file.
fn managed(program: &Path) -> Option<String> {
    let parts: Vec<&str> = program.iter().filter_map(|part| part.to_str()).collect();
    if let Some(at) = parts.iter().position(|part| *part == "Cellar") {
        let formula = parts.get(at + 1)?;
        return Some(format!(
            "Homebrew installed ez. To update it, run: brew upgrade {formula}"
        ));
    }
    if parts.contains(&"node_modules") {
        // npm keeps programs of a project and of the whole system in the same kind of folder.
        return Some(
            "npm installed ez. To update it, run: npm install -g ezcode-cli@latest\nIf ez belongs to a project, run it there without -g."
                .to_owned(),
        );
    }
    let system = program.starts_with("/usr/bin");
    system.then(|| "The package manager of your system installed ez. Use it to update ez.".to_owned())
}

/// The three numbers of a version, to compare.
fn numbers(version: &str) -> anyhow::Result<[u64; 3]> {
    let parts: Result<Vec<u64>, _> = version.split('.').map(str::parse).collect();
    let numbers = parts.ok().and_then(|parts| parts.try_into().ok());
    numbers.with_context(|| format!("`{version}` is not a version ez knows how to compare"))
}

async fn install(client: &Client, asset: &Asset, version: &str, work: &Path, program: &Path) -> anyhow::Result<()> {
    let archive = work.join(&asset.name);
    download(client, &asset.browser_download_url, &archive)
        .await
        .context("the download failed")?;
    let wanted = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"));
    let wanted = wanted.context("the release has no SHA-256 digest, so the file cannot be checked")?;
    ensure!(
        digest_of(&archive).await? == wanted,
        "the file does not match its SHA-256 digest and was deleted"
    );
    let program_name = if cfg!(windows) { "ez.exe" } else { "ez" };
    let mut tar = Command::new("tar");
    tar.arg("-xzf")
        .arg(plain(&archive))
        .arg("-C")
        .arg(plain(work))
        .arg(program_name);
    output(&mut tar).await.context("cannot unpack the file")?;
    let new = work.join(program_name);
    let said = output(Command::new(plain(&new)).arg("--version"))
        .await
        .context("the new ez does not start on this system")?;
    ensure!(
        said.trim() == format!("ez {version}"),
        "the file is not ez {version}, it says `{}`",
        said.trim()
    );
    replace_program(&new, program).await
}

/// Puts the new program in place. Windows keeps a running program locked, so the old one is renamed first.
async fn replace_program(new: &Path, program: &Path) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        let parent = program.parent().context("the program is in no folder")?;
        remove_replaced(parent).await;
        let old = parent.join(format!("{REPLACED}{}", std::process::id()));
        fs::rename(program, &old)
            .await
            .with_context(|| format!("cannot move the old program from {}", program.display()))?;
        if let Err(error) = fs::rename(new, program).await {
            let _ = fs::rename(&old, program).await;
            return Err(error).with_context(|| format!("cannot replace {}", program.display()));
        }
        let _ = fs::remove_file(&old).await;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        fs::rename(new, program)
            .await
            .with_context(|| format!("cannot replace {}", program.display()))
    }
}

/// What the name of a replaced program starts with.
#[cfg(windows)]
const REPLACED: &str = ".ez-old-";

/// Removes the programs that earlier updates replaced. The running one cannot remove itself, and one that
/// still runs in another window stays until the next update.
#[cfg(windows)]
async fn remove_replaced(folder: &Path) {
    let Ok(mut files) = fs::read_dir(folder).await else {
        return;
    };
    while let Ok(Some(file)) = files.next_entry().await {
        if file.file_name().to_string_lossy().starts_with(REPLACED) {
            let _ = fs::remove_file(file.path()).await;
        }
    }
}

/// A path without the verbatim prefix Windows adds, for programs that do not understand it.
#[cfg(windows)]
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path.to_path_buf(),
    }
}

#[cfg(not(windows))]
fn plain(path: &Path) -> PathBuf {
    path.to_path_buf()
}

async fn download(client: &Client, address: &str, to: &PathBuf) -> anyhow::Result<()> {
    let mut reply = client.get(address).send().await?.error_for_status()?;
    let mut file = fs::File::create(to).await?;
    while let Some(part) = reply.chunk().await? {
        file.write_all(&part).await?;
    }
    file.flush().await?;
    Ok(())
}

#[cfg(not(windows))]
async fn digest_of(file: &Path) -> anyhow::Result<String> {
    for (tool, args) in DIGEST_TOOLS {
        if let Ok(said) = output(Command::new(tool).args(args).arg(file)).await
            && let Some(digest) = said.split_whitespace().next()
        {
            return Ok(digest.to_ascii_lowercase());
        }
    }
    bail!("cannot check the file: neither shasum nor sha256sum works")
}

#[cfg(windows)]
async fn digest_of(file: &Path) -> anyhow::Result<String> {
    let said = output(
        Command::new("certutil")
            .args(["-hashfile"])
            .arg(plain(file))
            .arg("SHA256"),
    )
    .await
    .context("cannot check the file: certutil did not run")?;
    let digest = said
        .lines()
        .map(|line| line.trim().replace(' ', ""))
        .find(|line| line.len() == 64 && line.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .context("cannot check the file: certutil gave no SHA-256 digest")?;
    Ok(digest.to_ascii_lowercase())
}

/// What a program prints, if it succeeds.
async fn output(command: &mut Command) -> anyhow::Result<String> {
    let done = command.stdin(Stdio::null()).output().await?;
    ensure!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr).trim()
    );
    Ok(String::from_utf8(done.stdout)?)
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use serde_json::json;

    use super::{ARCH, OS, digest_of, managed, numbers, update_from};

    /// A folder with an installed ez, and a server with the files of one release.
    struct Fake {
        dir: PathBuf,
        address: String,
    }

    impl Fake {
        /// `says` is what the program in the release prints as its version.
        async fn new(name: &str, says: &str, digest: Option<&str>) -> anyhow::Result<Self> {
            let dir = std::env::temp_dir().join(format!("ez-update-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("bin"))?;
            std::fs::write(dir.join("bin/ez"), "old")?;
            std::fs::write(dir.join("ez"), format!("#!/bin/sh\necho '{says}'\n"))?;
            Command::new("chmod").arg("755").arg(dir.join("ez")).status()?;
            let archive = dir.join("file.tar.gz");
            let mut tar = Command::new("tar");
            tar.arg("-czf").arg(&archive).arg("-C").arg(&dir).arg("ez").status()?;
            let right = format!("sha256:{}", digest_of(&archive).await?);
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let address = format!("http://{}", listener.local_addr()?);
            let release = json!({ "tag_name": "v0.2.0", "assets": [{
                "name": format!("ez-{OS}-{ARCH}.tar.gz"),
                "browser_download_url": format!("{address}/file"),
                "digest": digest.map(|digest| if digest == "right" { right.as_str() } else { digest }),
            }] });
            let file = std::fs::read(archive)?;
            std::thread::spawn(move || serve(&listener, release.to_string().as_bytes(), &file));
            Ok(Self { dir, address })
        }

        async fn update(&self, page: &str, version: &str) -> Result<String, String> {
            let done = update_from(&format!("{}{page}", self.address), version, &self.program()).await;
            done.map_err(|error| format!("{error:#}"))
        }

        fn program(&self) -> PathBuf {
            self.dir.join("bin/ez")
        }

        /// Whether the old program is still there, and nothing beside it.
        fn untouched(&self) -> bool {
            let files = std::fs::read_dir(self.dir.join("bin")).map(Iterator::count);
            files.is_ok_and(|count| count == 1) && std::fs::read(self.program()).is_ok_and(|bytes| bytes == b"old")
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn serve(listener: &TcpListener, release: &[u8], file: &[u8]) {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let asked = lines.next().unwrap_or_default();
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let (status, body) = match asked.split(' ').nth(1) {
                Some("/newest") => ("200 OK", release),
                Some("/file") => ("200 OK", file),
                _ => ("404 Not Found", &b""[..]),
            };
            let length = body.len();
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(body);
        }
    }

    #[tokio::test]
    async fn a_newer_release_takes_the_place_of_the_program() -> anyhow::Result<()> {
        let fake = Fake::new("newer", "ez 0.2.0", Some("right")).await?;
        let said = fake.update("/newest", "0.1.0").await;
        assert_eq!(said, Ok("Updated ez 0.1.0 to 0.2.0.".to_owned()));
        let version = Command::new(fake.program()).output()?;
        assert_eq!(version.stdout, b"ez 0.2.0\n");
        assert_eq!(std::fs::read_dir(fake.dir.join("bin"))?.count(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn without_a_newer_release_nothing_changes() -> anyhow::Result<()> {
        let fake = Fake::new("same", "ez 0.2.0", Some("right")).await?;
        let up_to_date = |version: &str| Ok(format!("ez {version} is up to date."));
        assert_eq!(fake.update("/newest", "0.2.0").await, up_to_date("0.2.0"));
        assert_eq!(fake.update("/newest", "0.10.0").await, up_to_date("0.10.0"));
        let none = fake.update("/nothing", "0.1.0").await;
        assert_eq!(none, Ok("ez 0.1.0. There is no release yet.".to_owned()));
        assert!(fake.untouched());
        Ok(())
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_trusted_is_not_installed() -> anyhow::Result<()> {
        let cases = [
            ("wrong", "ez 0.2.0", Some("sha256:00"), "does not match its SHA-256"),
            ("missing", "ez 0.2.0", None, "has no SHA-256"),
            ("other", "ez 0.3.0", Some("right"), "is not ez 0.2.0"),
        ];
        for (name, says, digest, reason) in cases {
            let fake = Fake::new(name, says, digest).await?;
            let refused = fake.update("/newest", "0.1.0").await;
            assert!(refused.is_err_and(|error| error.contains(reason)), "{name}");
            assert!(fake.untouched(), "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_package_manager_updates_what_it_installed() {
        let advice = |path: &str| managed(Path::new(path)).unwrap_or_default();
        assert!(advice("/opt/homebrew/Cellar/ez-formula/0.1.0/bin/ez").ends_with("brew upgrade ez-formula"));
        let npm = advice("/usr/local/lib/node_modules/ezcode-cli/node_modules/ezcode-cli-linux-x64/bin/ez");
        assert!(npm.contains("npm install -g ezcode-cli@latest\n"));
        assert!(npm.contains("belongs to a project"));
        assert!(advice("/usr/bin/ez").contains("package manager of your system"));
        assert_eq!(advice("/usr/local/bin/ez"), "");
        assert_eq!(advice("/opt/ez/bin/ez"), "");
    }

    #[test]
    fn versions_are_compared_as_numbers() -> anyhow::Result<()> {
        assert!(numbers("0.10.0")? > numbers("0.9.12")?);
        assert!(numbers("0.2").is_err() && numbers("0.2.0-beta").is_err());
        Ok(())
    }
}

#[cfg(all(test, windows))]
#[path = "update_windows_tests.rs"]
mod windows_tests;
