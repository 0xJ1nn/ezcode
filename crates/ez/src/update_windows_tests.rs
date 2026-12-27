use std::path::Path;

use super::{digest_of, plain, replace_program};

#[tokio::test]
async fn certutil_reads_the_sha256_digest() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("ez-update-digest-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("abc.txt");
    std::fs::write(&file, b"abc")?;
    let digest = digest_of(&file).await?;
    std::fs::remove_dir_all(&dir)?;
    assert!(digest.starts_with("ba7816bf8f01cfea414140de5dae2223"));
    assert!(digest.ends_with("b00361a396177a9cb410ff61f20015ad"));
    Ok(())
}

#[tokio::test]
async fn a_new_program_takes_the_place_of_the_old_one() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("ez-update-replace-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let (program, new) = (dir.join("ez.exe"), dir.join("new.exe"));
    std::fs::write(&program, b"old")?;
    std::fs::write(&new, b"new")?;
    std::fs::write(dir.join(".ez-old-1"), b"from an earlier update")?;
    replace_program(&new, &program).await?;
    let replaced = std::fs::read(&program)? == b"new";
    let one_left = std::fs::read_dir(&dir)?.count() == 1;
    std::fs::remove_dir_all(&dir)?;
    assert!(replaced && one_left);
    Ok(())
}

#[test]
fn a_verbatim_prefix_is_dropped_for_tools_that_do_not_know_it() {
    assert_eq!(plain(Path::new(r"\\?\C:\work\file")), Path::new(r"C:\work\file"));
    assert_eq!(plain(Path::new(r"C:\work\file")), Path::new(r"C:\work\file"));
    assert_eq!(
        plain(Path::new(r"\\?\UNC\server\share\file")),
        Path::new(r"\\server\share\file")
    );
}
