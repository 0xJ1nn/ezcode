//! `ez skills`, with a repository on this computer.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

type Fallible<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Fallible<Self> {
        let path = std::env::temp_dir().join(format!("ez-cli-skills-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("work"))?;
        let place = Self(path.canonicalize()?);
        std::fs::create_dir(place.repo())?;
        place.git(&["init", "--quiet", "--template=", "-b", "main"])?;
        Ok(place)
    }

    fn repo(&self) -> PathBuf {
        self.0.join("repo")
    }

    fn installed(&self, file: &str) -> PathBuf {
        self.0.join("config/ezcode/skills").join(file)
    }

    fn git(&self, arguments: &[&str]) -> Fallible {
        let done = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(arguments)
            .current_dir(self.repo())
            .output()?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).into_owned().into());
        }
        Ok(())
    }

    /// Writes files into the repository and commits them.
    fn commit(&self, files: &[(&str, &str)]) -> Fallible {
        for (file, text) in files {
            write(&self.repo().join(file), text)?;
        }
        self.git(&["add", "--all"])?;
        self.git(&["commit", "--quiet", "-m", "x"])
    }

    fn ez(&self, arguments: &[&str]) -> Fallible<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_ez"))
            .arg("skills")
            .args(arguments)
            .current_dir(self.0.join("work"))
            .env("HOME", &self.0)
            .env("USERPROFILE", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("APPDATA", self.0.join("config"))
            .stdin(Stdio::null())
            .output()?)
    }

    fn says(&self, arguments: &[&str]) -> Fallible<String> {
        let done = self.ez(arguments)?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).into_owned().into());
        }
        Ok(String::from_utf8(done.stdout)?)
    }

    fn refuses(&self, arguments: &[&str]) -> Fallible<String> {
        let done = self.ez(arguments)?;
        if done.status.success() {
            return Err(String::from_utf8_lossy(&done.stdout).into_owned().into());
        }
        Ok(String::from_utf8(done.stderr)?)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(file: &Path, text: &str) -> Fallible {
    std::fs::create_dir_all(file.parent().ok_or("no folder")?)?;
    Ok(std::fs::write(file, text)?)
}

const TIDY: &str = "---\nname: tidy\ndescription: Tidy up.\n---\nTidy.\n";
const SHIP: &str = "---\nname: ship\ndescription: Ship it.\n---\nShip.\n";

#[test]
fn a_skill_is_shown_installed_updated_and_removed() -> Fallible {
    let place = Place::new("whole")?;
    place.commit(&[
        ("skills/tidy/SKILL.md", TIDY),
        ("skills/tidy/scripts/run.sh", "echo 1\n"),
        (".claude/skills/ship/SKILL.md", SHIP),
    ])?;
    let several = place.says(&["add", "../repo"])?;
    assert!(several.contains("ship") && several.contains("Tidy up."), "{several}");
    assert!(!place.installed("").exists());

    let unasked = place.ez(&["add", "../repo", "tidy"])?;
    let shown = String::from_utf8(unasked.stdout)?;
    assert!(shown.contains("scripts/run.sh") && !shown.contains("ship"), "{shown}");
    assert!(!unasked.status.success() && !place.installed("").exists());

    place.says(&["add", "../repo", "tidy", "--yes"])?;
    assert_eq!(
        std::fs::read_to_string(place.installed("tidy/scripts/run.sh"))?,
        "echo 1\n"
    );
    assert!(place.says(&["update"])?.contains("tidy is up to date."));

    place.commit(&[("skills/tidy/scripts/run.sh", "echo 2\n")])?;
    let offered = place.ez(&["update"])?;
    let difference = String::from_utf8(offered.stdout)?;
    assert!(difference.contains("-echo 1\n+echo 2\n"), "{difference}");
    assert!(!difference.contains("You changed"), "{difference}");
    assert_eq!(
        std::fs::read_to_string(place.installed("tidy/scripts/run.sh"))?,
        "echo 1\n"
    );

    write(&place.installed("tidy/notes.md"), "mine\n")?;
    assert!(place.says(&[])?.contains("changed by you since"));
    let replaced = place.says(&["update", "tidy", "-y"])?;
    assert!(replaced.contains("The update replaces your change."), "{replaced}");
    assert!(!place.installed("tidy/notes.md").exists());
    assert_eq!(
        std::fs::read_to_string(place.installed("tidy/scripts/run.sh"))?,
        "echo 2\n"
    );
    assert!(!place.says(&[])?.contains("changed by you since"));

    place.says(&["remove", "tidy", "-y"])?;
    assert!(!place.installed("tidy").exists());
    assert!(
        place
            .refuses(&["remove", "tidy", "-y"])?
            .contains("no skill tidy was installed")
    );
    Ok(())
}

#[test]
fn a_tag_stays_where_it_is() -> Fallible {
    let place = Place::new("tag")?;
    place.commit(&[("SKILL.md", TIDY)])?;
    place.git(&["tag", "v1"])?;
    place.commit(&[("SKILL.md", &TIDY.replace("Tidy.", "Changed."))])?;
    place.says(&["add", "../repo#v1", "-y"])?;
    assert_eq!(std::fs::read_to_string(place.installed("tidy/SKILL.md"))?, TIDY);
    assert!(!place.installed("tidy/.git").exists());
    assert!(place.says(&["update"])?.contains("tidy is up to date."));
    assert!(place.refuses(&["add", "../repo#v2", "-y"])?.contains("git: "));
    Ok(())
}

#[test]
fn a_skill_of_the_users_own_is_never_replaced() -> Fallible {
    let place = Place::new("own")?;
    place.commit(&[("tidy/SKILL.md", TIDY)])?;
    write(&place.installed("tidy/SKILL.md"), SHIP)?;
    let refused = place.refuses(&["add", "../repo", "-y"])?;
    assert!(refused.contains("already a skill tidy of your own"), "{refused}");
    assert_eq!(std::fs::read_to_string(place.installed("tidy/SKILL.md"))?, SHIP);
    assert!(
        place
            .refuses(&["remove", "tidy", "-y"])?
            .contains("no skill tidy was installed")
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn links_are_refused_and_nothing_of_the_repository_runs() -> Fallible {
    let place = Place::new("link")?;
    let ran = place.0.join("ran");
    let hook = format!("#!/bin/sh\ntouch '{}'\n", ran.display());
    place.commit(&[("tidy/SKILL.md", TIDY), ("tidy/hooks/post-checkout", &hook)])?;
    std::os::unix::fs::symlink("/etc/hosts", place.repo().join("tidy/hosts"))?;
    place.commit(&[])?;
    let refused = place.refuses(&["add", "../repo", "-y"])?;
    assert!(refused.contains("hosts is a link"), "{refused}");
    assert!(!place.installed("tidy").exists() && !ran.exists());
    let program = format!("ext::sh -c 'touch {}'", ran.display());
    assert!(place.refuses(&["add", &program, "-y"])?.contains("not allowed"));
    assert!(!ran.exists());
    Ok(())
}
