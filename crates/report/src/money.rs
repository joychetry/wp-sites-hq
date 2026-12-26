// SPDX-License-Identifier: GPL-3.0-or-later
//! Shop amounts, in the currency's smallest unit so sums stay exact.

use crate::words::int;

/// Digits after the point (ISO 4217); two for the rest.
fn decimals(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX"
        | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}

/// "8428.5" as 842850 in a currency with two decimals. `None`: not an amount.
pub fn parse(s: &str, currency: &str) -> Option<i64> {
    let (neg, s) = match s.trim().strip_prefix('-') {
        Some(s) => (true, s),
        None => (false, s.trim()),
    };
    let (whole, part) = s.split_once('.').unwrap_or((s, ""));
    if whole.is_empty() || !(whole.bytes().chain(part.bytes())).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let places = decimals(currency) as usize;
    let mut n: i64 = whole.parse().ok()?;
    for i in 0..places {
        let digit = part.as_bytes().get(i).map_or(0, |b| i64::from(b - b'0'));
        n = n.checked_mul(10)?.checked_add(digit)?;
    }
    if part.as_bytes().get(places).is_some_and(|b| *b >= b'5') {
        n += 1;
    }
    Some(if neg { -n } else { n })
}

/// "£8,428.00", "¥1,200" or, for a currency without a sign of its own here, "SEK 1,200.00".
pub fn show(n: i64, currency: &str) -> String {
    let sign = match currency {
        "GBP" => "£",
        "USD" => "$",
        "EUR" => "€",
        "JPY" => "¥",
        "INR" => "₹",
        "CAD" => "CA$",
        "AUD" => "A$",
        "NZD" => "NZ$",
        c => &format!("{c}\u{a0}"),
    };
    let places = decimals(currency);
    let unit = 10i64.pow(places);
    let a = n.abs();
    let part = if places == 0 {
        String::new()
    } else {
        format!(".{:0width$}", a % unit, width = places as usize)
    };
    let minus = if n < 0 { "−" } else { "" };
    format!("{minus}{sign}{}{part}", int(a / unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_keep_their_currencys_decimals() {
        let round = |s: &str, c: &str| show(parse(s, c).unwrap(), c);
        assert_eq!(round("8428.5", "GBP"), "£8,428.50");
        assert_eq!(round("0.995", "GBP"), "£1.00");
        assert_eq!(round("125000", "JPY"), "¥125,000");
        assert_eq!(round("125000.00", "JPY"), "¥125,000");
        assert_eq!(round("12.3456", "KWD"), "KWD\u{a0}12.346");
        assert_eq!(round("-3.10", "EUR"), "−€3.10");
        for bad in ["", "1,200.00", "12.x", "abc", "99999999999999999999"] {
            assert_eq!(parse(bad, "GBP"), None, "{bad}");
        }
    }
}
