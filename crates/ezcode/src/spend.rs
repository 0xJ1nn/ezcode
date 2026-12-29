//! The card that says what the work costs.

use ez_protocol::Cost;
use rune::{El, col, el};

use crate::cards::{answer, foot, nothing, small};
use crate::look::Look;
use crate::pictures::columns;
use crate::window::Window;

/// The height of the largest day.
const HIGH: f32 = 28.0;

/// What stands inside the card.
pub fn spend(window: &Window, look: &Look) -> El {
    // It is on its way.
    let Some(spend) = &window.tale.spend else {
        return el();
    };
    let today = spend.days.last().copied().unwrap_or_default();
    let all = || spend.days.iter().chain([&spend.session]);
    if all().any(|cost| cost.partly) && all().all(|cost| cost.micro_usd == 0) {
        return nothing("The price of this model is not known.", look);
    }
    let days: Vec<u64> = spend.days.iter().map(|day| day.micro_usd).collect();
    let said: Vec<String> = spend.days.iter().copied().map(dollars).collect();
    let picture = columns(&days, HIGH, look).mt(8.0).role("img").label(format!(
        "Spend a day, last {} days: {}",
        days.len(),
        said.join(", ")
    ));
    col()
        .w_full()
        .grow(1.0)
        .child(answer(dollars(spend.session), "", look))
        .child(picture)
        .child(foot(small(format!("{} today", dollars(today)), look)))
}

/// A sum in dollars and cents. A plus says that something is missing in it.
fn dollars(cost: Cost) -> String {
    let cents = (cost.micro_usd + 5_000) / 10_000;
    let more = if cost.partly { "+" } else { "" };
    format!("${}.{:02}{more}", cents / 100, cents % 100)
}

#[cfg(test)]
mod tests {
    use ez_protocol::Cost;

    use super::dollars;

    #[test]
    fn a_sum_is_rounded_to_cents_and_says_when_it_is_not_all() {
        let of = |micro_usd, partly| dollars(Cost { micro_usd, partly });
        assert_eq!(of(424_999, false), "$0.42");
        assert_eq!(of(12_345_678, false), "$12.35");
        assert_eq!(of(0, false), "$0.00");
        assert_eq!(of(960_000, true), "$0.96+");
    }
}
