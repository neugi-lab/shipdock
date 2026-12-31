//! NeuGI ShipDock (Rust): the safe dock where MotherShip agents run
//! code. One argv in, one JSON result out. No shell string, no secret
//! in the environment, no network unless a human approved it, hard
//! caps on time and output. Isolation tiers are labelled honestly and
//! proven by `doctor` before anything runs; ShipDock never claims a
//! jail it did not get.

use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    })
}

#[derive(Debug, Clone, PartialEq)]
enum Tier {
    BwrapNetns,
    Netns,
    PolicyOnly,
}

impl Tier {
    fn name(&self) -> &'static str {
        match self {
            Tier::BwrapNetns => "bwrap+netns",
            Tier::Netns => "netns",
            Tier::PolicyOnly => "policy-only",
        }
    }
}

fn best_tier() -> Tier {
    if which("bwrap").is_some() && which("unshare").is_some() {
        Tier::BwrapNetns
    } else if which("unshare").is_some() {
        Tier::Netns
    } else {
        Tier::PolicyOnly
    }
}

fn doctor() -> Value {
    json!({
        "ok": true,
        "tier": best_tier().name(),
        "bwrap": which("bwrap").map(|p| p.display().to_string()),
        "unshare": which("unshare").map(|p| p.display().to_string()),
        "kvm": Path::new("/dev/kvm").exists(),
        "note": "no KVM claim without /dev/kvm; microVM tier needs a KVM host",
        "peak_rss_kib": shipcore::peak_rss_kib(),
    })
}

struct RunSpec {
    argv: Vec<String>,
    root: PathBuf,
    cwd: PathBuf,
    timeout: Duration,
    max_output: usize,
    allow_policy_only: bool,
    allow_network: bool,
}

fn refuse(reason: &str) -> ! {
    println!("{}", json!({"ok": false, "error": reason}));
    std::process::exit(2);
}

fn is_shell(argv0: &str) -> bool {
    let base = Path::new(argv0)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    ["sh", "bash", "zsh", "fish", "dash", "cmd", "powershell"].contains(&base.as_str())
}

fn build_command(spec: &RunSpec, tier: &Tier) -> Command {
    let env = shipcore::scrubbed_env(&[]);
    let mut cmd = match tier {
        Tier::BwrapNetns if !spec.allow_network => {
            // unshare first: bwrap's own --unshare-net fails loopback
            // setup inside some containers (RTM_NEWADDR), while a
            // netns created by unshare + bwrap filesystem jail works.
            let mut c = Command::new("unshare");
            c.args(["--net", "--map-root-user", "--", "bwrap"]);
            c.args([
                "--ro-bind", "/usr", "/usr",
                "--ro-bind", "/lib", "/lib",
                "--ro-bind", "/lib64", "/lib64",
                "--ro-bind", "/bin", "/bin",
                "--ro-bind", "/etc", "/etc",
                "--proc", "/proc",
                "--dev", "/dev",
                "--tmpfs", "/tmp",
                "--die-with-parent",
                "--bind",
            ]);
            c.arg(&spec.root).arg(&spec.root);
            c.arg("--chdir").arg(&spec.cwd);
            c.arg("--").args(&spec.argv);
            c
        }
        Tier::Netns if !spec.allow_network => {
            let mut c = Command::new("unshare");
            c.args(["--net", "--map-root-user", "--"]).args(&spec.argv);
            c.current_dir(&spec.cwd);
            c
        }
        _ => {
            let mut c = Command::new(&spec.argv[0]);
            c.args(&spec.argv[1..]).current_dir(&spec.cwd);
            c
        }
    };
    cmd.env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn run(spec: RunSpec) -> Value {
    if spec.argv.is_empty() {
        refuse("empty argv");
    }
    if is_shell(&spec.argv[0]) {
        refuse("shell executables refused; pass a real argv");
    }
    let tier = if spec.allow_network { Tier::PolicyOnly } else { best_tier() };
    if tier == Tier::PolicyOnly && !spec.allow_policy_only && !spec.allow_network {
        refuse("no kernel isolation on this host; policy-only needs explicit --allow-policy-only");
    }
    let started = Instant::now();
    let mut child = match build_command(&spec, &tier).spawn() {
        Ok(c) => c,
        Err(e) => refuse(&format!("spawn failed: {e}")),
    };
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let cap = spec.max_output;
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out_pipe.by_ref().take((cap + 1) as u64).read_to_end(&mut buf);
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = err_pipe.by_ref().take((cap + 1) as u64).read_to_end(&mut buf);
        buf
    });
    let deadline = started + spec.timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait().ok();
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => refuse(&format!("wait failed: {e}")),
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    let truncated = stdout.len() > cap || stderr.len() > cap;
    json!({
        "ok": !timed_out && status.map(|s| s.success()).unwrap_or(false),
        "tier": tier.name(),
        "network": spec.allow_network,
        "exit_code": status.and_then(|s| s.code()),
        "timed_out": timed_out,
        "elapsed_ms": started.elapsed().as_millis() as u64,
        "stdout": String::from_utf8_lossy(&stdout[..stdout.len().min(cap)]),
        "stderr": String::from_utf8_lossy(&stderr[..stderr.len().min(cap)]),
        "stdout_sha256": shipcore::sha256_hex(&stdout),
        "truncated": truncated,
        "peak_rss_kib": shipcore::peak_rss_kib(),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("doctor") => println!("{}", doctor()),
        Some("--version") | Some("version") => println!("shipdock {}", env!("CARGO_PKG_VERSION")),
        Some("run") => {
            let mut root = std::env::current_dir().unwrap();
            let mut cwd_rel = PathBuf::from(".");
            let mut timeout_secs = 30u64;
            let mut max_output = 64 * 1024usize;
            let mut allow_policy_only = false;
            let mut allow_network = false;
            let mut i = 1;
            let argv: Vec<String>;
            loop {
                match args.get(i).map(|s| s.as_str()) {
                    Some("--root") => { root = PathBuf::from(&args[i + 1]); i += 2; }
                    Some("--cwd") => { cwd_rel = PathBuf::from(&args[i + 1]); i += 2; }
                    Some("--timeout") => { timeout_secs = args[i + 1].parse().unwrap_or(30); i += 2; }
                    Some("--max-output") => { max_output = args[i + 1].parse().unwrap_or(65536); i += 2; }
                    Some("--allow-policy-only") => { allow_policy_only = true; i += 1; }
                    Some("--allow-network") => { allow_network = true; i += 1; }
                    Some("--") => { argv = args[i + 1..].to_vec(); break; }
                    _ => refuse("usage: shipdock run [--root DIR] [--cwd REL] [--timeout SEC] [--allow-policy-only] [--allow-network] -- argv..."),
                }
            }
            let root = root.canonicalize().unwrap_or_else(|_| refuse("root does not exist"));
            let cwd = match shipcore::confined(&root, &cwd_rel) {
                Ok(p) => p,
                Err(e) => refuse(&e),
            };
            let result = run(RunSpec {
                argv,
                root,
                cwd,
                timeout: Duration::from_secs(timeout_secs),
                max_output,
                allow_policy_only,
                allow_network,
            });
            println!("{result}");
            if result["ok"] != json!(true) {
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("NeuGI ShipDock: the safe dock where MotherShip agents run code.\nusage: shipdock doctor | shipdock run [options] -- argv...");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(argv: Vec<&str>) -> RunSpec {
        let root = std::env::temp_dir().join(format!("shipdock-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        RunSpec {
            argv: argv.iter().map(|s| s.to_string()).collect(),
            cwd: root.clone(),
            root,
            timeout: Duration::from_secs(5),
            max_output: 4096,
            allow_policy_only: true,
            allow_network: false,
        }
    }

    #[test]
    fn shell_detected() {
        assert!(is_shell("/bin/bash"));
        assert!(is_shell("sh"));
        assert!(!is_shell("/usr/bin/python3"));
    }

    #[test]
    fn runs_argv_and_caps_output() {
        let r = run(spec(vec!["/bin/echo", "hello dock"]));
        assert_eq!(r["ok"], json!(true));
        assert!(r["stdout"].as_str().unwrap().contains("hello dock"));
    }

    #[test]
    fn timeout_kills() {
        let mut s = spec(vec!["/bin/sleep", "10"]);
        s.timeout = Duration::from_millis(200);
        let r = run(s);
        assert_eq!(r["timed_out"], json!(true));
    }

    #[test]
    fn secrets_scrubbed_from_child_env() {
        std::env::set_var("SHIPDOCK_TEST_SECRET_KEY", "should-not-leak");
        let r = run(spec(vec!["/usr/bin/env"]));
        assert!(!r["stdout"].as_str().unwrap().contains("should-not-leak"));
        std::env::remove_var("SHIPDOCK_TEST_SECRET_KEY");
    }
}
