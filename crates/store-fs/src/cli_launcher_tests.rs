use std::os::unix::fs::PermissionsExt;

use super::*;

fn chmod(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// A data directory, an `AppImage` mount holding the CLI, and an `AppImage` file in
/// a folder of the person's own.
struct World {
    _dir: tempfile::TempDir,
    layout: Layout,
    mount: PathBuf,
    cli: PathBuf,
    image: PathBuf,
}

fn world() -> World {
    let dir = crate::owned::private_tempdir();
    let root = dir.path().canonicalize().unwrap();
    let mount = root.join(".mount_anclavAbC123");
    let cli = mount.join("usr/bin/anclav");
    fs::create_dir_all(cli.parent().unwrap()).unwrap();
    fs::write(&cli, "elf").unwrap();
    let apps = root.join("Applications");
    fs::create_dir_all(&apps).unwrap();
    chmod(&apps, 0o755);
    let image = apps.join("anclav-0.3.7-linux-x86_64.AppImage");
    fs::write(&image, "appimage").unwrap();
    chmod(&image, 0o755);
    World {
        layout: Layout::new(root.join("data")),
        _dir: dir,
        mount,
        cli,
        image,
    }
}

fn run(w: &World, image: Option<&Path>) -> AppImageRun {
    AppImageRun {
        appdir: Some(w.mount.clone()),
        appimage: image.map(Path::to_path_buf),
    }
}

#[test]
fn an_appimage_mount_is_never_given_out_the_appimage_launcher_is() {
    let w = world();
    let place = stable_cli(&w.layout, &w.cli, &run(&w, Some(&w.image)));
    let launcher = w.layout.cli_launcher();
    assert_eq!(place, CliPlace::Stable(launcher.clone()));
    let text = fs::read_to_string(&launcher).unwrap();
    assert_eq!(
        text,
        format!("#!/bin/sh\nexec '{}' --cli \"$@\"\n", w.image.display())
    );
    assert!(!text.contains(".mount_"), "{text}");
    let mode = fs::metadata(&launcher).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, LAUNCHER_MODE);

    // The same again leaves the file as it is; a moved AppImage rewrites it.
    let before = fs::metadata(&launcher).unwrap().ino();
    let _ = stable_cli(&w.layout, &w.cli, &run(&w, Some(&w.image)));
    assert_eq!(fs::metadata(&launcher).unwrap().ino(), before);
    let moved = w.image.with_file_name("anclav's.AppImage");
    fs::rename(&w.image, &moved).unwrap();
    let _ = stable_cli(&w.layout, &w.cli, &run(&w, Some(&moved)));
    assert!(
        fs::read_to_string(&launcher)
            .unwrap()
            .ends_with("/anclav'\\''s.AppImage' --cli \"$@\"\n")
    );
}

#[test]
fn an_appimage_others_can_replace_leaves_the_cli_temporary_and_writes_nothing() {
    let w = world();
    let temporary = |image: Option<&Path>| stable_cli(&w.layout, &w.cli, &run(&w, image));
    let folder = w.image.parent().unwrap();
    chmod(folder, 0o777);
    let place = temporary(Some(&w.image));
    assert_eq!(
        place,
        CliPlace::Temporary(w.cli.clone(), TemporaryCause::SharedFolder)
    );
    assert_eq!(place.path(), w.cli);
    assert!(!w.layout.cli_launcher().exists());

    chmod(folder, 0o755);
    chmod(&w.image, 0o757);
    assert_eq!(
        temporary(Some(&w.image)).temporary(),
        Some(TemporaryCause::SharedFolder)
    );
    chmod(&w.image, 0o755);
    assert_eq!(temporary(None).temporary(), Some(TemporaryCause::NoAppImage));
    assert_eq!(
        temporary(Some(&folder.join("gone.AppImage"))).temporary(),
        Some(TemporaryCause::NoAppImage)
    );
    assert!(!w.layout.cli_launcher().exists());
}

#[test]
fn a_shared_folder_anywhere_above_counts_sticky_or_not() {
    let w = world();
    let team = w.image.parent().unwrap().join("team");
    let image = team.join("me/anclav.AppImage");
    fs::create_dir_all(image.parent().unwrap()).unwrap();
    fs::copy(&w.image, &image).unwrap();
    chmod(image.parent().unwrap(), 0o755);
    chmod(&image, 0o755);

    // A teammate could move `me` away and put a folder of their own there.
    chmod(&team, 0o777);
    let place = stable_cli(&w.layout, &w.cli, &run(&w, Some(&image)));
    assert_eq!(place.temporary(), Some(TemporaryCause::SharedFolder));
    // Sticky, like /tmp: once `me` is gone (a reboot, the system's cleaning),
    // anyone can make it again.
    chmod(&team, 0o1777);
    let place = stable_cli(&w.layout, &w.cli, &run(&w, Some(&image)));
    assert_eq!(place.temporary(), Some(TemporaryCause::SharedFolder));
    assert!(!w.layout.cli_launcher().exists());
}

#[test]
fn a_launcher_that_cannot_be_written_says_so() {
    let w = world();
    let not_a_folder = w.image.with_file_name("data-file");
    fs::write(&not_a_folder, "").unwrap();
    let layout = Layout::new(&not_a_folder);
    let place = stable_cli(&layout, &w.cli, &run(&w, Some(&w.image)));
    assert_eq!(place.temporary(), Some(TemporaryCause::LauncherNotWritten));
}

#[test]
fn dead_command_lines_are_absolute_and_gone_or_temporary() {
    let w = world();
    assert!(is_dead_cli(Path::new("/tmp/.mount_anclavAbC/usr/bin/anclav")));
    assert!(is_dead_cli(&w.cli), "an existing path in an AppImage mount");
    assert!(is_dead_cli(Path::new(
        "/private/var/folders/x/T/AppTranslocation/1/d/anclav.app/Contents/MacOS/anclav"
    )));
    assert!(is_dead_cli(&w.image.with_file_name("gone")));
    assert!(!is_dead_cli(&w.image));
    for bare in ["anclav", "npx", "uvx", "bin/anclav", ".mount_x/anclav"] {
        assert!(
            !is_dead_cli(Path::new(bare)),
            "{bare} is found on PATH by whoever runs it"
        );
    }
}

#[test]
fn a_cli_outside_the_mount_is_itself_even_with_another_appimage_s_variables() {
    let w = world();
    let installed = PathBuf::from("/usr/bin/anclav");
    let inherited = run(&w, Some(&w.image));
    assert_eq!(
        stable_cli(&w.layout, &installed, &inherited),
        CliPlace::Stable(installed.clone())
    );
    assert_eq!(
        stable_cli(&w.layout, &installed, &AppImageRun::default()),
        CliPlace::Stable(installed)
    );
    assert!(!w.layout.cli_launcher().exists());
}
