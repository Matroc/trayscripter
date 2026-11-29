//! The install pipeline without a UI: a zip or a directory in, a discoverable
//! plugin out.

mod common;

use std::io::Write;
use std::path::Path;

use trayscripter::config::Config;
use trayscripter::package::{self, StagedFile};

/// Build a zip in memory. Entries are stored, so the test needs no compressor
/// beyond the archive format itself.
fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    zip_owned(
        files
            .iter()
            .map(|(name, bytes)| ((*name).to_string(), bytes.to_vec()))
            .collect(),
    )
}

/// The archive writer itself, over names the caller owns.
fn zip_owned(files: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut out);
        // The host decides the default, and the mode an entry reports is only
        // read back for a Unix-system archive: without this the archive a
        // Windows test builds carries DOS attributes and no symbolic link can
        // be expressed in it at all.
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .system(zip::System::Unix);
        for (name, bytes) in files {
            writer.start_file(name, options).unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap();
    }
    out.into_inner()
}

/// Turn the archive's entry into a symbolic link by setting the Unix mode in
/// its central-directory record (`SimpleFileOptions` keeps only the permission
/// bits), which the reader reports as a link and the installer has to refuse.
fn as_symlink(bytes: &mut [u8]) {
    let signature = [b'P', b'K', 1, 2];
    let at = bytes
        .windows(signature.len())
        .position(|window| window == signature)
        .expect("a central directory record");
    let mode: u32 = 0o120777 << 16;
    bytes[at + 38..at + 42].copy_from_slice(&mode.to_le_bytes());
}

/// A deflated archive whose entries lie about their size: every header declares
/// `declared` bytes while the deflate stream expands to `actual`.
fn lying_zip(entries: &[&str], actual: usize, declared: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .system(zip::System::Unix);
        let body = vec![b'a'; actual];
        for name in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(&body).unwrap();
        }
        writer.finish().unwrap();
    }
    let mut bytes = out.into_inner();
    declare_size(&mut bytes, declared);
    bytes
}

/// Rewrite the declared uncompressed size in every header, which is the field an
/// archive's author controls; the deflate stream still expands to its real size.
fn declare_size(bytes: &mut [u8], declared: u32) {
    let mut index = 0;
    while index + 28 <= bytes.len() {
        let field = match &bytes[index..index + 4] {
            b"PK\x03\x04" => Some(index + 22),
            b"PK\x01\x02" => Some(index + 24),
            _ => None,
        };
        if let Some(field) = field {
            bytes[field..field + 4].copy_from_slice(&declared.to_le_bytes());
        }
        index += 1;
    }
}

fn names(files: &[StagedFile]) -> Vec<String> {
    files
        .iter()
        .map(|file| file.path.to_string_lossy().replace('\\', "/"))
        .collect()
}

#[test]
fn a_zip_becomes_the_files_it_holds() {
    let bytes = zip_bytes(&[
        ("plugin.sh", b"#!/bin/sh\necho hi\n"),
        ("assets/dot.png", b"\x89PNG"),
    ]);
    let staged = package::stage_zip(&bytes).unwrap();
    assert_eq!(staged.root, None);
    assert_eq!(names(&staged.files), ["plugin.sh", "assets/dot.png"]);
    assert_eq!(staged.files[0].bytes, b"#!/bin/sh\necho hi\n");
}

/// A package zipped from its own directory carries that directory as its root,
/// which names the install and is stripped from the paths.
#[test]
fn a_zip_of_one_directory_is_stripped_and_names_the_package() {
    let bytes = zip_bytes(&[
        ("weather.1h.swiftbar/plugin.sh", b"#!/bin/sh\n"),
        ("weather.1h.swiftbar/assets/a.txt", b"a"),
    ]);
    let staged = package::stage_zip(&bytes).unwrap();
    assert_eq!(staged.root.as_deref(), Some("weather.1h.swiftbar"));
    assert_eq!(names(&staged.files), ["plugin.sh", "assets/a.txt"]);
}

/// A Finder-made archive carries resource forks and a `.DS_Store`; they are not
/// part of the package and must not fail the install.
#[test]
fn platform_junk_is_skipped() {
    let bytes = zip_bytes(&[
        ("plugin.sh", b"#!/bin/sh\n"),
        ("__MACOSX/._plugin.sh", b"\x00\x05\x16\x07"),
        (".DS_Store", b"\x00\x00\x00\x01"),
        ("assets/.DS_Store", b"\x00\x00\x00\x01"),
    ]);
    let staged = package::stage_zip(&bytes).unwrap();
    assert_eq!(names(&staged.files), ["plugin.sh"]);
}

#[test]
fn hostile_archives_are_refused_with_a_sentence() {
    // The kind is what a caller acts on; the sentence is what the page shows.

    let escaping = zip_bytes(&[("../evil.sh", b"x")]);
    assert_eq!(
        package::stage_zip(&escaping).unwrap_err().to_string(),
        "the archive has a path that escapes the package"
    );
    let absolute = zip_bytes(&[("/etc/passwd", b"x")]);
    assert_eq!(
        package::stage_zip(&absolute).unwrap_err().to_string(),
        "the archive has a path that escapes the package"
    );
    let drive = zip_bytes(&[("C:/Windows/x", b"x")]);
    assert_eq!(
        package::stage_zip(&drive).unwrap_err().to_string(),
        "the archive has a path that escapes the package"
    );
    let mut link = zip_bytes(&[("plugin.sh", b"target")]);
    as_symlink(&mut link);
    assert_eq!(
        package::stage_zip(&link).unwrap_err().to_string(),
        "the archive has a symbolic link"
    );
    let empty = zip_bytes(&[("readme.txt", b"no entry")]);
    assert_eq!(
        package::stage_zip(&empty).unwrap_err().to_string(),
        "the archive has no plugin.* entry"
    );
    assert!(matches!(
        package::stage_zip(&escaping).unwrap_err(),
        package::InstallError::Path(_)
    ));
    assert!(matches!(
        package::stage_zip(&link).unwrap_err(),
        package::InstallError::Archive(_)
    ));
}

#[test]
fn the_caps_are_refused_rather_than_truncated() {
    let many: Vec<(String, Vec<u8>)> = (0..300)
        .map(|index| (format!("f{index}.txt"), b"x".to_vec()))
        .collect();
    let bytes = zip_owned(many);
    assert_eq!(
        package::stage_zip(&bytes).unwrap_err().to_string(),
        format!("the archive holds more than {} files", package::MAX_FILES)
    );

    // A body larger than the total cap is refused before it is parsed.
    let huge = vec![0u8; package::MAX_TOTAL_BYTES + 1];
    assert!(package::stage_zip(&huge)
        .unwrap_err()
        .to_string()
        .contains("larger than"));
}

/// An entry at the file limit is refused while it is being read, from the bytes
/// that actually arrive rather than from the size its header announces. A
/// deflated entry of 10 MiB declares that size (the deflate stream is what
/// makes the archive small), so the refusal comes from the read.
#[test]
fn an_entry_over_the_file_limit_is_refused_while_reading() {
    let bytes = lying_zip(&["plugin.sh"], 10 * 1024 * 1024, 10 * 1024 * 1024);
    let error = package::stage_zip(&bytes).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "the archive entry plugin.sh expands beyond {} MiB",
            package::MAX_FILE_BYTES / (1024 * 1024)
        )
    );
    assert!(matches!(error, package::InstallError::Limit(_)));
}

/// An archive that declares 1 KiB and expands to 10 MiB is a decompression bomb.
/// `zip` stops at the declared size and refuses the entry, so the expansion is
/// bounded and nothing is staged.
#[test]
fn an_entry_that_lies_about_its_size_is_refused() {
    let bytes = lying_zip(&["plugin.sh", "helper.sh"], 10 * 1024 * 1024, 1024);
    let error = package::stage_zip(&bytes).unwrap_err();
    assert!(
        error.to_string().contains("plugin.sh"),
        "the entry is named: {error}"
    );
    assert!(matches!(error, package::InstallError::Read { .. }));
}

#[test]
fn a_directory_needs_an_entry_and_keeps_its_name() {
    let dir = common::temp_dir("package-dir");
    let without = dir.join("plain.1h");
    std::fs::create_dir_all(&without).unwrap();
    std::fs::write(without.join("helper.sh"), "#!/bin/sh\n").unwrap();
    assert_eq!(
        package::stage_dir(&without).unwrap_err().to_string(),
        "the directory has no plugin.* entry"
    );

    let package_dir = dir.join("weather.1h");
    std::fs::create_dir_all(package_dir.join("assets")).unwrap();
    std::fs::write(package_dir.join("plugin.sh"), "#!/bin/sh\n").unwrap();
    std::fs::write(package_dir.join("assets/a.txt"), "a").unwrap();
    let staged = package::stage_dir(&package_dir).unwrap();
    assert_eq!(staged.root.as_deref(), Some("weather.1h"));
    assert_eq!(names(&staged.files), ["assets/a.txt", "plugin.sh"]);
}

/// What a file picker hands over is a script, a directory or an archive, and
/// `stage_path` reads all three.
#[test]
fn a_picked_path_is_staged_by_what_it_is() {
    let root = common::temp_dir("package-path");
    let script = root.join("hello.5m.sh");
    std::fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
    let staged = package::stage_path(&script).unwrap();
    assert_eq!(staged.root, None);
    assert_eq!(names(&staged.files), ["hello.5m.sh"]);

    let archive = root.join("fx.zip");
    std::fs::write(&archive, zip_bytes(&[("plugin.sh", b"#!/bin/sh\n")])).unwrap();
    let staged = package::stage_path(&archive).unwrap();
    assert_eq!(names(&staged.files), ["plugin.sh"]);

    let dir = root.join("weather.1h");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.sh"), "#!/bin/sh\n").unwrap();
    let staged = package::stage_path(&dir).unwrap();
    assert_eq!(staged.root.as_deref(), Some("weather.1h"));

    let beyond = root.join("huge.sh");
    std::fs::write(&beyond, vec![b'x'; trayscripter::url::MAX_PLUGIN_BYTES + 1]).unwrap();
    assert!(package::stage_path(&beyond)
        .unwrap_err()
        .to_string()
        .contains("larger"));
}

#[test]
fn writing_a_package_refuses_a_taken_name_unless_replacing() {
    let root = common::temp_dir("package-write");
    let files = vec![StagedFile {
        path: std::path::PathBuf::from("plugin.sh"),
        bytes: b"#!/bin/sh\necho one\n".to_vec(),
    }];
    let target = package::write_package(&root, "fx", &files, false).unwrap();
    assert_eq!(target, root.join("fx"));
    assert!(target.join("plugin.sh").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(target.join("plugin.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_ne!(mode & 0o111, 0, "the package entry must run");
    }

    let error = package::write_package(&root, "fx", &files, false).unwrap_err();
    assert!(
        matches!(error, package::InstallError::NameTaken(_)),
        "{error:?}"
    );
    assert!(
        error.to_string().contains("plugin already exists"),
        "{error}"
    );

    let replaced = vec![StagedFile {
        path: std::path::PathBuf::from("plugin.sh"),
        bytes: b"#!/bin/sh\necho two\n".to_vec(),
    }];
    let target = package::write_package(&root, "fx", &replaced, true).unwrap();
    assert_eq!(
        std::fs::read_to_string(target.join("plugin.sh")).unwrap(),
        "#!/bin/sh\necho two\n"
    );
    // Every install left one directory, not a staging area beside it.
    let entries: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, ["fx"]);
}

/// The whole pipeline: an archive in, a plugin discovery finds out.
#[test]
fn an_installed_package_is_discovered() {
    let root = common::temp_dir("package-roundtrip");
    let bytes = zip_bytes(&[
        ("plugin.sh", b"#!/bin/sh\necho packaged\n"),
        ("graph.png", b"\x89PNG"),
    ]);
    let staged = package::stage_zip(&bytes).unwrap();
    let target = package::write_package(&root, "fx", &staged.files, false).unwrap();
    assert_eq!(target, root.join("fx"));

    let config = Config {
        plugin_dirs: vec![root.clone()],
        ..Config::default()
    };
    let found = trayscripter::plugin::discover(&config);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].name(), "fx");
    assert_eq!(
        found[0].entry(),
        target.canonicalize().unwrap().join("plugin.sh")
    );
    assert_eq!(
        std::fs::read_to_string(found[0].entry()).unwrap(),
        "#!/bin/sh\necho packaged\n"
    );
    // The working directory is the package itself, which is where a relative
    // `image=` resolves.
    assert_eq!(found[0].working_dir(), target.canonicalize().unwrap());
    assert!(Path::new(found[0].id.as_str()).is_dir());
}
