//! `ez usage`: local token usage summaries.

use anyhow::Result;
use ez_core::usage_log;

use crate::output;

/// Prints the usage summary of the last `days` days as JSON.
pub(crate) fn print_usage(days: u32) -> Result<()> {
    let records = usage_log::default_path()
        .map(|path| usage_log::read(&path))
        .unwrap_or_default();
    let summary = usage_log::summarize(&records, days);
    output::line(&serde_json::to_string_pretty(&summary)?)?;
    Ok(())
}
