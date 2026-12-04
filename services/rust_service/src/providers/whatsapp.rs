use serde_json::Value;
use std::collections::HashMap;

const PICKUP_WORDS: &str =
    r"(?:pick\s*[- ]?up\s*(?:from|at|is)?|pickup|collect\s*(?:from|at)?|from)";
const DROP_WORDS: &str =
    r"(?:to|deliver\s*(?:to|at)?|drop\s*(?:off)?\s*(?:at|to)?|destination|dest|final\s*dest)";

fn whitespace_re() -> regex::Regex {
    regex::Regex::new(r"\s+").unwrap()
}

fn normalise_phone(raw: &str) -> Option<String> {
    let digits: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    let digits = digits.as_str();

    if digits.starts_with("00") {
        let candidate = format!("+{}", &digits[2..]);
        return if e164(&candidate) {
            Some(candidate)
        } else {
            None
        };
    }
    if digits.starts_with('+') {
        return if e164(digits) {
            Some(digits.to_string())
        } else {
            None
        };
    }
    if digits.starts_with("234") && e164(&format!("+{digits}")) {
        return Some(format!("+{digits}"));
    }
    if digits.starts_with('0') && digits[1..].chars().all(|c| c.is_ascii_digit()) {
        let candidate = format!("+234{}", &digits[1..]);
        return if e164(&candidate) {
            Some(candidate)
        } else {
            None
        };
    }
    if digits.chars().all(|c| c.is_ascii_digit()) && e164(&format!("+234{digits}")) {
        return Some(format!("+234{digits}"));
    }
    None
}

fn e164(digits: &str) -> bool {
    let re = regex::Regex::new(r"^\+[1-9]\d{7,14}$").unwrap();
    re.is_match(digits)
}

fn first_between(text: &str, left: &str, right: Option<&str>) -> Option<String> {
    let stop = right.unwrap_or("$");
    let pattern = format!(r"{left}\s*[:\-]?\s*(.+?)(?:\s+(?:{stop})\b|$|[,;\n])");
    let regex = regex::RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .ok()?;
    let capture = regex.captures(text)?;
    let value = capture
        .get(1)?
        .as_str()
        .trim()
        .trim_matches(|c| " .,:-".contains(c));
    let value = whitespace_re().replace_all(value, " ").trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn pickup_location(text: &str) -> Option<String> {
    let pattern = r"(?:pick\s*[- ]?up|collect)\s+.+?\s+from\s+(.+?)(?:\s+and\s+(?:deliver|drop\s*off|to)\b|$|[,;\n])";
    if let Ok(regex) = regex::RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
    {
        if let Some(capture) = regex.captures(text) {
            if let Some(location) = capture.get(1) {
                let value = location
                    .as_str()
                    .trim()
                    .trim_matches(|c| " .,:-".contains(c));
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    first_between(text, PICKUP_WORDS, Some(DROP_WORDS))
}

fn price(text: &str) -> Option<Value> {
    let re = regex::Regex::new(
        r"(?:[\u20a6]|naira|ngn|₦)\s*([\d,]+(?:\.\d+)?)|([\d,]+(?:\.\d+)?)\s*(?:[\u20a6]|ngn)",
    )
    .ok()?;
    let capture = re.captures(text)?;
    let raw = capture
        .get(1)
        .map(|m| m.as_str())
        .or_else(|| capture.get(2).map(|m| m.as_str()))?;
    let amount = raw.replace(',', "").parse::<f64>().ok()?;
    Some(serde_json::json!({
        "amount": amount,
        "currency": "NGN",
        "source": "mentioned in message",
    }))
}

fn items(text: &str) -> Vec<Value> {
    let re = match regex::Regex::new(
        r"\b(\d+|one|two|three|four|five|six|seven|eight|nine|ten|dozen)\s+(?:x\s*)?([a-z][a-z\s]{2,40}?)(?:\s*(?:,|\.|of|to|from)\b|$)",
    ) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut found = Vec::new();
    let mut seen = HashMap::new();
    let words: HashMap<&str, i32> = [
        ("one", 1),
        ("two", 2),
        ("three", 3),
        ("four", 4),
        ("five", 5),
        ("six", 6),
        ("seven", 7),
        ("eight", 8),
        ("nine", 9),
        ("ten", 10),
        ("dozen", 12),
    ]
    .into_iter()
    .collect();

    for capture in re.captures_iter(text) {
        let Some(count) = capture.get(1) else {
            continue;
        };
        let Some(item) = capture.get(2) else {
            continue;
        };
        let count_word = count.as_str().to_lowercase();
        let name = item
            .as_str()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if name.is_empty() || name.len() < 3 || seen.contains_key(&name) {
            continue;
        }
        let lower = name.to_lowercase();
        if lower
            .split_whitespace()
            .any(|w| matches!(w, "day" | "am" | "pm" | "hours" | "minutes"))
        {
            continue;
        }
        seen.insert(name.clone(), true);
        let quantity = words
            .get(count_word.as_str())
            .copied()
            .unwrap_or_else(|| count_word.parse::<i32>().unwrap_or(1));
        found.push(serde_json::json!({"name": name, "quantity": quantity}));
        if found.len() >= 12 {
            break;
        }
    }
    found
}

fn service(text: &str, items: &[Value]) -> &'static str {
    let lowered = text.to_lowercase();
    let hints: &[(&str, &str)] = &[
        ("moving", "moving"),
        ("furniture", "moving"),
        ("sofa", "parcel"),
        ("carton", "parcel"),
        ("box", "parcel"),
        ("documents", "parcel"),
        ("document", "parcel"),
        ("trip", "trip"),
    ];
    for (word, service) in hints {
        if lowered.contains(word) {
            return service;
        }
    }
    if items.is_empty() {
        "trip"
    } else {
        "parcel"
    }
}

pub fn parse(text: &str, default_phone: Option<&str>) -> Value {
    let body = text.trim();
    if body.is_empty() {
        return serde_json::json!({
            "draft": None::<Value>,
            "questions": ["The message is empty."],
            "signals": {},
        });
    }

    let phone_re = regex::Regex::new(r"(?:\+?\d[\d\s()-]{8,}\d)").unwrap();
    let mut phone = None;
    for candidate in phone_re.find_iter(body) {
        phone = normalise_phone(candidate.as_str());
        if phone.is_some() {
            break;
        }
    }
    let phone = phone.or_else(|| default_phone.and_then(|p| normalise_phone(p)));

    let mut pickup = pickup_location(body);
    let mut destination = first_between(body, DROP_WORDS, None);

    if pickup.is_none() {
        for line in body.lines() {
            if regex::RegexBuilder::new(&format!(r"^\s*{PICKUP_WORDS}"))
                .case_insensitive(true)
                .build()
                .unwrap()
                .is_match(line)
            {
                pickup = Some(
                    regex::RegexBuilder::new(&format!(r"^\s*{PICKUP_WORDS}\s*[:\-]?\s*"))
                        .case_insensitive(true)
                        .build()
                        .unwrap()
                        .replace(line, "")
                        .trim()
                        .to_string(),
                );
                break;
            }
        }
    }
    if destination.is_none() {
        for line in body.lines() {
            if regex::RegexBuilder::new(&format!(r"^\s*{DROP_WORDS}"))
                .case_insensitive(true)
                .build()
                .unwrap()
                .is_match(line)
            {
                destination = Some(
                    regex::RegexBuilder::new(&format!(r"^\s*{DROP_WORDS}\s*[:\-]?\s*"))
                        .case_insensitive(true)
                        .build()
                        .unwrap()
                        .replace(line, "")
                        .trim()
                        .to_string(),
                );
                break;
            }
        }
    }

    let item_list = items(body);
    let price_value = price(body);
    let service_type = service(body, &item_list);

    let parcel_details = if item_list.is_empty() {
        None
    } else {
        Some(
            item_list
                .iter()
                .map(|i| {
                    let name = i.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let qty = i.get("quantity").and_then(|v| v.as_i64()).unwrap_or(1);
                    format!("{qty}x {name}")
                })
                .collect::<Vec<_>>()
                .join(", "),
        )
    };

    let draft = serde_json::json!({
        "customer_phone": phone,
        "pickup_text": pickup,
        "destination_text": destination,
        "description": &body[..body.len().min(500)],
        "parcel_details": parcel_details,
        "items": item_list,
        "quoted_price": price_value,
        "service_type": service_type,
    });

    let mut questions = Vec::new();
    if phone.is_none() {
        questions.push("No reachable phone number in the message — ask for one.");
    }
    if pickup.is_none() {
        questions.push("Pickup address is missing.");
    }
    if destination.is_none() {
        questions.push("Destination address is missing.");
    }
    if item_list.is_empty() {
        questions.push("No parcels or items detected — confirm what is moving.");
    }
    if price_value.is_none() {
        questions.push("No price mentioned — quote it after the route is checked.");
    }
    if pickup.is_some() && destination.is_some() {
        questions.push("Geocode both addresses before quoting distance.");
    }

    serde_json::json!({
        "draft": draft,
        "questions": questions,
        "signals": {
            "phones_found": phone_re.find_iter(body).map(|m| m.as_str().to_string()).collect::<Vec<_>>(),
            "price_mentioned": price_value.is_some(),
            "item_count": item_list.len(),
            "parser": "pulse-local whatsapp-text-v1",
        },
        "next_step": "A human reviews this and calls create_delivery_order. This service never creates an order from an inbound message.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_extracts_locations_from_a_typical_pickup_message() {
        let parsed = parse("Pick up 2 chairs from Ikeja and deliver to Lekki", None);
        let draft = parsed.get("draft").unwrap();

        assert_eq!(
            draft.get("pickup_text").and_then(Value::as_str),
            Some("Ikeja")
        );
        assert_eq!(
            draft.get("destination_text").and_then(Value::as_str),
            Some("Lekki")
        );
        assert_eq!(
            draft.get("service_type").and_then(Value::as_str),
            Some("parcel")
        );
        assert_eq!(
            draft
                .get("items")
                .and_then(Value::as_array)
                .and_then(|items| items.first())
                .and_then(|item| item.get("quantity"))
                .and_then(Value::as_i64),
            Some(2)
        );
    }
}
