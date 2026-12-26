//! Hand-rolled `std`-only CLI argument parser and thin dispatcher over the `vn-tools` library API.
//!
//! # Exit Codes
//! - [`EXIT_SUCCESS`] (`0`): Command succeeded (warnings allowed).
//! - [`EXIT_VALIDATION_FAILURE`] (`1`): Validation, compilation, or playthrough expectation failure.
//! - [`EXIT_USAGE_OR_IO`] (`2`): Invalid CLI arguments or filesystem I/O failure.

use std::path::PathBuf;

use crate::assets::write_atomic_bytes;
use crate::compile::{compile_project, pack_assets_archive, validate_project};
use crate::error::ToolError;
use crate::json::{write_json_hash, write_json_str};
use crate::play::{run_playthrough, run_playthrough_update_hashes};
use crate::voice::export_voice_csv;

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
    /// `vn-tools compile <project_dir> [--out <report_path>] [--bundle <vnbundle_path>] [--json]`
    Compile {
        /// Project directory path.
        project_dir: PathBuf,
        /// Optional path to write the deterministic bundle report JSON atomically.
        out: Option<PathBuf>,
        /// Optional path to write the deterministic binary `.vnbundle` file atomically.
        bundle: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        json: bool,
    },
    /// `vn-tools pack <project_dir> [--out <manifest_path>] [--archive <vnpak_path>] [--json]`
    Pack {
        /// Project directory path.
        project_dir: PathBuf,
        /// Optional path to write the deterministic asset manifest JSON atomically.
        out: Option<PathBuf>,
        /// Optional path to write the deterministic indexed `.vnpak` archive atomically.
        archive: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        json: bool,
    },
    /// `vn-tools play <project_dir> --script <script_path> [--out <trace_path>] [--update-hashes] [--json]`
    Play {
        /// Project directory path.
        project_dir: PathBuf,
        /// Path to the JSON playthrough script.
        script: PathBuf,
        /// Optional path to write the deterministic trace JSON atomically.
        out: Option<PathBuf>,
        /// Update stale `expect.state_hash` values in the script JSON atomically when all other checks pass.
        update_hashes: bool,
        /// Emit machine-readable JSON output.
        json: bool,
    },
    /// `vn-tools voice-export <project_dir> [--locale <loc>] [--out <csv_path>] [--json]`
    VoiceExport {
        /// Project directory path.
        project_dir: PathBuf,
        /// Optional target locale (defaults to `project.json#default_locale`).
        locale: Option<String>,
        /// Optional path to write the UTF-8 RFC 4180 CSV atomically.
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
    let mut update_hashes = false;
    let mut out: Option<PathBuf> = None;
    let mut bundle: Option<PathBuf> = None;
    let mut archive: Option<PathBuf> = None;
    let mut script: Option<PathBuf> = None;
    let mut locale: Option<String> = None;
    let mut positionals: Vec<String> = Vec::new();

    let mut i = 1;
    while i < tokens.len() {
        match tokens[i].as_str() {
            "--json" => {
                json = true;
                i += 1;
            }
            "--update-hashes" => {
                update_hashes = true;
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
            "--bundle" => {
                let Some(val) = tokens.get(i + 1) else {
                    return Err(ToolError::Usage {
                        message: "missing value after `--bundle`".to_string(),
                    });
                };
                bundle = Some(PathBuf::from(val));
                i += 2;
            }
            "--archive" => {
                let Some(val) = tokens.get(i + 1) else {
                    return Err(ToolError::Usage {
                        message: "missing value after `--archive`".to_string(),
                    });
                };
                archive = Some(PathBuf::from(val));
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
            "--locale" => {
                let Some(val) = tokens.get(i + 1) else {
                    return Err(ToolError::Usage {
                        message: "missing value after `--locale`".to_string(),
                    });
                };
                locale = Some(val.clone());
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
            if out.is_some()
                || bundle.is_some()
                || archive.is_some()
                || script.is_some()
                || locale.is_some()
                || update_hashes
            {
                return Err(ToolError::Usage {
                    message: "`validate` does not accept `--out`, `--bundle`, `--archive`, `--script`, `--locale`, or `--update-hashes`".to_string(),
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
            if archive.is_some() || script.is_some() || locale.is_some() || update_hashes {
                return Err(ToolError::Usage {
                    message: "`compile` does not accept `--archive`, `--script`, `--locale`, or `--update-hashes`".to_string(),
                });
            }
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools compile <project_dir> [--out <path>] [--bundle <path>] [--json]`"
                        .to_string(),
                });
            }
            Ok(CliCommand::Compile {
                project_dir: PathBuf::from(&positionals[0]),
                out,
                bundle,
                json,
            })
        }
        "pack" => {
            if bundle.is_some() || script.is_some() || locale.is_some() || update_hashes {
                return Err(ToolError::Usage {
                    message: "`pack` does not accept `--bundle`, `--script`, `--locale`, or `--update-hashes`"
                        .to_string(),
                });
            }
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools pack <project_dir> [--out <path>] [--archive <path>] [--json]`"
                        .to_string(),
                });
            }
            Ok(CliCommand::Pack {
                project_dir: PathBuf::from(&positionals[0]),
                out,
                archive,
                json,
            })
        }
        "play" => {
            if bundle.is_some() || archive.is_some() || locale.is_some() {
                return Err(ToolError::Usage {
                    message: "`play` does not accept `--bundle`, `--archive`, or `--locale`"
                        .to_string(),
                });
            }
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools play <project_dir> --script <script> [--out <path>] [--update-hashes] [--json]`"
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
                update_hashes,
                json,
            })
        }
        "voice-export" => {
            if bundle.is_some() || archive.is_some() || script.is_some() || update_hashes {
                return Err(ToolError::Usage {
                    message: "`voice-export` does not accept `--bundle`, `--archive`, `--script`, or `--update-hashes`"
                        .to_string(),
                });
            }
            if positionals.len() != 1 {
                return Err(ToolError::Usage {
                    message: "expected `vn-tools voice-export <project_dir> [--locale <loc>] [--out <path>] [--json]`"
                        .to_string(),
                });
            }
            Ok(CliCommand::VoiceExport {
                project_dir: PathBuf::from(&positionals[0]),
                locale,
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
    "usage: vn-tools <validate|compile|pack|play|voice-export> <project_dir> [--script <path>] [--locale <loc>] [--out <path>] [--bundle <path>] [--archive <path>] [--update-hashes] [--json]"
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
            bundle,
            json,
        } => match compile_project(project_dir) {
            Ok(compiled) => {
                let report_json = compiled.report.to_json();
                if let Some(out_path) = out {
                    if let Err(err) = write_atomic_bytes(out_path, report_json.as_bytes()) {
                        return format_error_outcome(err, *json);
                    }
                }
                let bundle_summary = if let Some(bundle_path) = bundle {
                    match compiled.write_bundle(bundle_path) {
                        Ok(summary) => Some(summary),
                        Err(err) => return format_error_outcome(err, *json),
                    }
                } else {
                    None
                };
                if *json {
                    let mut s = String::new();
                    s.push_str("{\"ok\":true,\"report\":");
                    s.push_str(&report_json);
                    if let Some(ref b) = bundle_summary {
                        s.push_str(",\"bundle\":{\"bytes\":");
                        s.push_str(&b.total_bytes.to_string());
                        s.push_str(",\"checksum\":");
                        write_json_hash(&mut s, b.checksum);
                        s.push('}');
                    }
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
                        "compiled `{}`: bundle_hash=0x{:016x} nodes={} actors={} locations={} items={} assets={} ({} warning(s))",
                        compiled.report.game_id,
                        compiled.report.bundle_hash,
                        compiled.report.node_count,
                        compiled.report.actor_count,
                        compiled.report.location_count,
                        compiled.report.item_count,
                        compiled.report.asset_count,
                        compiled.warnings.warning_count()
                    ));
                    if let Some(ref b) = bundle_summary {
                        s.push_str(&format!(
                            " [vnbundle={} byte(s), checksum=0x{:016x}]",
                            b.total_bytes, b.checksum
                        ));
                    }
                    s.push('\n');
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
            archive,
            json,
        } => match pack_assets_archive(project_dir, out.as_deref(), archive.as_deref()) {
            Ok(packed) => {
                if *json {
                    let mut s = String::new();
                    s.push_str("{\"ok\":true,\"manifest\":");
                    s.push_str(&packed.manifest.to_json());
                    if let Some(ref a) = packed.archive {
                        s.push_str(",\"archive\":{\"entries\":");
                        s.push_str(&a.entry_count.to_string());
                        s.push_str(",\"bytes\":");
                        s.push_str(&a.total_bytes.to_string());
                        s.push_str(",\"checksum\":");
                        write_json_hash(&mut s, a.archive_checksum);
                        s.push('}');
                    }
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
                        "packed {} asset(s), {} total byte(s), {} decoded RAM byte(s), manifest_hash=0x{:016x}",
                        packed.manifest.assets.len(),
                        packed.manifest.total_bytes,
                        packed.manifest.total_decoded_ram_bytes,
                        packed.manifest.manifest_hash
                    ));
                    if let Some(ref a) = packed.archive {
                        s.push_str(&format!(
                            " [vnpak={} entry(s), {} byte(s), checksum=0x{:016x}]",
                            a.entry_count, a.total_bytes, a.archive_checksum
                        ));
                    }
                    s.push('\n');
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
            update_hashes,
            json,
        } => {
            let result = if *update_hashes {
                run_playthrough_update_hashes(project_dir, script)
            } else {
                run_playthrough(project_dir, script)
            };
            match result {
                Ok(trace) => {
                    let trace_json = trace.to_json();
                    if let Some(out_path) = out {
                        if let Err(err) = write_atomic_bytes(out_path, trace_json.as_bytes()) {
                            return format_error_outcome(err, *json);
                        }
                    }
                    if *json {
                        let mut s = String::new();
                        s.push_str("{\"ok\":true,\"hashes_updated\":");
                        s.push_str(if *update_hashes { "true" } else { "false" });
                        s.push_str(",\"trace\":");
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
                                "playthrough `{}` (seed={}): {} step(s), final_state_hash=0x{:016x}{}\n",
                                trace.game_id,
                                trace.seed,
                                trace.steps.len(),
                                trace.final_state_hash,
                                if *update_hashes {
                                    " (hashes updated)"
                                } else {
                                    ""
                                }
                            ),
                            stderr: String::new(),
                        }
                    }
                }
                Err(err) => format_error_outcome(err, *json),
            }
        }
        CliCommand::VoiceExport {
            project_dir,
            locale,
            out,
            json,
        } => match export_voice_csv(project_dir, locale.as_deref()) {
            Ok(report) => {
                if let Some(out_path) = out {
                    if let Err(err) = write_atomic_bytes(out_path, report.csv.as_bytes()) {
                        return format_error_outcome(err, *json);
                    }
                }
                if *json {
                    let mut s = String::new();
                    s.push_str("{\"ok\":true,\"report\":");
                    s.push_str(&report.to_json());
                    s.push_str("}\n");
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: s,
                        stderr: String::new(),
                    }
                } else if out.is_some() {
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: format!(
                            "exported {} voice line(s) for locale `{}` ({} voiced, {} unvoiced)\n",
                            report.total_lines,
                            report.locale,
                            report.voiced_lines,
                            report.unvoiced_lines
                        ),
                        stderr: String::new(),
                    }
                } else {
                    CliOutcome {
                        exit_code: EXIT_SUCCESS,
                        stdout: report.csv,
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
        ToolError::Bundle {
            source: vn_bundle::BundleError::Io { .. },
        } => EXIT_USAGE_OR_IO,
        ToolError::Diagnostics(_) | ToolError::Runtime { .. } | ToolError::Bundle { .. } => {
            EXIT_VALIDATION_FAILURE
        }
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
