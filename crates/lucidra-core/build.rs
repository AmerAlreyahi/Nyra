// SPDX-License-Identifier: GPL-3.0-or-later
//! Stamps `LUCIDRA_BUILD_ID` (the short git hash, `unknown` outside a checkout): the
//! hello of every helper process (`lucidra_core::helper`) carries it, so an app never talks to a
//! helper left over from another build.
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn main() {
    let id = git(&["rev-parse", "--short=12", "HEAD"]).unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=LUCIDRA_BUILD_ID={id}");
    println!("cargo:rerun-if-changed=build.rs");
    // HEAD moves on a commit or a checkout; the path differs inside a worktree.
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head}");
    }
}
