//! 商店提审输出渲染入口：状态标签与结果/诊断卡片分派。

use adw::prelude::*;
use libadwaita as adw;

use crate::publish::PublishFinished;
use crate::ui::widgets;

use super::{OutputView, RunKind, Shared, cards, result};

pub(crate) use super::cards::state_text;

pub(crate) fn render(shared: &Shared) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let output = shared.output.borrow();
    let running = shared.running.borrow();
    let status = if running.active {
        if running.cancelling {
            ctx.t_or("publish.cancelling", "正在取消…", "Cancelling…")
        } else {
            ctx.t_or("publish.running", "正在运行…", "Running…")
        }
    } else if let Some(view) = output.as_ref() {
        match view {
            OutputView::Run { finished, .. } if finished.cancelled => ctx.tr("state.cancelled"),
            OutputView::Run { kind, finished } if finished.success => match kind {
                RunKind::DryRun => ctx.tr("state.dry_run"),
                _ => ctx.tr("state.succeeded"),
            },
            _ => ctx.tr("state.failed"),
        }
    } else {
        ctx.tr("state.idle")
    };
    page.status_label.set_text(&status);

    widgets::clear_box(&page.output_box);
    if running.active {
        page.output_box.append(&widgets::dim(&ctx.t_or(
            "publish.running_note",
            "正在运行发布 sidecar（可取消）…",
            "Publish sidecar running (cancellable)…",
        )));
        return;
    }
    let Some(view) = output.as_ref() else {
        return;
    };
    let lang = ctx.state.borrow().lang().to_string();
    match view {
        OutputView::Credential(err) => {
            cards::append_credential_card(shared, &page.output_box, err, &lang)
        }
        OutputView::Local(err) => {
            cards::append_local_error_card(shared, &page.output_box, err, &lang)
        }
        OutputView::Run { kind, finished } => append_run(shared, kind, finished, &lang),
    }
}

fn append_run(shared: &Shared, kind: &RunKind, finished: &PublishFinished, lang: &str) {
    let ctx = &shared.ctx;
    let box_ = &shared.page.output_box;
    if finished.cancelled {
        box_.append(&widgets::dim(&ctx.t_or(
            "publish.cancelled",
            "已取消提审。",
            "Publish cancelled.",
        )));
        return;
    }
    if let Some(report) = &finished.events.metadata_check {
        cards::append_check_card(shared, box_, report);
        result::append_warnings(shared, box_, &finished.warnings);
        if !finished.success
            && let Some(failure) = &finished.failure
        {
            cards::append_failure_card(shared, box_, failure, &finished.stderr);
        }
        return;
    }
    if finished.success {
        match kind {
            RunKind::DryRun => {
                if let Some(report) = &finished.events.dry_run {
                    result::append_dry_run_card(shared, box_, report);
                } else {
                    result::append_success_fallback(shared, box_, *kind);
                }
            }
            RunKind::Submit => {
                let published_submission = finished
                    .events
                    .published
                    .as_ref()
                    .map(|published| published.submission.as_str())
                    .unwrap_or("");
                if let Some(summary) = &finished.events.summary {
                    result::append_summary_card(shared, box_, summary, published_submission, lang);
                } else if let Some(published) = &finished.events.published {
                    result::append_published_card(
                        shared,
                        box_,
                        &published.channel,
                        &published.submission,
                    );
                } else {
                    result::append_success_fallback(shared, box_, *kind);
                }
            }
            RunKind::CheckMetadata => result::append_success_fallback(shared, box_, *kind),
        }
        result::append_warnings(shared, box_, &finished.warnings);
    } else {
        result::append_warnings(shared, box_, &finished.warnings);
        if let Some(failure) = &finished.failure {
            cards::append_failure_card(shared, box_, failure, &finished.stderr);
        }
    }
}
