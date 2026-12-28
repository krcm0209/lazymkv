//! `guards fetch`: TMDb's episode lists of the shows TheDiscDB's discs name, one slim file per show, for `guards
//! episodes`. It asks for the seasons the discs name and no others, skips a show whose file is there and not stale, and
//! stops at the first answer it cannot use, so a second run goes on where the first stopped. No text holds the token.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use lazymkv_clients::{reason_text, refetch_record, HttpTransport, OfflineTransport, PendingReason, Seasons};
use lazymkv_core::lookup::discdb::parse_dischash;
use lazymkv_core::lookup::stale::{fetched_at, is_stale};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_platform::write_atomic;

use super::entries;
use crate::cmd::episode_order::read_disc;
use crate::evidence::Ctx;
use crate::stale::TMDB_TOKEN_VAR;

/// The file of `refetch_record` that holds the seasons with their episodes.
const RECORD_FILE: &str = "tmdb-record.json";

/// Each show's TMDb number with the seasons its episode items name, and the discs whose show has no number.
fn shows(dir: &Path) -> std::io::Result<(BTreeMap<i64, BTreeSet<u32>>, usize)> {
    let mut shows: BTreeMap<i64, BTreeSet<u32>> = BTreeMap::new();
    let mut nameless = 0;
    for entry in entries(dir)?.0 {
        let Ok((_, json)) = read_disc(&entry.record) else { continue };
        let Ok(Some(record)) = parse_dischash(&json, "record") else { continue };
        let seasons: Vec<u32> = record
            .episodes()
            .iter()
            .filter_map(|title| title.item.as_ref()?.season.as_deref()?.trim().parse().ok())
            .collect();
        if seasons.is_empty() {
            continue;
        }
        let id = entry.media().and_then(|media| media.external_ids.tmdb?.trim().parse::<i64>().ok());
        match id {
            Some(id) => shows.entry(id).or_default().extend(seasons),
            None => nameless += 1,
        }
    }
    Ok((shows, nameless))
}

/// Fetches what is missing into `answers`: 0 when every show is there, 3 when it stopped.
pub(super) fn fetch(
    ctx: &Ctx,
    dir: &Path,
    answers: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> std::io::Result<i32> {
    let (shows, nameless) = shows(dir)?;
    std::fs::create_dir_all(answers)?;
    let today = ctx.today();
    let is_kept = |id: i64| {
        let text = std::fs::read_to_string(answers.join(format!("{id}.json")));
        text.is_ok_and(|text| !is_stale(fetched_at(&text).as_deref(), &today))
    };
    let wanted: Vec<(i64, Vec<u32>)> =
        shows.iter().filter(|(id, _)| !is_kept(**id)).map(|(id, all)| (*id, all.iter().copied().collect())).collect();
    let _ = writeln!(
        out,
        "{} shows, {} already there, {} discs whose show has no TMDb number",
        shows.len(),
        shows.len() - wanted.len(),
        nameless
    );
    let token = ctx.env.get(TMDB_TOKEN_VAR).filter(|token| !token.is_empty());
    if token.is_none() && !wanted.is_empty() {
        let _ = writeln!(err, "guards: {TMDB_TOKEN_VAR} is not set");
        return Ok(3);
    }
    let transport: &dyn HttpTransport = ctx.http.as_deref().unwrap_or(&OfflineTransport);
    let (mut fetched, mut seasons_missing, mut unknown) = (0, 0, 0);
    for (id, seasons) in &wanted {
        let identity = TmdbIdentity { kind: TmdbKind::Tv, id: *id };
        let stopped = |err: &mut dyn Write, why: &PendingReason| {
            let _ = writeln!(err, "guards: stopped at show {id}: {}", reason_text(why));
            Ok(3)
        };
        let token = token.map(String::as_str);
        let answer = match refetch_record(transport, token, identity, Seasons::Named(seasons.clone()), &today) {
            Ok(answer) => answer,
            Err(PendingReason::Status(404)) => {
                unknown += 1;
                continue;
            }
            Err(why) => return stopped(err, &why),
        };
        if let Some((_, why)) = &answer.seasons.pending {
            return stopped(err, why);
        }
        seasons_missing += answer.seasons.missing.len();
        if let Some(file) = answer.files.iter().find(|file| file.name == RECORD_FILE) {
            write_atomic(&answers.join(format!("{id}.json")), &file.bytes)?;
            fetched += 1;
        }
        if fetched % 20 == 0 {
            let _ = writeln!(out, "{fetched} of {} fetched", wanted.len());
        }
    }
    let _ = writeln!(out, "{fetched} fetched; {unknown} shows and {seasons_missing} seasons TMDb does not have");
    Ok(0)
}
