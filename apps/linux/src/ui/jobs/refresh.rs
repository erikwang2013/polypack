//! 体检、目标目录、CLI 版本与配置校验的异步刷新：工程代次 + 请求序号丢弃过期回调。

use crate::doctor::DoctorReport;
use crate::project::validate_config;
use crate::targets::TargetsCatalog;
use crate::ui::save_gate::{Freshness, RequestStamp, freshness};
use crate::ui::{AppState, Ctx};

use super::{job_failed_text, spawn_job};

fn next_request(counter: &mut u64) -> u64 {
    *counter = counter.wrapping_add(1);
    *counter
}

fn stamp_current(stamp: RequestStamp, state: &AppState, doctor: bool) -> bool {
    let request = if doctor {
        state.doctor_request
    } else {
        state.validation_request
    };
    freshness(stamp, state.project_generation, request) == Freshness::Current
}

pub fn reload_doctor(ctx: &Ctx) {
    let stamp = {
        let mut state = ctx.state.borrow_mut();
        let request = next_request(&mut state.doctor_request);
        RequestStamp {
            generation: state.project_generation,
            request,
        }
    };
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            let mut state = ctx.state.borrow_mut();
            if !stamp_current(stamp, &state, true) {
                return;
            }
            state.doctor_loading = false;
            state.doctor_error = Some(err);
            drop(state);
            ctx.refresh();
            return;
        }
    };
    {
        let mut state = ctx.state.borrow_mut();
        if !stamp_current(stamp, &state, true) {
            return;
        }
        state.doctor_loading = true;
        state.doctor_error = None;
    }
    ctx.refresh();
    let (env, path) = ctx.env_and_path();
    let (project_root, config_path) = ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| {
            (
                Some(project.root.clone()),
                Some(project.config_path.clone()),
            )
        })
        .unwrap_or((None, None));
    let ctx2 = ctx.clone();
    let ctx_fail = ctx.clone();
    spawn_job(
        move || {
            DoctorReport::run_in(
                &sidecar,
                project_root.as_deref(),
                config_path.as_deref(),
                &env,
                &path,
            )
        },
        move |result| {
            {
                let mut state = ctx2.state.borrow_mut();
                if !stamp_current(stamp, &state, true) {
                    return;
                }
                state.doctor_loading = false;
                match result {
                    Ok(report) => {
                        state.doctor = Some(report);
                        state.doctor_error = None;
                    }
                    Err(err) => state.doctor_error = Some(err),
                }
            }
            ctx2.refresh();
        },
        move || {
            let message = job_failed_text(&ctx_fail);
            {
                let mut state = ctx_fail.state.borrow_mut();
                if !stamp_current(stamp, &state, true) {
                    return;
                }
                state.doctor_loading = false;
                state.doctor_error = Some(message);
            }
            ctx_fail.refresh();
        },
    );
}

pub fn reload_targets(ctx: &Ctx, tier: Option<u32>, headless: bool) {
    let stamp = {
        let mut state = ctx.state.borrow_mut();
        let request = next_request(&mut state.targets_generation);
        state.targets_error = None;
        RequestStamp {
            generation: state.project_generation,
            request,
        }
    };
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            let mut state = ctx.state.borrow_mut();
            if freshness(stamp, state.project_generation, state.targets_generation)
                != Freshness::Current
            {
                return;
            }
            state.targets_error = Some(err);
            drop(state);
            ctx.refresh();
            return;
        }
    };
    ctx.refresh();
    let (env, path) = ctx.env_and_path();
    let ctx2 = ctx.clone();
    let ctx_fail = ctx.clone();
    spawn_job(
        move || TargetsCatalog::run(&sidecar, tier, headless, &env, &path),
        move |result| {
            {
                let mut state = ctx2.state.borrow_mut();
                if freshness(stamp, state.project_generation, state.targets_generation)
                    != Freshness::Current
                {
                    return;
                }
                match result {
                    Ok(catalog) => {
                        state.targets_catalog = Some(catalog);
                        state.targets_error = None;
                    }
                    Err(err) => state.targets_error = Some(err),
                }
            }
            ctx2.refresh();
        },
        move || {
            let message = job_failed_text(&ctx_fail);
            {
                let mut state = ctx_fail.state.borrow_mut();
                if freshness(stamp, state.project_generation, state.targets_generation)
                    != Freshness::Current
                {
                    return;
                }
                state.targets_error = Some(message);
            }
            ctx_fail.refresh();
        },
    );
}

pub fn reload_cli_version(ctx: &Ctx) {
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            let mut state = ctx.state.borrow_mut();
            state.cli_version = None;
            state.cli_version_error = Some(err);
            drop(state);
            ctx.refresh();
            return;
        }
    };
    let ctx2 = ctx.clone();
    let ctx_fail = ctx.clone();
    spawn_job(
        move || sidecar.version(),
        move |result| {
            {
                let mut state = ctx2.state.borrow_mut();
                match result {
                    Ok(version) => {
                        state.cli_version = Some(version);
                        state.cli_version_error = None;
                    }
                    Err(err) => {
                        state.cli_version = None;
                        state.cli_version_error = Some(err);
                    }
                }
            }
            ctx2.refresh();
        },
        move || {
            let message = job_failed_text(&ctx_fail);
            {
                let mut state = ctx_fail.state.borrow_mut();
                state.cli_version = None;
                state.cli_version_error = Some(message);
            }
            ctx_fail.refresh();
        },
    );
}

/// 运行 `config validate --json` 并写入状态。
pub fn run_validation(ctx: &Ctx) {
    let (config_path, stamp) = {
        let state = ctx.state.borrow();
        let Some(config_path) = state
            .project
            .as_ref()
            .map(|project| project.config_path.clone())
        else {
            return;
        };
        let request = state.validation_request.wrapping_add(1);
        (
            config_path,
            RequestStamp {
                generation: state.project_generation,
                request,
            },
        )
    };
    {
        let mut state = ctx.state.borrow_mut();
        let request = next_request(&mut state.validation_request);
        let stamp_now = RequestStamp {
            generation: state.project_generation,
            request,
        };
        if stamp_now != stamp {
            return;
        }
        state.validation_loading = true;
        state.validation_error = None;
    }
    let sidecar = match ctx.sidecar() {
        Ok(sidecar) => sidecar,
        Err(err) => {
            let mut state = ctx.state.borrow_mut();
            if !stamp_current(stamp, &state, false) {
                return;
            }
            state.validation_loading = false;
            state.validation_error = Some(err);
            drop(state);
            ctx.refresh();
            return;
        }
    };
    ctx.refresh();
    let (env, path) = ctx.env_and_path();
    let ctx2 = ctx.clone();
    let ctx_fail = ctx.clone();
    spawn_job(
        move || validate_config(&sidecar, &config_path, &env, &path),
        move |result| {
            {
                let mut state = ctx2.state.borrow_mut();
                if !stamp_current(stamp, &state, false) {
                    return;
                }
                state.validation_loading = false;
                match result {
                    Ok(validation) => {
                        state.validation = Some(validation);
                        state.validation_error = None;
                    }
                    Err(err) => {
                        state.validation = None;
                        state.validation_error = Some(err);
                    }
                }
            }
            ctx2.refresh();
        },
        move || {
            let message = job_failed_text(&ctx_fail);
            {
                let mut state = ctx_fail.state.borrow_mut();
                if !stamp_current(stamp, &state, false) {
                    return;
                }
                state.validation_loading = false;
                state.validation = None;
                state.validation_error = Some(message);
            }
            ctx_fail.refresh();
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_and_validation_reject_stale_project_and_newer_request() {
        let mut state_doctor = 0u64;
        let mut state_validation = 0u64;
        let doctor = RequestStamp {
            generation: 1,
            request: next_request(&mut state_doctor),
        };
        let validation = RequestStamp {
            generation: 1,
            request: next_request(&mut state_validation),
        };
        let mut generation = 1u64;
        assert_eq!(
            freshness(doctor, generation, state_doctor),
            Freshness::Current
        );
        assert_eq!(
            freshness(validation, generation, state_validation),
            Freshness::Current
        );
        // 工程切换：旧工程返回的体检/校验结果必须丢弃。
        generation += 1;
        assert_eq!(
            freshness(doctor, generation, state_doctor),
            Freshness::StaleProject
        );
        assert_eq!(
            freshness(validation, generation, state_validation),
            Freshness::StaleProject
        );
        // 同工程内新请求覆盖旧请求：晚到的旧结果丢弃，且不关闭新请求的 loading。
        let newer = RequestStamp {
            generation,
            request: next_request(&mut state_doctor),
        };
        let old_request = RequestStamp {
            generation,
            request: doctor.request,
        };
        assert_eq!(
            freshness(old_request, generation, state_doctor),
            Freshness::StaleRequest
        );
        assert_eq!(
            freshness(newer, generation, state_doctor),
            Freshness::Current
        );
    }
}
