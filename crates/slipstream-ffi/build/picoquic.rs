use crate::openssl::OpenSslPaths;
use crate::util::locate_repo_root;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) struct PicoquicLibs {
    pub(crate) search_dirs: Vec<PathBuf>,
    pub(crate) libs: Vec<&'static str>,
}

pub(crate) fn build_picoquic(
    openssl_paths: &OpenSslPaths,
    target: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = locate_repo_root().ok_or("Could not locate repository root for picoquic build")?;
    let script = root.join("scripts").join("build_picoquic.sh");
    if !script.exists() {
        return Err("scripts/build_picoquic.sh not found; ensure the patched project includes the build script".into());
    }
    let picoquic_dir = env::var_os("PICOQUIC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("vendor").join("picoquic"));
    if !picoquic_dir.exists() {
        return Err("picoquic source is missing; download or provide vendor/picoquic before building".into());
    }
    let build_dir = env::var_os("PICOQUIC_BUILD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(".picoquic-build"));

    let mut command = Command::new(script);
    command
        .env("PICOQUIC_DIR", &picoquic_dir)
        .env("PICOQUIC_BUILD_DIR", &build_dir)
        .env("PICOQUIC_TARGET", target);

    if target.contains("android") {
        if let Ok(value) = env::var("ANDROID_NDK_HOME") {
            command.env("ANDROID_NDK_HOME", value);
        }
        if let Ok(value) = env::var("ANDROID_ABI") {
            command.env("ANDROID_ABI", value);
        }
        if let Ok(value) = env::var("ANDROID_PLATFORM") {
            command.env("ANDROID_PLATFORM", value);
        }
    }

    // Pass the concrete static OpenSSL archives to CMake. On Android,
    // FindOpenSSL can identify the vendored headers/version but may fail to
    // locate libcrypto.a automatically, even when OPENSSL_USE_STATIC_LIBS is
    // enabled. Explicit paths remove that ambiguity.
    if let Some(openssl_root) = openssl_paths.root.as_deref() {
        command.env("OPENSSL_ROOT_DIR", openssl_root);
        command.env("OPENSSL_USE_STATIC_LIBS", "TRUE");

        let crypto_lib = find_openssl_lib(openssl_root, "crypto").ok_or_else(|| {
            format!(
                "Vendored OpenSSL libcrypto.a was not found under {}",
                openssl_root.display()
            )
        })?;
        let ssl_lib = find_openssl_lib(openssl_root, "ssl").ok_or_else(|| {
            format!(
                "Vendored OpenSSL libssl.a was not found under {}",
                openssl_root.display()
            )
        })?;

        command.env("OPENSSL_CRYPTO_LIBRARY", &crypto_lib);
        command.env("OPENSSL_SSL_LIBRARY", &ssl_lib);
        eprintln!(
            "cargo:warning=Using vendored OpenSSL static archives: crypto={}, ssl={}",
            crypto_lib.display(),
            ssl_lib.display()
        );
    }
    if let Some(include) = &openssl_paths.include {
        command.env("OPENSSL_INCLUDE_DIR", include);
    }

    let prefer_static_openssl = cfg!(feature = "openssl-static");
    let openssl_no_vendor = env::var_os("OPENSSL_NO_VENDOR").is_some();
    let explicit_static = env::var_os("OPENSSL_USE_STATIC_LIBS").is_some();
    if prefer_static_openssl && !openssl_no_vendor && !explicit_static {
        command.env("OPENSSL_USE_STATIC_LIBS", "TRUE");
    }

    let status = command.status()?;
    if !status.success() {
        return Err("picoquic auto-build failed (run scripts/build_picoquic.sh for details)".into());
    }
    Ok(())
}

/// Find a static lib<name>.a in the vendored OpenSSL installation.
fn find_openssl_lib(root: &Path, name: &str) -> Option<PathBuf> {
    let filename = format!("lib{}.a", name);
    let candidates = [
        root.join("lib").join(&filename),
        root.join("lib64").join(&filename),
        root.join(&filename),
    ];
    candidates.into_iter().find(|path| path.is_file())
}

pub(crate) fn locate_picoquic_include_dir() -> Option<PathBuf> {
    if let Ok(dir) = env::var("PICOQUIC_INCLUDE_DIR") {
        let candidate = PathBuf::from(dir);
        if has_picoquic_internal_header(&candidate) {
            return Some(candidate);
        }
    }

    if let Ok(dir) = env::var("PICOQUIC_DIR") {
        let candidate = PathBuf::from(&dir);
        if has_picoquic_internal_header(&candidate) {
            return Some(candidate);
        }
        let candidate = Path::new(&dir).join("picoquic");
        if has_picoquic_internal_header(&candidate) {
            return Some(candidate);
        }
    }

    if let Some(root) = locate_repo_root() {
        let candidate = root.join("vendor").join("picoquic").join("picoquic");
        if has_picoquic_internal_header(&candidate) {
            return Some(candidate);
        }
    }

    None
}

pub(crate) fn locate_picoquic_lib_dir(is_windows: bool, target: &str) -> Option<PathBuf> {
    if let Ok(dir) = env::var("PICOQUIC_LIB_DIR") {
        let candidate = PathBuf::from(dir);
        if has_picoquic_libs(&candidate) {
            return Some(candidate);
        }
    }

    if let Ok(dir) = env::var("PICOQUIC_BUILD_DIR") {
        let build_dir = PathBuf::from(&dir);
        if is_windows {
            for candidate in windows_stage_candidates(&build_dir, target) {
                if has_picoquic_libs(&candidate) {
                    return Some(candidate);
                }
            }
        }
        if has_picoquic_libs(&build_dir) {
            return Some(build_dir);
        }
        let candidate = Path::new(&dir).join("picoquic");
        if has_picoquic_libs(&candidate) {
            return Some(candidate);
        }
    }

    if let Some(root) = locate_repo_root() {
        let build_dir = root.join(".picoquic-build");
        if is_windows {
            for candidate in windows_stage_candidates(&build_dir, target) {
                if has_picoquic_libs(&candidate) {
                    return Some(candidate);
                }
            }
        }
        if has_picoquic_libs(&build_dir) {
            return Some(build_dir);
        }
        let candidate = root.join(".picoquic-build").join("picoquic");
        if has_picoquic_libs(&candidate) {
            return Some(candidate);
        }
    }

    None
}

pub(crate) fn locate_picotls_include_dir() -> Option<PathBuf> {
    if let Ok(dir) = env::var("PICOTLS_INCLUDE_DIR") {
        let candidate = PathBuf::from(dir);
        if has_picotls_header(&candidate) {
            return Some(candidate);
        }
    }

    if let Ok(dir) = env::var("PICOQUIC_BUILD_DIR") {
        let candidate = Path::new(&dir)
            .join("_deps")
            .join("picotls-src")
            .join("include");
        if has_picotls_header(&candidate) {
            return Some(candidate);
        }
    }

    if let Ok(dir) = env::var("PICOQUIC_LIB_DIR") {
        let candidate = Path::new(&dir)
            .join("_deps")
            .join("picotls-src")
            .join("include");
        if has_picotls_header(&candidate) {
            return Some(candidate);
        }
        if let Some(parent) = Path::new(&dir).parent() {
            let candidate = parent.join("_deps").join("picotls-src").join("include");
            if has_picotls_header(&candidate) {
                return Some(candidate);
            }
        }
    }

    if let Some(root) = locate_repo_root() {
        let candidate = root
            .join(".picoquic-build")
            .join("_deps")
            .join("picotls-src")
            .join("include");
        if has_picotls_header(&candidate) {
            return Some(candidate);
        }
        let candidate = root.join("vendor").join("picotls").join("include");
        if has_picotls_header(&candidate) {
            return Some(candidate);
        }
        let candidate = root
            .join("vendor")
            .join("picoquic")
            .join("picotls")
            .join("include");
        if has_picotls_header(&candidate) {
            return Some(candidate);
        }
    }

    None
}

pub(crate) fn resolve_picoquic_libs(dir: &Path) -> Option<PicoquicLibs> {
    if let Some(libs) = resolve_picoquic_libs_single_dir(dir) {
        return Some(PicoquicLibs {
            search_dirs: vec![dir.to_path_buf()],
            libs,
        });
    }

    let mut picotls_dirs = vec![dir.join("_deps").join("picotls-build")];
    if let Some(parent) = dir.parent() {
        picotls_dirs.push(parent.join("_deps").join("picotls-build"));
    }
    for picotls_dir in picotls_dirs {
        if let Some(libs) = resolve_picoquic_libs_split(dir, &picotls_dir) {
            let mut search_dirs = vec![dir.to_path_buf()];
            if picotls_dir != dir && !search_dirs.contains(&picotls_dir) {
                search_dirs.push(picotls_dir);
            }
            return Some(PicoquicLibs { search_dirs, libs });
        }
    }

    if let Some(parent) = dir.parent() {
        if let Some(libs) = resolve_picoquic_libs_split(parent, dir) {
            return Some(PicoquicLibs {
                search_dirs: vec![parent.to_path_buf(), dir.to_path_buf()],
                libs,
            });
        }
        if let Some(grandparent) = parent.parent() {
            if let Some(libs) = resolve_picoquic_libs_split(grandparent, dir) {
                return Some(PicoquicLibs {
                    search_dirs: vec![grandparent.to_path_buf(), dir.to_path_buf()],
                    libs,
                });
            }
        }
    }

    None
}

fn has_picoquic_internal_header(dir: &Path) -> bool {
    dir.join("picoquic_internal.h").exists()
}

fn has_picotls_header(dir: &Path) -> bool {
    dir.join("picotls.h").exists()
}

fn windows_stage_candidates(dir: &Path, target: &str) -> Vec<PathBuf> {
    let preferred_platform = if target.contains("aarch64") {
        "ARM64"
    } else {
        "x64"
    };
    vec![
        dir.join("windows").join(preferred_platform).join("Release"),
        dir.join(preferred_platform).join("Release"),
    ]
}

fn has_picoquic_libs(dir: &Path) -> bool {
    resolve_picoquic_libs(dir).is_some()
}

fn resolve_picoquic_libs_single_dir(dir: &Path) -> Option<Vec<&'static str>> {
    const REQUIRED: [(&[&str], &[&str]); 4] = [
        (
            &["picoquic_core", "picoquic-core", "picoquic"],
            &["a", "lib"],
        ),
        (&["picotls_core", "picotls-core"], &["a", "lib"]),
        (&["picotls_openssl", "picotls-openssl"], &["a", "lib"]),
        (&["picotls_minicrypto", "picotls-minicrypto"], &["a", "lib"]),
    ];
    let mut libs = Vec::with_capacity(REQUIRED.len() + 1);
    for (names, extensions) in REQUIRED {
        libs.push(find_lib_variant(dir, names, extensions)?);
    }
    if let Some(fusion) =
        find_lib_variant(dir, &["picotls_fusion", "picotls-fusion"], &["a", "lib"])
    {
        libs.insert(3, fusion);
    }
    append_picotls_minicrypto_support_libs(dir, &mut libs);
    Some(libs)
}

fn resolve_picoquic_libs_split(
    picoquic_dir: &Path,
    picotls_dir: &Path,
) -> Option<Vec<&'static str>> {
    let picoquic_core = find_lib_variant(
        picoquic_dir,
        &["picoquic_core", "picoquic-core", "picoquic"],
        &["a", "lib"],
    )?;
    let picotls_core = find_lib_variant(
        picotls_dir,
        &["picotls_core", "picotls-core"],
        &["a", "lib"],
    )?;
    let picotls_minicrypto = find_lib_variant(
        picotls_dir,
        &["picotls_minicrypto", "picotls-minicrypto"],
        &["a", "lib"],
    )?;
    let picotls_openssl = find_lib_variant(
        picotls_dir,
        &["picotls_openssl", "picotls-openssl"],
        &["a", "lib"],
    )?;
    let mut libs = vec![picoquic_core, picotls_core, picotls_openssl];
    if let Some(fusion) = find_lib_variant(
        picotls_dir,
        &["picotls_fusion", "picotls-fusion"],
        &["a", "lib"],
    ) {
        libs.push(fusion);
    }
    libs.push(picotls_minicrypto);
    append_picotls_minicrypto_support_libs(picotls_dir, &mut libs);
    Some(libs)
}

fn append_picotls_minicrypto_support_libs(dir: &Path, libs: &mut Vec<&'static str>) {
    if let (Some(cifra), Some(microecc)) = (
        find_lib_variant(dir, &["cifra"], &["lib"]),
        find_lib_variant(dir, &["microecc"], &["lib"]),
    ) {
        libs.push(cifra);
        libs.push(microecc);
        return;
    }

    if let Some(deps) = find_lib_variant(
        dir,
        &["picotls_minicrypto_deps", "picotls-minicrypto-deps"],
        &["a", "lib"],
    ) {
        libs.push(deps);
    }
}

fn find_lib_variant<'a>(dir: &Path, names: &[&'a str], extensions: &[&str]) -> Option<&'a str> {
    for name in names {
        for extension in extensions {
            let path = match *extension {
                "a" => dir.join(format!("lib{}.a", name)),
                "lib" => dir.join(format!("{}.lib", name)),
                _ => continue,
            };
            if path.exists() {
                return Some(name);
            }
        }
    }
    None
}
