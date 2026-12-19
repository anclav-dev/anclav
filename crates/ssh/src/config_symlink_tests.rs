use super::*;

#[test]
fn install_and_uninstall_preserve_dotfiles_config_and_ssh_dir_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let dotfiles = dir.path().join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let real_cfg = dotfiles.join("ssh_config");
    fs::write(&real_cfg, "Host work\n  HostName work.example\n").unwrap();

    let real_ssh_dir = dotfiles.join("ssh_dir");
    fs::create_dir_all(&real_ssh_dir).unwrap();
    let linked_ssh_dir = dir.path().join(".ssh");
    std::os::unix::fs::symlink(&real_ssh_dir, &linked_ssh_dir).unwrap();
    let cfg_link = linked_ssh_dir.join("config");
    std::os::unix::fs::symlink(&real_cfg, &cfg_link).unwrap();

    let entries = HostEntries {
        path: dir.path().join("anclav/ssh_config"),
    };
    let inc = IncludeLine::new(cfg_link.clone(), &entries).unwrap();
    inc.install().unwrap();
    assert!(fs::symlink_metadata(&cfg_link).unwrap().file_type().is_symlink());
    assert!(fs::read_to_string(&real_cfg).unwrap().contains(inc.line()));

    inc.uninstall().unwrap();
    assert!(fs::symlink_metadata(&cfg_link).unwrap().file_type().is_symlink());
    assert_eq!(
        fs::read_to_string(&real_cfg).unwrap(),
        "Host work\n  HostName work.example\n"
    );
}
