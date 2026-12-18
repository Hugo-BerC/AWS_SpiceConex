//! End-to-end test host (ADR-0012). Builds the DEMO composition only (fakes, no network adapter,
//! no real process) and answers the closed command list over stdin and stdout, one JSON object per
//! line. It is not a listener and not part of any release artifact (examples are never bundled).
//!
//! Requests:  `{"id":1,"cmd":"select_context","args":{"profile":"demo","region":"us-east-1"}}`
//!            `{"id":2,"op":"info"}` and `{"id":3,"op":"close"}` (harness operations, not UI commands)
//! Responses: `{"id":1,"ok":<value>}` or `{"id":1,"err":<AppErrorDto>}`
//! Events:    `{"event":"run_state_changed","payload":<value>}` with the names and payloads that
//!            `shell.rs` emits. `{"event":"app_exit","payload":null}` stands for `app.exit(0)`.
//!
//! Refuses to start unless `SPICECONEX_DEMO=1` or `--demo` is given. Needs `--data-dir <absolute>`.
#![forbid(unsafe_code)]
use app::command_names::COMMAND_NAMES;
use app::demo::DEMO_PROFILE;
use app::dto::{AppErrorDto, SettingsInput, SigninProgressEvent, TunnelRequest};
use app::paths::DirEnv;
use app::startup::{build_state, demo_requested};
use app::state::AppState;
use serde_json::{json, Value};
use spice_core::error::AppError;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

type Reply = Result<Value, AppErrorDto>;

fn send(v: &Value) {
    let mut h = std::io::stdout().lock();
    let _ = writeln!(h, "{v}");
    let _ = h.flush();
}

fn event(name: &str, payload: impl serde::Serialize) {
    send(&json!({"event": name, "payload": payload}));
}

fn bad(text: &str) -> AppErrorDto {
    AppError::validation(text).into()
}

fn arg<T: serde::de::DeserializeOwned>(args: &Value, key: &str) -> Result<T, AppErrorDto> {
    let v = args.get(key).cloned().unwrap_or(Value::Null);
    serde_json::from_value(v).map_err(|_| bad(&format!("Invalid argument {key}")))
}

fn to_value<T: serde::Serialize>(v: T) -> Reply {
    serde_json::to_value(v).map_err(|_| bad("Cannot encode the result"))
}

/// Same behaviour as the handlers in `commands.rs`: forward to `AppState`, emit the same events.
async fn dispatch(state: &AppState, cmd: &str, args: &Value) -> Reply {
    match cmd {
        "list_profiles" => to_value(state.list_profiles().await?),
        "select_context" => {
            let (profile, region): (String, String) = (arg(args, "profile")?, arg(args, "region")?);
            let result = state.select_context(&profile, &region).await;
            event("context_changed", state.current_context());
            to_value(result?)
        }
        "sign_in" => {
            let profile: String = arg(args, "profile")?;
            event(
                "signin_progress",
                SigninProgressEvent {
                    state: "started".to_owned(),
                },
            );
            let result = state.sign_in(&profile).await;
            let end = match &result {
                Ok(()) => "finished",
                Err(e) if e.kind == "Cancelled" => "cancelled",
                Err(_) => "failed",
            };
            event(
                "signin_progress",
                SigninProgressEvent {
                    state: end.to_owned(),
                },
            );
            to_value(result?)
        }
        "load_fleet" => {
            let fleet = state.load_fleet(arg(args, "refresh")?).await?;
            if let Some(f) = &fleet {
                event("fleet_loaded", f);
            }
            to_value(fleet)
        }
        "open_session" => to_value(
            state
                .open_session(arg(args, "node_ids")?, arg(args, "reason")?)
                .await?,
        ),
        "open_tunnel" => {
            let request: TunnelRequest = arg(args, "request")?;
            to_value(state.open_tunnel(request).await?)
        }
        "confirm" => to_value(
            state
                .confirm(&arg::<String>(args, "confirmation_token")?)
                .await?,
        ),
        "stop" => to_value(state.stop(&arg::<String>(args, "run_id")?).await?),
        "stop_all" => {
            let quit: bool = arg(args, "quit")?;
            state.stop_all().await?;
            if quit {
                event("app_exit", Value::Null);
            }
            Ok(Value::Null)
        }
        "terminal_input" => to_value(state.terminal_input(
            &arg::<String>(args, "run_id")?,
            &arg::<String>(args, "data")?,
        )?),
        "terminal_resize" => to_value(state.terminal_resize(
            &arg::<String>(args, "run_id")?,
            arg(args, "rows")?,
            arg(args, "cols")?,
        )?),
        "list_favourites" => to_value(state.list_favourites()?),
        "save_favourite" => {
            let request: TunnelRequest = arg(args, "request")?;
            to_value(state.save_favourite(&arg::<String>(args, "name")?, request)?)
        }
        "delete_favourite" => to_value(state.delete_favourite(&arg::<String>(args, "name")?)?),
        "preflight" => to_value(state.preflight().await?),
        "get_settings" => to_value(state.get_settings()),
        "set_settings" => {
            let input: SettingsInput = arg(args, "input")?;
            to_value(state.set_settings(input).await?)
        }
        // The host returns the address instead of opening a browser.
        "open_tunnel_in_browser" => {
            to_value(state.tunnel_browser_url(&arg::<String>(args, "run_id")?)?)
        }
        "test_tunnel" => to_value(
            state
                .test_tunnel(&arg::<String>(args, "run_id")?, false)
                .await?,
        ),
        "verify_audit" => to_value(state.verify_audit().await?),
        "execute_mode_status" => to_value(state.execute_mode_status().await),
        "set_execute_mode" => to_value(state.set_execute_mode(arg(args, "on")?).await?),
        "plan_command" => to_value(state.plan_command(arg(args, "request")?).await?),
        "execute_plan" => to_value(state.execute_plan(&arg::<String>(args, "plan_id")?).await?),
        "poll_command" => to_value(state.poll_command(&arg::<String>(args, "run_id")?).await?),
        "get_invocation_output" => to_value(
            state
                .get_invocation_output(
                    &arg::<String>(args, "run_id")?,
                    &arg::<String>(args, "node_id")?,
                )
                .await?,
        ),
        "cancel_command" => to_value(
            state
                .cancel_command(&arg::<String>(args, "run_id")?, arg(args, "node_ids")?)
                .await?,
        ),
        "find_command" => to_value(state.find_command(&arg::<String>(args, "run_id")?).await?),
        "plan_connectivity_check" => {
            to_value(state.plan_connectivity_check(arg(args, "request")?).await?)
        }
        "get_connectivity_result" => to_value(
            state
                .get_connectivity_result(
                    &arg::<String>(args, "run_id")?,
                    &arg::<String>(args, "node_id")?,
                )
                .await?,
        ),
        "list_command_history" => {
            to_value(state.list_command_history(arg(args, "request")?).await?)
        }
        "get_command_history" => to_value(
            state
                .get_command_history(&arg::<String>(args, "command_id")?)
                .await?,
        ),
        "get_command_history_output" => to_value(
            state
                .get_command_history_output(
                    &arg::<String>(args, "command_id")?,
                    &arg::<String>(args, "node_id")?,
                )
                .await?,
        ),
        "list_volumes" => to_value(
            state
                .list_volumes(&arg::<String>(args, "instance_id")?)
                .await?,
        ),
        "get_audit_status" => to_value(state.audit_status()),
        "archive_audit_log" => to_value(state.archive_audit_log()?),
        "get_volume_sizing" => to_value(
            state
                .get_volume_sizing(&arg::<String>(args, "instance_id")?)
                .await?,
        ),
        "create_dashboard" => to_value(
            state
                .create_dashboard(&arg::<String>(args, "instance_id")?)
                .await?,
        ),
        "delete_dashboard" => to_value(
            state
                .delete_dashboard(&arg::<String>(args, "instance_id")?)
                .await?,
        ),
        "list_databases" => to_value(state.list_databases().await?),
        "list_dns_zones" => to_value(state.list_dns_zones().await?),
        "get_dns_zone_detail" => to_value(
            state
                .get_dns_zone_detail(
                    &arg::<String>(args, "zone_id")?,
                    arg::<bool>(args, "private")?,
                )
                .await?,
        ),
        "get_instance_detail" => to_value(
            state
                .get_instance_detail(
                    &arg::<String>(args, "instance_id")?,
                    &arg::<String>(args, "section")?,
                )
                .await?,
        ),
        "get_instance_recommendations" => to_value(
            state
                .get_instance_recommendations(&arg::<String>(args, "instance_id")?)
                .await?,
        ),
        "preview_dashboard" => to_value(
            state
                .preview_dashboard(&arg::<String>(args, "instance_id")?)
                .await?,
        ),
        "list_cloudfront_distributions" => to_value(state.list_cloudfront_distributions().await?),
        "list_acm_certificates" => to_value(
            state
                .list_acm_certificates(arg::<bool>(args, "include_us_east_1")?)
                .await?,
        ),
        "get_acm_certificate" => to_value(
            state
                .get_acm_certificate(
                    &arg::<String>(args, "region")?,
                    &arg::<String>(args, "arn")?,
                )
                .await?,
        ),
        "set_collapsed_groups" => {
            to_value(state.set_collapsed_groups(&arg::<Vec<String>>(args, "groups")?)?)
        }
        "command_list_documents" => to_value(
            state
                .command_list_documents(
                    &arg::<String>(args, "owner")?,
                    &arg::<String>(args, "search")?,
                    arg::<Option<String>>(args, "next_token")?.as_deref(),
                )
                .await?,
        ),
        "command_describe_document" => to_value(
            state
                .command_describe_document(
                    &arg::<String>(args, "name")?,
                    &arg::<String>(args, "version")?,
                )
                .await?,
        ),
        "plan_document" => to_value(state.plan_document(arg(args, "request")?).await?),
        "plan_patch_baseline" => to_value(state.plan_patch_baseline(arg(args, "request")?).await?),
        "list_dns_regional" => to_value(state.list_dns_regional().await?),
        "list_ecs_clusters" => to_value(state.list_ecs_clusters().await?),
        "list_ecs_services" => to_value(
            state
                .list_ecs_services(&arg::<String>(args, "cluster")?)
                .await?,
        ),
        "list_ecs_tasks" => to_value(
            state
                .list_ecs_tasks(
                    &arg::<String>(args, "cluster")?,
                    &arg::<String>(args, "service")?,
                )
                .await?,
        ),
        "list_eks_clusters" => to_value(state.list_eks_clusters().await?),
        "get_eks_detail" => to_value(
            state
                .get_eks_detail(&arg::<String>(args, "cluster")?)
                .await?,
        ),
        "inventory_select_context" => to_value(
            state
                .inventory_select_context(
                    &arg::<String>(args, "profile")?,
                    &arg::<String>(args, "region")?,
                )
                .await?,
        ),
        "inventory_list_aggregators" => to_value(state.inventory_list_aggregators().await?),
        "inventory_counts" => to_value(
            state
                .inventory_counts(
                    &arg::<String>(args, "aggregator")?,
                    &arg::<String>(args, "group_by")?,
                    arg::<Option<String>>(args, "resource_type")?.as_deref(),
                    arg::<Option<String>>(args, "account_id")?.as_deref(),
                )
                .await?,
        ),
        "inventory_run" => to_value(state.inventory_run(&arg(args, "request")?).await?),
        "inventory_more" => to_value(
            state
                .inventory_more(&arg::<Vec<String>>(args, "fields")?)
                .await?,
        ),
        "inventory_activate" => to_value(state.inventory_activate(
            arg::<u32>(args, "id")?,
            &arg::<Vec<String>>(args, "fields")?,
        )?),
        "inventory_view" => to_value(state.inventory_view(&arg::<Vec<String>>(args, "fields")?)?),
        "inventory_get_item" => to_value(state.inventory_get_item(arg(args, "index")?).await?),
        "automation_list_documents" => to_value(
            state
                .automation_list_documents(
                    &arg::<String>(args, "owner")?,
                    &arg::<String>(args, "search")?,
                    arg::<Option<String>>(args, "next_token")?.as_deref(),
                )
                .await?,
        ),
        "automation_describe_document" => to_value(
            state
                .automation_describe_document(
                    &arg::<String>(args, "name")?,
                    &arg::<String>(args, "version")?,
                )
                .await?,
        ),
        "automation_plan" => to_value(state.automation_plan(arg(args, "request")?).await?),
        "automation_execute" => to_value(
            state
                .automation_execute(&arg::<String>(args, "plan_id")?)
                .await?,
        ),
        "automation_poll" => to_value(
            state
                .automation_poll(&arg::<String>(args, "execution_id")?)
                .await?,
        ),
        "automation_list_executions" => to_value(
            state
                .automation_list_executions(arg(args, "request")?)
                .await?,
        ),
        "automation_stop" => to_value(
            state
                .automation_stop(&arg::<String>(args, "execution_id")?)
                .await?,
        ),
        "get_diagnostics" => to_value(
            state
                .get_diagnostics(&arg::<String>(args, "profile")?)
                .await?,
        ),
        "log_picker" => to_value(state.log_picker(
            &arg::<String>(args, "screen")?,
            &arg::<String>(args, "origin")?,
            arg::<u32>(args, "total")?,
            arg::<u32>(args, "managed")?,
            arg::<u32>(args, "selectable")?,
        )?),
        "list_dynamodb_tables" => to_value(state.list_dynamodb_tables().await?),
        "get_dynamodb_table" => to_value(
            state
                .get_dynamodb_table(&arg::<String>(args, "name")?)
                .await?,
        ),
        "list_s3_buckets" => to_value(state.list_s3_buckets().await?),
        "get_s3_bucket" => to_value(
            state
                .get_s3_bucket(
                    &arg::<String>(args, "name")?,
                    arg::<Option<String>>(args, "region")?.as_deref(),
                )
                .await?,
        ),
        "list_ebs_volumes" => to_value(state.list_ebs_volumes().await?),
        "create_volume_dashboard" => to_value(
            state
                .create_volume_dashboard(
                    &arg::<Vec<String>>(args, "volume_ids")?,
                    arg::<Option<String>>(args, "label")?.as_deref(),
                    arg::<Option<u32>>(args, "part")?,
                )
                .await?,
        ),
        "preview_volume_dashboard" => to_value(
            state
                .preview_volume_dashboard(
                    &arg::<Vec<String>>(args, "volume_ids")?,
                    arg::<Option<String>>(args, "label")?.as_deref(),
                    arg::<Option<u32>>(args, "part")?,
                )
                .await?,
        ),
        "get_metrics" => to_value(state.get_metrics(arg(args, "request")?).await?),
        "read_log" => to_value(state.read_log(arg::<u32>(args, "after")?)),
        "profile_region" => to_value(
            state
                .profile_region(&arg::<String>(args, "profile")?)
                .await?,
        ),
        "config_discover" => to_value(
            state
                .config_discover(
                    &arg(args, "input")?,
                    arg::<Option<String>>(args, "manual_accounts")?.as_deref(),
                )
                .await?,
        ),
        "config_preview" => to_value(
            state
                .config_preview(&arg(args, "input")?, arg(args, "include_inactive")?)
                .await?,
        ),
        "config_write" => to_value(
            state
                .config_write(&arg::<Vec<String>>(args, "names")?)
                .await?,
        ),
        "config_cancel" => to_value(state.config_cancel()?),
        "list_storage" => to_value(state.list_storage().await?),
        "get_storage_detail" => to_value(
            state
                .get_storage_detail(
                    &arg::<String>(args, "service")?,
                    &arg::<String>(args, "fs_id")?,
                    &arg::<String>(args, "fs_type")?,
                )
                .await?,
        ),
        "import_disk_csv" => to_value(state.import_disk_csv(&arg::<String>(args, "text")?)?),
        "diagnose_node" => to_value(state.diagnose_node(&arg::<String>(args, "node_id")?)?),
        _ => Err(bad("Unknown command")),
    }
}

fn handle(state: &AppState, data_dir: &std::path::Path, rt: &tokio::runtime::Runtime, line: &str) {
    let Ok(req) = serde_json::from_str::<Value>(line) else {
        send(&json!({"id": Value::Null, "err": bad("Malformed request")}));
        return;
    };
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let reply: Reply = if let Some(op) = req.get("op").and_then(Value::as_str) {
        match op {
            "info" => Ok(json!({
                "demo": state.is_demo(),
                "data_dir": data_dir.display().to_string(),
                "commands": COMMAND_NAMES.as_slice(),
            })),
            "close" => {
                // What `shell.rs` does on a close request while runs exist.
                let running = state.running();
                if !running.is_empty() {
                    event("quit_requested", &running);
                } else {
                    event("app_exit", Value::Null);
                }
                to_value(running.len())
            }
            _ => Err(bad("Unknown operation")),
        }
    } else {
        match req.get("cmd").and_then(Value::as_str) {
            // Only the closed list is accepted, whatever the caller sends.
            Some(cmd) if COMMAND_NAMES.contains(&cmd) => {
                let args = req.get("args").cloned().unwrap_or(Value::Null);
                rt.block_on(dispatch(state, cmd, &args))
            }
            _ => Err(bad("Unknown command")),
        }
    };
    match reply {
        Ok(v) => send(&json!({"id": id, "ok": v})),
        Err(e) => send(&json!({"id": id, "err": e})),
    }
}

fn pump(state: &AppState, rt: &tokio::runtime::Runtime) {
    let tick = rt.block_on(state.tick());
    for t in tick.terminal {
        event("terminal_data", t);
    }
    if let Some(runs) = tick.runs {
        event("run_state_changed", runs);
    }
    for w in tick.warnings {
        event("warning", w);
    }
}

fn data_dir_arg() -> Option<PathBuf> {
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == "--data-dir" {
            return it.next().map(PathBuf::from).filter(|p| p.is_absolute());
        }
    }
    None
}

fn fail(text: &str) -> ! {
    let _ = writeln!(std::io::stderr(), "e2e_host: {text}");
    std::process::exit(2);
}

/// `dispatch` keeps the future of every command in one frame, and a debug build does not overlap
/// those locals, so the 1 MiB main-thread stack of Windows is too small once the command list
/// grows. The host runs on a thread with a stack that leaves room.
fn main() {
    let host = std::thread::Builder::new()
        .name("e2e-host".to_owned())
        .stack_size(64 * 1024 * 1024)
        .spawn(run);
    match host.map(std::thread::JoinHandle::join) {
        Ok(Ok(())) => {}
        Ok(Err(_)) => fail("the host thread panicked"),
        Err(e) => fail(&format!("cannot start the host thread: {e}")),
    }
}
fn run() {
    if !(demo_requested() || std::env::args().any(|a| a == "--demo")) {
        fail("refusing to start without SPICECONEX_DEMO=1 or --demo (demo composition only)");
    }
    let Some(data_dir) = data_dir_arg() else {
        fail("--data-dir <absolute path> is required");
    };
    let state = match build_state(true, &data_dir, &DirEnv::from_process()) {
        Ok(s) if s.is_demo() => s,
        Ok(_) => fail("the demo composition was not selected"),
        Err(e) => fail(&format!("cannot build the demo state: {e}")),
    };
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => fail(&format!("cannot start the runtime: {e}")),
    };
    rt.block_on(state.startup_preflight());
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    event("ready", json!({"profile": DEMO_PROFILE}));
    loop {
        loop {
            match rx.try_recv() {
                Ok(line) => handle(&state, &data_dir, &rt, &line),
                Err(mpsc::TryRecvError::Empty) => break,
                // The driver closed stdin: stop the runs and leave.
                Err(mpsc::TryRecvError::Disconnected) => {
                    let _ = rt.block_on(state.stop_all());
                    return;
                }
            }
        }
        pump(&state, &rt);
        // Lets tasks spawned by the services make progress between polls.
        rt.block_on(async { tokio::time::sleep(Duration::from_millis(50)).await });
    }
}
