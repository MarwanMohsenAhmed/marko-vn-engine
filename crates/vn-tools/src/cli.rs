//! Hand-rolled `std`-only CLI argument parser and thin dispatcher over the `vn-tools` library API.
//!
//! # Exit Codes
//! - [`EXIT_SUCCESS`] (`0`): Command succeeded (warnings allowed).
//! - [`EXIT_VALIDATION_FAILURE`] (`1`): Validation, compilation, or playthrough expectation failure.
//! - [`EXIT_USAGE_OR_IO`] (`2`): Invalid CLI arguments or filesystem I/O failure.

use std::path::PathBuf;

use crate::assets::write_atomic_bytes;
use crate::compile::{compile_project, pack_assets, validate_project};
use crate::error::ToolError;
use crate::json::write_json_str;
use crate::play::run_playthrough;

/// Exit code for success (warnings permitted).
pub const EXIT_SUCCESS: i32 = 0;

/// Exit code for validation, compilation, runtime, or playthrough expectation failure.
pub const EXIT_VALIDATION_FAILURE: i32 = 1;

/// Exit code for invalid CLI usage or I/O errors.
pub const EXIT_USAGE_OR_IO: i32 = 2;

/// Parsed CLI subcommand and flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    /// `vn-tools validate <project_dir> [--json]`
    Validate {
        /// Project directory path.
        project_dir: PathBuf,
        /// Emit machine-readable JSON output.
        json: bool,
    },
    /// `vn-tools compile <project_dir> [--out <report_path>] [--json]`
    Compile {
        /// Project directory path.
        project_dir: PathBuf,
        /// Optional path to write the deterministic bundle report JSON atomically.
        out: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        json: bool,
    },
    /// `vn-tools pack <project_dir> [--out <manifest_path>] [--json]`
    Pack {
        /// Project directory path.
        project_dir: PathBuf,
        /// Optional path to write the deterministic asset manifest JSON atomically.
        out: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        json: bool,
    },
    /// `vn-tools play <project_dir> --script <script_path> [--out <trace_path>] [--json]`
    Play {
        /// Project directory path.
        project_dir: PathBuf,
        /// Path to the JSON playthrough script.
        script: PathBuf,
        /// Optional path to write the deterministic trace JSON atomically.
        out: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        json: bool,
    },
}

/// Structured output returned by [`execute_cli`] (testable without spawning a subprocess).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOutcome {
    /// Process exit code (`0`, `1`, or `2`).
    pub exit_code: i32,
    /// Text written to stdout.
    pub stdout: String,
    /// Text written to stderr.
    pub stderr: String,
}

/// Parses CLI arguments (excluding `argv[0]`) into a [`CliCommand`].
pub fn parse_args<I, S>(args: I) -> Result<CliCommand, ToolError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let tokens: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    if tokens.is_empty() {
        return Err(ToolError::Usage {
            message: usage_text(),
        });
    }
    let sub = tokens[0].as_str();
    let mut json = false;
    let mut out: Option<PathBuf> = None;
    let mut script: Option<PathBuf> = None;
    let mut positionals: Vec<String> = Vec::new();

    let mut i = 1;
    while i < tokens.len() {
        match tokens[i].as_str() {
            "--json" => {
                json = true;
                i += 1;
            }
            "--out" => {
                let Some(val) = tokens.get(i + 1) else {
                    return Err(ToolError::Usage {
                        message: "missing value after `--out`".to_string(),
                    });
                };
                out = Some(PathBuf::from(val));
                i += 2;
            }
            "--script" => {
                let Some(val) = tokens.get(i + 1) else {
                    return Err(ToolError::Usage {
                        message: "missing value after `--script`".to_string(),
                    });
                };
                script = Some(PathBuf::from(val));
                i += 2;
            }
            flag if flag.starts_with('-') => {
                return Err(ToolError::Usage {
                    message: format!("unknown flag `{flag}`"),
                });
            }
            pos => {
                positionals.push(pos.to_string());
                i += 1;
            }
        }
    }

    match sub {
        "validate" => {
            if out.is_some() || script.is_some() {
                return Err(ToolError::Usage {
                    message: "`validate` does not accept `--out` or `--script`".to_string(),
                });
            }
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools validate <project_dir> [--json]`".to_string(),
                });
            }
            Ok(CliCommand::Validate {
                project_dir: PathBuf::from(&positionals[0]),
                json,
            })
        }
        "compile" => {
            if script.is_some() {
                return Err(ToolError::Usage {
                    message: "`compile` does not accept `--script`".to_string(),
                });
            }
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools compile <project_dir> [--out <path>] [--json]`"
                        .to_string(),
                });
            }
            Ok(CliCommand::Compile {
                project_dir: PathBuf::from(&positionals[0]),
                out,
                json,
            })
        }
        "pack" => {
            if script.is_some() {
                return Err(ToolError::Usage {
                    message: "`pack` does not accept `--script`".to_string(),
                });
            }
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools pack <project_dir> [--out <path>] [--json]`"
                        .to_string(),
                });
            }
            Ok(CliCommand::Pack {
                project_dir: PathBuf::from(&positionals[0]),
                out,
                json,
            })
        }
        "play" => {
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools play <project_dir> --script <script> [--out <path>] [--json]`"
                        .to_string(),
                });
            }
            let Some(script_path) = script else {
                return Err(ToolError::Usage {
                    message: "`play` requires `--script <script_path>`".to_string(),
                });
            };
            Ok(CliCommand::Play {
                project_dir: PathBuf::from(&positionals[0]),
                script: script_path,
                out,
                json,
            })
        }
        other => Err(ToolError::Usage {
            message: format!("unknown subcommand `{other}`. {}", usage_text()),
        }),
    }
}

fn usage_text() -> String {
    "usage: vn-tools <validate|compile|pack|play> <project_dir> [--script <path>] [--out <path>] [--json]"
        .to_string()
}

/// Parses arguments and executes the corresponding command, returning a [`CliOutcome`].
#[must_use]
pub fn run_from_args<I, S>(args: I) -> CliOutcome
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let raw_args: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let wants_json = raw_args.iter().any(|a| a == "--json");
    match parse_args(&raw_args) {
        Ok(cmd) => execute_cli(&cmd),
        Err(err) => format_error_outcome(err, wants_json),
    }
}

/// Executes a parsed [`CliCommand`].
#[must_use]
pub fn execute_cli(cmd: &CliCommand) -> CliOutcome {
    match cmd {
        CliCommand::Validate { project_dir, json } => {
            let diags = validate_project(project_dir);
            let ok = !diags.has_errors();
            let exit_code = if ok {
                EXIT_SUCCESS
            } else {
                EXIT_VALIDATION_FAILURE
            };
            if *json {
                let mut out = String::new();
                out.push_str("{\"ok\":");
                out.push_str(if ok { "true" } else { "false" });
                out.push_str(",\"error_count\":");
                out.push_str(&diags.error_count().to_string());
                out.push_str(",\"warning_count\":");
                out.push_str(&diags.warning_count().to_string());
                out.push_str(",\"diagnostics\":");
                out.push_str(&diags.to_json_array());
                out.push_str("}\n");
                CliOutcome {
                    exit_code,
                    stdout: out,
                    stderr: String::new(),
                }
            } else {
                let mut text = diags.to_human_string();
                text.push_str(&format!(
                    "validate: {} ({} error(s), {} warning(s))\n",
                    if ok { "OK" } else { "FAILED" },
                    diags.error_count(),
                    diags.warning_count()
                ));
                if ok {
                    CliOutcome {
                        exit_code,
                        stdout: text,
                        stderr: String::new(),
                    }
                } else {
                    CliOutcome {
                        exit_code,
                        stdout: String::new(),
                        stderr: text,
                    }
                }
            }
        }
        CliCommand::Compile {
            project_dir,
            out,
            json,
        } => match compile_project(project_dir) {
            Ok(compiled) => {
                let report_json = compiled.report.to_json();
                if let Some(out_path) = out {
                    if let Err(err) = write_atomic_bytes(out_path, report_json.as_bytes()) {
                        return format_error_outcome(err, *json);
                    }
                }
                if *json {
                    let mut s = String::new();
                    s.push_str("{\"ok\":true,\"report\":");
                    s.push_str(&report_json);
                    s.push_str(",\"warnings\":");
                    s.push_str(&compiled.warnings.to_json_array());
                    s.push_str("}\n");
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: s,
                        stderr: String::new(),
                    }
                } else {
                    let mut s = compiled.warnings.to_human_string();
                    s.push_str(&format!(
                        "compiled `{}`: bundle_hash=0x{:016x} nodes={} actors={} locations={} items={} assets={} ({} warning(s))\n",
                        compiled.report.game_id,
                        compiled.report.bundle_hash,
                        compiled.report.node_count,
                        compiled.report.actor_count,
                        compiled.report.location_count,
                        compiled.report.item_count,
                        compiled.report.asset_count,
                        compiled.warnings.warning_count()
                    ));
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: s,
                        stderr: String::new(),
                    }
                }
            }
            Err(diags) => format_error_outcome(ToolError::Diagnostics(diags), *json),
        },
        CliCommand::Pack {
            project_dir,
            out,
            json,
        } => match pack_assets(project_dir, out.as_deref()) {
            Ok(packed) => {
                if *json {
                    let mut s = String::new();
                    s.push_str("{\"ok\":true,\"manifest\":");
                    s.push_str(&packed.manifest.to_json());
                    s.push_str(",\"warnings\":");
                    s.push_str(&packed.warnings.to_json_array());
                    s.push_str("}\n");
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: s,
                        stderr: String::new(),
                    }
                } else {
                    let mut s = packed.warnings.to_human_string();
                    s.push_str(&format!(
                        "packed {} asset(s), {} total byte(s), manifest_hash=0x{:016x}\n",
                        packed.manifest.assets.len(),
                        packed.manifest.total_bytes,
                        packed.manifest.manifest_hash
                    ));
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: s,
                        stderr: String::new(),
                    }
                }
            }
            Err(err) => format_error_outcome(err, *json),
        },
        CliCommand::Play {
            project_dir,
            script,
            out,
            json,
        } => match run_playthrough(project_dir, script) {
            Ok(trace) => {
                let trace_json = trace.to_json();
                if let Some(out_path) = out {
                    if let Err(err) = write_atomic_bytes(out_path, trace_json.as_bytes()) {
                        return format_error_outcome(err, *json);
                    }
                }
                if *json {
                    let mut s = String::new();
                    s.push_str("{\"ok\":true,\"trace\":");
                    s.push_str(&trace_json);
                    s.push_str("}\n");
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: s,
                        stderr: String::new(),
                    }
                } else {
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: format!(
                            "playthrough `{}` (seed={}): {} step(s), final_state_hash=0x{:016x}\n",
                            trace.game_id,
                            trace.seed,
                            trace.steps.len(),
                            trace.final_state_hash
                        ),
                        stderr: String::new(),
                    }
                }
            }
            Err(err) => format_error_outcome(err, *json),
        },
    }
}

fn format_error_outcome(err: ToolError, json: bool) -> CliOutcome {
    let exit_code = match &err {
        ToolError::Usage { .. } | ToolError::Io { .. } | ToolError::Save { .. } => EXIT_USAGE_OR_IO,
        ToolError::Diagnostics(_) | ToolError::Runtime { .. } => EXIT_VALIDATION_FAILURE,
    };

    if json {
        let mut s = String::new();
        s.push_str("{\"ok\":false,\"exit_code\":");
        s.push_str(&exit_code.to_string());
        match &err {
            ToolError::Diagnostics(diags) => {
                s.push_str(",\"error_count\":");
                s.push_str(&diags.error_count().to_string());
                s.push_str(",\"warning_count\":");
                s.push_str(&diags.warning_count().to_string());
                s.push_str(",\"diagnostics\":");
                s.push_str(&diags.to_json_array());
            }
            other => {
                s.push_str(",\"error\":");
                write_json_str(&mut s, &other.to_string());
            }
        }
        s.push_str("}\n");
        CliOutcome {
            exit_code,
            stdout: s,
            stderr: String::new(),
        }
    } else {
        let msg = match &err {
            ToolError::Diagnostics(diags) => diags.to_human_string(),
            other => format!("{other}\n"),
        };
        CliOutcome {
            exit_code,
            stdout: String::new(),
            stderr: msg,
        }
    }
}
