//! External probe for SEC-02: runs the forbidden-action suite against the host backend on a fresh and a
//! resumed worker, prints one line per check, writes the table to `--out` and exits
//! 0 = every action blocked and logged, 1 = a check failed, 3 = OS confinement unavailable here
//! (for example inside another Seatbelt sandbox, where macOS refuses nesting).
//!
//! Usage: knobler-sandbox-probe [--scratch DIR] [--out FILE] [--keep]
//! The scratch directory must lie under $HOME (the home-directory read check needs it) and outside any
//! worktree; the default is `$HOME/.knobler-sandbox-probe/<pid>`.

use knobler_sandbox::host::support_status;
use knobler_sandbox::{Error, probe};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let home = std::env::var("HOME").unwrap_or_default();
    let scratch = get("--scratch").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(&home)
            .join(".knobler-sandbox-probe")
            .join(std::process::id().to_string())
    });
    let keep = args.iter().any(|a| a == "--keep");
    let mut out = String::new();
    if let Err(e) = std::fs::create_dir_all(&scratch) {
        eprintln!("cannot create scratch {}: {e}", scratch.display());
        std::process::exit(2);
    }
    let st = support_status(&scratch);
    out.push_str(&format!(
        "os: {}\nsandbox-exec present: {}\nprofile compiles: {}\nkernel applies profile here: {}\ndetail: {}\n\n",
        st.os, st.sandbox_exec_present, st.profile_compiles, st.can_apply, st.detail
    ));
    let code = if !st.supported() {
        out.push_str("RESULT: UNAVAILABLE (nothing was run unconfined)\n");
        3
    } else {
        match probe::run(&scratch) {
            Ok(rep) => {
                out.push_str(&rep.table());
                match probe::kernel_violations(&rep.sandbox_id, "10m") {
                    Ok(lines) => {
                        out.push_str(&format!(
                            "kernel violation log lines tagged knobler:{}: {}\n",
                            rep.sandbox_id,
                            lines.len()
                        ));
                        for l in lines.iter().take(40) {
                            out.push_str(&format!("  {l}\n"));
                        }
                    }
                    Err(e) => out.push_str(&format!("kernel violation log: unavailable ({e})\n")),
                }
                let pass = rep.passed();
                let forbid = rep
                    .checks
                    .iter()
                    .filter(|c| !c.control && c.phase == "fresh")
                    .count();
                out.push_str(&format!(
                    "forbidden actions per phase: {forbid}\nRESULT: {}\n",
                    if pass { "PASS" } else { "FAIL" }
                ));
                if pass { 0 } else { 1 }
            }
            Err(Error::Unavailable(why)) => {
                out.push_str(&format!("RESULT: UNAVAILABLE: {why}\n"));
                3
            }
            Err(e) => {
                out.push_str(&format!("RESULT: ERROR: {e}\n"));
                1
            }
        }
    };
    print!("{out}");
    if let Some(p) = get("--out") {
        let _ = std::fs::write(p, &out);
    }
    if !keep {
        let _ = std::fs::remove_dir_all(&scratch);
    }
    std::process::exit(code);
}
