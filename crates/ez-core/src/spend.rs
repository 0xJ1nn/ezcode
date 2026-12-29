//! What the work costs, worked out from the usage log and the prices of the model list.

use ez_protocol::{Cost, ModelId, ModelList, Spend, TokenUsage};

use crate::usage_log::{UsageRecord, parse_date};

/// How many days are shown, today among them.
const DAYS: usize = 7;
const DAY: i64 = 24 * 60 * 60;

/// What a session and each of the last days cost. A day begins at midnight where the clock is `utc_offset` seconds
/// ahead of UTC.
pub fn spend(records: &[UsageRecord], prices: &ModelList, session: &str, now: u64, utc_offset: i64) -> Spend {
    let day = |at: i64| (at + utc_offset).div_euclid(DAY);
    let today = day(i64::try_from(now).unwrap_or(i64::MAX - utc_offset.saturating_abs()));
    let mut all = Spend {
        session: Cost::default(),
        days: vec![Cost::default(); DAYS],
    };
    for record in records {
        let cost = cost(record, prices);
        if record.session_id == session {
            add(&mut all.session, cost);
        }
        let ago = seconds(&record.timestamp).and_then(|at| usize::try_from(today - day(at)).ok());
        if let Some(place) = ago.and_then(|ago| (DAYS - 1).checked_sub(ago)) {
            add(&mut all.days[place], cost);
        }
    }
    all
}

/// The cost of one record in millionths of a dollar. A model on this computer costs nothing.
fn cost(record: &UsageRecord, prices: &ModelList) -> Option<u64> {
    let model = prices.closest(&ModelId {
        provider: record.provider.clone(),
        id: record.model.clone(),
    })?;
    if model.local {
        return Some(0);
    }
    let dollars = model.cost_usd(TokenUsage {
        input_tokens: record.input_tokens,
        output_tokens: record.output_tokens,
        cache_read_tokens: record.cache_read_tokens,
        cache_write_tokens: record.cache_write_tokens,
    })?;
    Some((dollars * 1_000_000.0).round() as u64)
}

fn add(sum: &mut Cost, cost: Option<u64>) {
    match cost {
        Some(cost) => sum.micro_usd = sum.micro_usd.saturating_add(cost),
        None => sum.partly = true,
    }
}

/// The Unix time of a line in the log, such as `2026-12-29T08:30:00Z`.
fn seconds(timestamp: &str) -> Option<i64> {
    let days = parse_date(timestamp.get(..10)?)?;
    let mut parts = timestamp.get(11..19)?.split(':').map(str::parse::<i64>);
    let (hours, minutes, seconds) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
    Some(days * DAY + hours * 3600 + minutes * 60 + seconds)
}

#[cfg(test)]
mod tests {
    use ez_protocol::{Cost, ModelList};
    use serde_json::json;

    use super::{seconds, spend};
    use crate::usage_log::UsageRecord;

    /// The noon of 2026-12-29 in UTC.
    const NOON: u64 = 1_798_545_600;

    fn turn(at: &str, session: &str, model: &str) -> UsageRecord {
        UsageRecord {
            timestamp: at.to_owned(),
            session_id: session.to_owned(),
            provider: "acme".to_owned(),
            model: model.to_owned(),
            input_tokens: 100_000,
            output_tokens: 10_000,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        }
    }

    fn prices() -> Result<ModelList, serde_json::Error> {
        let model = |id: &str, local: bool, price: Option<f64>| {
            serde_json::from_value(json!({
                "provider": "acme", "id": id, "label": id, "context_window": 1000, "local": local,
                "supports_tools": true, "input_per_million": price, "output_per_million": price.map(|price| price * 5.0),
            }))
        };
        let mut list = ModelList::default();
        list.merge(vec![
            model("fast", false, Some(2.0))?,
            model("secret", false, None)?,
            model("here", true, None)?,
        ]);
        Ok(list)
    }

    #[test]
    fn the_clock_of_the_log_is_read() {
        assert_eq!(seconds("2026-12-29T12:00:00Z"), Some(NOON as i64));
        assert_eq!(seconds("yesterday"), None);
    }

    #[test]
    fn a_day_begins_at_midnight_here() -> Result<(), serde_json::Error> {
        let log = [
            turn("2026-12-22T23:59:59Z", "old", "fast"),
            turn("2026-12-28T21:59:59Z", "old", "fast"),
            turn("2026-12-28T22:00:00Z", "s", "fast"),
            turn("2026-12-29T09:00:00Z", "s", "fast"),
        ];
        let micros = |offset: i64| -> Result<Vec<u64>, serde_json::Error> {
            let all = spend(&log, &prices()?, "s", NOON, offset);
            assert_eq!(
                all.session,
                Cost {
                    micro_usd: 600_000,
                    partly: false
                }
            );
            Ok(all.days.iter().map(|day| day.micro_usd).collect())
        };
        // 100k tokens in at 2 dollars a million, and 10k out at 10.
        assert_eq!(micros(0)?, [0, 0, 0, 0, 0, 600_000, 300_000]);
        assert_eq!(micros(2 * 3600)?, [300_000, 0, 0, 0, 0, 300_000, 600_000]);
        Ok(())
    }

    #[test]
    fn a_model_without_a_price_is_not_free_and_a_local_one_is() -> Result<(), serde_json::Error> {
        let at = "2026-12-29T09:00:00Z";
        let log = [
            turn(at, "a", "here"),
            turn(at, "b", "secret"),
            turn(at, "b", "fast"),
            turn(at, "c", "gone"),
        ];
        let of = |session: &str| prices().map(|prices| spend(&log, &prices, session, NOON, 0).session);
        assert_eq!(
            of("a")?,
            Cost {
                micro_usd: 0,
                partly: false
            }
        );
        assert_eq!(
            of("b")?,
            Cost {
                micro_usd: 300_000,
                partly: true
            }
        );
        assert_eq!(
            of("c")?,
            Cost {
                micro_usd: 0,
                partly: true
            }
        );
        Ok(())
    }

    #[test]
    fn a_model_under_another_name_or_with_a_date_is_priced() -> Result<(), serde_json::Error> {
        let at = "2026-12-29T09:00:00Z";
        let mut record = turn(at, "s", "fast");
        record.provider = "openai-responses".to_owned();
        record.model = "fast-2026-12-01".to_owned();
        let all = spend(&[record], &prices()?, "s", NOON, 0);
        assert_eq!(
            all.session,
            Cost {
                micro_usd: 300_000,
                partly: false
            }
        );
        Ok(())
    }
}
