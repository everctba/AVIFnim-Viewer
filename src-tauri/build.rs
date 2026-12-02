use std::process::Command;

fn git_output(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn env_or_git(name: &str, args: &[&str], fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| git_output(args))
        .unwrap_or_else(|| fallback.to_string())
}

fn main() {
    // Embutido no binário para o About mostrar exatamente qual build está rodando.
    let commit = env_or_git(
        "AVIFNIM_BUILD_COMMIT",
        &["rev-parse", "--short", "HEAD"],
        "dev",
    );
    let date = env_or_git("AVIFNIM_BUILD_DATE", &["log", "-1", "--format=%cs"], "unknown");

    println!("cargo:rustc-env=AVIFNIM_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=AVIFNIM_BUILD_DATE={date}");
    println!("cargo:rerun-if-env-changed=AVIFNIM_BUILD_COMMIT");
    println!("cargo:rerun-if-env-changed=AVIFNIM_BUILD_DATE");
    println!("cargo:rerun-if-changed=../.git/HEAD");

    tauri_build::build()
}
