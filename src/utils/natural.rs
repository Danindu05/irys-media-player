//! Natural ("human") ordering of file names: `Episode 2` sorts before
//! `Episode 10`, and letter case is ignored.

use std::cmp::Ordering;

pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let mut left_chars = left.chars().peekable();
    let mut right_chars = right.chars().peekable();
    loop {
        match (left_chars.peek().copied(), right_chars.peek().copied()) {
            (None, None) => return left.cmp(right),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let left_number = take_number(&mut left_chars);
                let right_number = take_number(&mut right_chars);
                let ordering = compare_numbers(&left_number, &right_number);
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            (Some(a), Some(b)) => {
                let ordering = a.to_lowercase().cmp(b.to_lowercase());
                if ordering != Ordering::Equal {
                    return ordering;
                }
                left_chars.next();
                right_chars.next();
            }
        }
    }
}

fn take_number(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        digits.push(digit);
    }
    digits
}

/// Compare digit strings by value without overflowing on long runs.
fn compare_numbers(left: &str, right: &str) -> Ordering {
    let left_trimmed = left.trim_start_matches('0');
    let right_trimmed = right.trim_start_matches('0');
    left_trimmed.len().cmp(&right_trimmed.len()).then_with(|| left_trimmed.cmp(right_trimmed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_numbers_by_value() {
        let mut names = vec!["Episode 10.mkv", "Episode 2.mkv", "episode 1.mkv", "Episode 02b.mkv", "Extras"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["episode 1.mkv", "Episode 2.mkv", "Episode 02b.mkv", "Episode 10.mkv", "Extras"]);
    }

    #[test]
    fn handles_long_digit_runs_and_prefixes() {
        assert_eq!(natural_cmp("a99999999999999999999999", "a100000000000000000000000"), Ordering::Less);
        assert_eq!(natural_cmp("abc", "abcd"), Ordering::Less);
        assert_eq!(natural_cmp("File", "file"), "File".cmp("file"));
    }
}
