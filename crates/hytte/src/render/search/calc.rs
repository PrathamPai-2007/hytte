pub(super) fn detect(input: &str) -> Option<Result<String, &'static str>> {
    if let Some(expression) = input.strip_prefix('=').or_else(|| {
        let (command, expression) = input.split_once(' ')?;
        command.eq_ignore_ascii_case("calc").then_some(expression)
    }) {
        return Some(evaluate(expression));
    }
    // A date, version number, or plain number should remain a search term.
    if input.len() == 10
        && input.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
    {
        return None;
    }
    let expression = input.trim_start_matches(['-', '−']).trim_start();
    if !expression.contains(['+', '-', '*', '/', '−', '×', '÷']) {
        return None;
    }
    match evaluate(input) {
        result @ (Ok(_) | Err("Cannot divide by zero" | "Result is out of range")) => Some(result),
        Err(_) => None,
    }
}

fn normalize(input: &str) -> String {
    input
        .chars()
        .map(|ch| match ch {
            '−' => '-',
            '×' => '*',
            '÷' => '/',
            ch => ch,
        })
        .collect()
}

pub(super) fn evaluate(input: &str) -> Result<String, &'static str> {
    evaluate_ascii(&normalize(input))
}

fn evaluate_ascii(input: &str) -> Result<String, &'static str> {
    if input.len() > 96 || !input.is_ascii() {
        return Err("Invalid expression");
    }
    let mut rest = input;
    let value = expression(&mut rest, 0, 0)?;
    if !rest.trim().is_empty() {
        return Err("Invalid expression");
    }
    Ok(if value == 0.0 {
        "0".into()
    } else {
        value.to_string()
    })
}

fn expression(rest: &mut &str, precedence: u8, depth: u8) -> Result<f64, &'static str> {
    if depth >= 32 {
        return Err("Expression is too deeply nested");
    }
    *rest = rest.trim_start();
    let mut left = if let Some(next) = rest.strip_prefix('(') {
        *rest = next;
        let value = expression(rest, 0, depth + 1)?;
        *rest = rest
            .strip_prefix(')')
            .ok_or("Missing closing parenthesis")?;
        value
    } else if let Some(next) = rest.strip_prefix('-') {
        *rest = next;
        -expression(rest, 3, depth + 1)?
    } else {
        let len = rest
            .bytes()
            .take_while(|c| c.is_ascii_digit() || *c == b'.')
            .count();
        let (number, next) = rest.split_at(len);
        *rest = next;
        number.parse::<f64>().map_err(|_| "Expected a number")?
    };
    loop {
        *rest = rest.trim_start();
        let (op, priority) = match rest.as_bytes().first() {
            Some(op @ (b'+' | b'-')) => (*op, 1),
            Some(op @ (b'*' | b'/')) => (*op, 2),
            _ => break,
        };
        if priority < precedence {
            break;
        }
        *rest = &rest[1..];
        let right = expression(rest, priority + 1, depth + 1)?;
        left = match op {
            b'+' => left + right,
            b'-' => left - right,
            b'*' => left * right,
            _ if right == 0.0 => return Err("Cannot divide by zero"),
            _ => left / right,
        };
    }
    if left.is_finite() {
        Ok(left)
    } else {
        Err("Result is out of range")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_arithmetic_and_rejects_invalid_input() {
        assert_eq!(evaluate("2 + 3 * (4 - .5)"), Ok("12.5".into()));
        assert_eq!(evaluate("8 / 4 / 2"), Ok("1".into()));
        assert_eq!(evaluate("-(2 + 3)"), Ok("-5".into()));
        assert_eq!(evaluate("1/(3-3)"), Err("Cannot divide by zero"));
        assert!(evaluate("2 ** 3").is_err());
        assert!(evaluate("(2+3").is_err());
        assert!(evaluate("2; echo hi").is_err());
    }
}
