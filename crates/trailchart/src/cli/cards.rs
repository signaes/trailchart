//! Card verbs: one command each, applied through the backend.

use crate::cli::args::BlockReason;
use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::render;
use crate::cli::util;
use crate::state::{Actor, BlockedOn, CardId, Command};

pub(super) fn add(
    cx: &mut Context<'_>,
    id: &str,
    title: Option<&str>,
    body: Option<&str>,
) -> Result<(), CliError> {
    let title = title.unwrap_or(id);
    let view = cx.backend.create(id, title, body)?;
    let now = cx.now;
    cx.emit(&view, || render::card(&view, now))?;
    Ok(())
}

pub(super) fn claim(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    lease: i64,
    version: Option<u64>,
) -> Result<(), CliError> {
    let actor = util::actor(agent)?;
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx
        .backend
        .apply(&actor, id, &Command::claim(lease, expected), event_id)?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn renew(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    lease: i64,
    version: Option<u64>,
) -> Result<(), CliError> {
    let actor = util::actor(agent)?;
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx
        .backend
        .apply(&actor, id, &Command::renew(lease, expected), event_id)?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn release(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    reason: Option<&str>,
    version: Option<u64>,
) -> Result<(), CliError> {
    let actor = util::actor(agent)?;
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx
        .backend
        .apply(&actor, id, &Command::release(reason, expected), event_id)?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn block(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    on: BlockReason,
    reason: &str,
    depends_on: Option<&str>,
    version: Option<u64>,
) -> Result<(), CliError> {
    let actor = util::actor(agent)?;
    let expected = cx.expected_version(id, version)?;
    let on = match on {
        BlockReason::Human => BlockedOn::Human,
        BlockReason::Dependency => BlockedOn::Dependency,
        BlockReason::SelfPause => BlockedOn::SelfPause,
    };
    let depends_on = match depends_on {
        Some(dep) => Some(
            CardId::parse(dep.to_owned())
                .map_err(|e| CliError::Invalid(format!("--depends-on: {e}")))?,
        ),
        None => None,
    };
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx.backend.apply(
        &actor,
        id,
        &Command::block(on, reason, depends_on, expected),
        event_id,
    )?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn unblock(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    version: Option<u64>,
) -> Result<(), CliError> {
    let actor = util::actor(agent)?;
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx
        .backend
        .apply(&actor, id, &Command::unblock(expected), event_id)?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn human_done(
    cx: &mut Context<'_>,
    id: &str,
    reason: &str,
    version: Option<u64>,
) -> Result<(), CliError> {
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx.backend.apply(
        &Actor::Human,
        id,
        &Command::human_done(reason, expected),
        event_id,
    )?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn done(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    reason: Option<&str>,
    version: Option<u64>,
) -> Result<(), CliError> {
    let actor = util::actor(agent)?;
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx
        .backend
        .apply(&actor, id, &Command::done(reason, expected), event_id)?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn reopen(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    reason: &str,
    version: Option<u64>,
) -> Result<(), CliError> {
    let actor = util::actor(agent)?;
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx
        .backend
        .apply(&actor, id, &Command::reopen(reason, expected), event_id)?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn verify(cx: &mut Context<'_>, id: &str, version: Option<u64>) -> Result<(), CliError> {
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx
        .backend
        .apply(&Actor::Human, id, &Command::verify(expected), event_id)?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn force_release(cx: &mut Context<'_>, id: &str, reason: &str) -> Result<(), CliError> {
    let expected = cx.expected_version(id, None)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = cx.backend.apply(
        &Actor::Human,
        id,
        &Command::force_release(reason, expected),
        event_id,
    )?;
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}
