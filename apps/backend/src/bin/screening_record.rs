//! `screening_record --actor <staff_uuid> --application <uuid> --list <name> --version <text>
//!  --outcome <clear|hit_sanctions|hit_pep|inconclusive> [--notes <text>]`
//!
//! Insert only. A new result supersedes earlier ones; old rows are never changed.

use anyhow::{bail, Result};
use backend::db::kyc::NewScreeningResult;
use backend::kyc::cli::{self, Flags};
use backend::kyc::validate_reason;

const OUTCOMES: [&str; 4] = ["clear", "hit_sanctions", "hit_pep", "inconclusive"];

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&[
        "actor",
        "application",
        "list",
        "version",
        "outcome",
        "notes",
    ])?;
    let actor = flags.uuid("actor")?;
    let application = flags.uuid("application")?;
    let list_name = flags.required("list")?.trim();
    let list_version = flags.required("version")?.trim();
    let outcome = flags.required("outcome")?.trim();
    let notes = flags
        .optional("notes")
        .map(str::trim)
        .filter(|notes| !notes.is_empty());
    if list_name.is_empty() || list_version.is_empty() {
        bail!("--list and --version must not be empty");
    }
    if !OUTCOMES.contains(&outcome) {
        bail!("--outcome must be one of {}", OUTCOMES.join(", "));
    }
    if let Some(notes) = notes {
        if let Err(message) = validate_reason(notes) {
            bail!("INVALID_PARAMETER: --notes {message}");
        }
    }

    let db = cli::connect_as_staff(actor).await?;
    if db
        .kyc_application_account(application)
        .await
        .map_err(cli::coded)?
        .is_none()
    {
        bail!(
            "application {application} not found on venue {}",
            backend::venue::id()
        );
    }
    let id = db
        .insert_screening_result(&NewScreeningResult {
            application_id: application,
            list_name,
            list_version,
            outcome,
            decided_by: actor,
            notes,
        })
        .await
        .map_err(cli::coded)?;
    println!("screening {id} recorded for application {application}: {outcome}");
    Ok(())
}
