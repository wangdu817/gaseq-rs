use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const PROBE_SOURCE: &str = "bfb2c2991fcad214b0bde4ce22048ddfaefe892a";
const PROBE_ARCHIVE: &str = "13c1051f00cd95217c8af81a8a444cd33dbbd4fc490ee92623ab71bd52d72b04";

fn variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("missing {name}"))
}

fn checked_file(path: &Path) -> Vec<u8> {
    assert!(
        path.is_file(),
        "required SDK file missing: {}",
        path.display()
    );
    println!("cargo:rerun-if-changed={}", path.display());
    fs::read(path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn digest(path: &Path) -> String {
    format!("{:x}", Sha256::digest(checked_file(path)))
}

fn quoted_define<'a>(header: &'a str, name: &str) -> &'a str {
    let definitions: Vec<_> = header
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            if parts.next()? == "#define" && parts.next()? == name {
                parts.next()
            } else {
                None
            }
        })
        .collect();
    assert_eq!(definitions.len(), 1, "expected one definition of {name}");
    definitions[0]
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or_else(|| panic!("{name} must be a quoted string"))
}

fn package(prefix: &Path, subdir: &str, dist: &str, sha: &str) -> Value {
    let metadata = prefix.join("conda-meta").join(format!("{dist}.json"));
    let record: Value = serde_json::from_slice(&checked_file(&metadata)).expect("conda-meta JSON");
    assert_eq!(
        record["url"],
        format!("https://conda.anaconda.org/conda-forge/{subdir}/{dist}.conda")
    );
    assert_eq!(record["subdir"], subdir);
    assert_eq!(record["version"], "3.2.0");
    assert_eq!(record["build"].as_str(), dist.rsplit('-').next());
    assert_eq!(record["sha256"], sha, "unexpected archive hash for {dist}");
    record
}

fn verify_installed(prefix: &Path, record: &Value, relative: &str) {
    let installed = prefix.join(relative);
    let paths = record["paths_data"]["paths"]
        .as_array()
        .expect("conda-meta paths_data");
    let entry = paths
        .iter()
        .find(|entry| entry["_path"] == relative)
        .unwrap_or_else(|| panic!("{relative} missing from package file list"));
    let real = installed.canonicalize().expect("installed SDK path");
    assert!(real.starts_with(prefix), "SDK file resolves outside prefix");
    let expected = entry["sha256_in_prefix"]
        .as_str()
        .or_else(|| entry["sha256"].as_str())
        .expect("installed SDK file hash in conda-meta");
    assert_eq!(
        digest(&installed),
        expected,
        "SDK file hash mismatch: {relative}"
    );
    println!("cargo:warning=Cantera SDK {relative} SHA-256 {expected}");
}

fn main() {
    let prod = env::var_os("CARGO_FEATURE_CT32_PROD").is_some();
    let compare = env::var_os("CARGO_FEATURE_CT32_CXX20").is_some();
    let probe = env::var_os("CARGO_FEATURE_CT40_PROBE").is_some();
    assert_eq!(
        [prod, compare, probe]
            .into_iter()
            .filter(|enabled| *enabled)
            .count(),
        1,
        "select exactly one of ct32-prod, ct32-cxx20, ct40-probe"
    );
    for name in ["CANTERA_PREFIX", "CONDA_PREFIX", "CARGO_CFG_TARGET_FEATURE"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    for path in [
        "src/lib.rs",
        "src/multispecies.rs",
        "cpp",
        "../../Cargo.lock",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let prefix = env::var_os("CANTERA_PREFIX")
        .or_else(|| {
            if probe {
                None
            } else {
                env::var_os("CONDA_PREFIX")
            }
        })
        .filter(|value| !value.is_empty())
        .expect("set a nonempty CANTERA_PREFIX (required for ct40-probe)");
    let prefix = PathBuf::from(prefix)
        .canonicalize()
        .expect("Cantera SDK prefix");
    if probe {
        if let Some(conda) =
            env::var_os("CONDA_PREFIX").and_then(|p| PathBuf::from(p).canonicalize().ok())
        {
            assert_ne!(
                prefix, conda,
                "ct40-probe requires an independent SDK prefix"
            );
        }
    }
    let target = variable("TARGET");
    assert_eq!(variable("CARGO_CFG_TARGET_POINTER_WIDTH"), "64");
    assert_eq!(variable("CARGO_CFG_TARGET_ARCH"), "x86_64");
    let os = variable("CARGO_CFG_TARGET_OS");
    let abi = variable("CARGO_CFG_TARGET_ENV");
    let windows = match (target.as_str(), os.as_str(), abi.as_str()) {
        ("x86_64-pc-windows-msvc", "windows", "msvc") => true,
        ("x86_64-unknown-linux-gnu", "linux", "gnu") => false,
        _ => panic!("unsupported Cantera target: {target} ({os}/{abi})"),
    };
    assert!(
        !env::var("CARGO_CFG_TARGET_FEATURE")
            .unwrap_or_default()
            .split(',')
            .any(|feature| feature == "crt-static"),
        "dynamic CRT required"
    );
    let layout = if windows {
        prefix.join("Library")
    } else {
        prefix.clone()
    };
    let include = layout.join("include");
    let lib = layout.join("lib");
    let config_path = include.join("cantera/base/config.h");
    let config = String::from_utf8(checked_file(&config_path)).expect("UTF-8 config.h");
    let version = quoted_define(&config, "CANTERA_VERSION");
    let short = quoted_define(&config, "CANTERA_SHORT_VERSION");
    println!("cargo:rustc-env=GASEQ_CAN_COMPILED_VERSION={version}");
    println!(
        "cargo:rustc-env=GASEQ_SMOKE_INPUT_SHA256={}",
        digest(Path::new("cpp/smoke.cpp"))
    );
    let mut stem = if windows { "cantera_shared" } else { "cantera" }.to_owned();
    if probe {
        assert_eq!((version, short), ("4.0.0a2", "4.0"));
        let lock: Value =
            serde_json::from_slice(&checked_file(&prefix.join("gaseq-ct40-probe.json")))
                .expect("4.0 SDK provenance JSON");
        assert_eq!(lock["source_commit"], PROBE_SOURCE);
        assert_eq!(lock["source_archive_sha256"], PROBE_ARCHIVE);
        assert_eq!(lock["target"], target);
        stem = lock["link_stem"]
            .as_str()
            .expect("probe's verified dynamic link stem")
            .to_owned();
        assert!(
            !stem.is_empty()
                && stem
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        );
        let link = if windows {
            lib.join(format!("{stem}.lib"))
        } else {
            lib.join(format!("lib{stem}.so"))
        };
        let runtime = if windows {
            layout.join("bin").join(format!("{stem}.dll"))
        } else {
            link.clone()
        };
        for (key, path) in [
            ("config_sha256", config_path),
            ("link_sha256", link),
            ("runtime_sha256", runtime),
        ] {
            assert_eq!(lock[key], digest(&path), "probe SDK file identity mismatch");
        }
    } else {
        assert_eq!((version, short), ("3.2.0", "3.2"));
        let (subdir, runtime, runtime_sha, devel, devel_sha) = if windows {
            (
                "win-64",
                "libcantera-3.2.0-h0728cb6_0",
                "0cfe977dafd292b0ebce93e9263449564de8d70b3d579da1af20991d4e0da85a",
                "libcantera-devel-3.2.0-h088445d_0",
                "ee1c7f401ecf09f10ebc977e23b194b6efe8d47e3a48006df2942fee0713f30b",
            )
        } else {
            (
                "linux-64",
                "libcantera-3.2.0-h5f241fa_0",
                "9b810bbe82eb34f44dfa9ee58c5a7d259ba5161174d997c9ba58410f9c72885e",
                "libcantera-devel-3.2.0-h56f8a46_0",
                "33b30c9116524bf756e2196337065debbdd59f0d0036c86da3f604fb756a5cae",
            )
        };
        let native = package(&prefix, subdir, runtime, runtime_sha);
        let headers = package(&prefix, subdir, devel, devel_sha);
        if windows {
            verify_installed(&prefix, &headers, "Library/include/cantera/base/config.h");
            verify_installed(&prefix, &headers, "Library/lib/cantera_shared.lib");
            verify_installed(&prefix, &native, "Library/bin/cantera_shared.dll");
        } else {
            verify_installed(&prefix, &headers, "include/cantera/base/config.h");
            println!(
                "cargo:rerun-if-changed={}",
                lib.join("libcantera.so").display()
            );
            let soname_path = lib
                .join("libcantera.so")
                .canonicalize()
                .expect("resolved Cantera ELF");
            let relative = soname_path
                .strip_prefix(&prefix)
                .expect("ELF must be inside SDK prefix");
            assert_eq!(
                relative,
                Path::new("lib/libcantera.so.3.2.0"),
                "unexpected SDK ELF target"
            );
            verify_installed(&prefix, &native, "lib/libcantera.so.3.2.0");
        }
    }
    println!(
        "cargo:rerun-if-changed={}",
        include.join("cantera").display()
    );
    let native_path = |path: &Path| {
        let path = path.to_str().expect("UTF-8 SDK path");
        path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
    };
    let mut build = if probe {
        cxx_build::bridge("src/lib.rs")
    } else {
        cxx_build::bridges(["src/lib.rs", "src/multispecies.rs"])
    };
    if !probe {
        build.file("cpp/multispecies.cpp");
    }
    build
        .file("cpp/smoke.cpp")
        .include(".")
        .include(native_path(&include))
        .include(native_path(&include.join("eigen3")))
        .std(if prod { "c++17" } else { "c++20" })
        .define(
            if probe {
                "GASEQ_CT40_PROBE"
            } else {
                "GASEQ_CT32"
            },
            None,
        );
    if windows {
        build
            .flag("/MD")
            .flag("/EHsc")
            .flag("/utf-8")
            .flag("/we4996")
            .flag("/we4668")
            .define("NOMINMAX", None)
            .define("WIN32_LEAN_AND_MEAN", None)
            .define("_ITERATOR_DEBUG_LEVEL", "0");
    } else {
        build
            .flag("-Werror=deprecated-declarations")
            .flag("-Werror=undef");
    }
    let compiler = build.get_compiler();
    assert_eq!(
        compiler.is_like_msvc(),
        windows,
        "compiler and target ABI disagree"
    );
    println!(
        "cargo:warning=Cantera SDK {} target={target}, config={}, compiler={:?}",
        prefix.display(),
        if prod {
            "ct32-prod"
        } else if compare {
            "ct32-cxx20"
        } else {
            "ct40-probe"
        },
        compiler.path()
    );
    build.compile("gaseq_cantera_bridge");
    // Use the user-supplied prefix spelling for MSVC library search (no extended-length path).
    let lib = lib.to_str().expect("UTF-8 SDK library path");
    println!(
        "cargo:rustc-link-search=native={}",
        lib.strip_prefix(r"\\?\").unwrap_or(lib)
    );
    println!("cargo:rustc-link-lib=dylib={stem}");
}
