// Scale and offset convert each unit to its category's base unit.
fn unit(name: &str) -> Option<(u8, f64, f64)> {
    Some(match name {
        "mm" => (0, 0.001, 0.0),
        "cm" => (0, 0.01, 0.0),
        "m" => (0, 1.0, 0.0),
        "km" => (0, 1000.0, 0.0),
        "in" => (0, 0.0254, 0.0),
        "ft" => (0, 0.3048, 0.0),
        "mi" => (0, 1609.344, 0.0),
        "g" => (1, 0.001, 0.0),
        "kg" => (1, 1.0, 0.0),
        "lb" => (1, 0.45359237, 0.0),
        "oz" => (1, 0.028349523125, 0.0),
        "c" | "°c" => (2, 1.0, 0.0),
        "f" | "°f" => (2, 5.0 / 9.0, -32.0 * 5.0 / 9.0),
        "k" => (2, 1.0, -273.15),
        "b" => (3, 1.0, 0.0),
        "kb" => (3, 1000.0, 0.0),
        "mb" => (3, 1e6, 0.0),
        "gb" => (3, 1e9, 0.0),
        "tb" => (3, 1e12, 0.0),
        "kib" => (3, 1024.0, 0.0),
        "mib" => (3, 1048576.0, 0.0),
        "gib" => (3, 1073741824.0, 0.0),
        "tib" => (3, 1099511627776.0, 0.0),
        _ => return None,
    })
}

pub(super) fn convert(input: &str) -> Option<Result<String, &'static str>> {
    let mut words = input.split_whitespace();
    let value = words.next()?.parse::<f64>().ok()?;
    let from = words.next()?;
    if !words.next()?.eq_ignore_ascii_case("to") {
        return None;
    }
    let to = words.next()?;
    if words.next().is_some() {
        return None;
    }
    let (source, scale, offset) = unit(&from.to_ascii_lowercase())?;
    let (target, target_scale, target_offset) = unit(&to.to_ascii_lowercase())?;
    if source != target {
        return Some(Err("These units measure different quantities"));
    }
    let answer = (value * scale + offset - target_offset) / target_scale;
    if !answer.is_finite() {
        return Some(Err("Result is out of range"));
    }
    let number = if answer != 0.0 && answer.abs() < 0.000001 {
        format!("{answer:.6e}")
    } else {
        let rounded = format!("{answer:.6}");
        rounded
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    Some(Ok(format!("{number} {to}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_offsets_and_distinguishes_decimal_from_binary() {
        assert_eq!(convert("72 F to C"), Some(Ok("22.222222 C".into())));
        assert_eq!(convert("2 GiB to MB"), Some(Ok("2147.483648 MB".into())));
        assert!(matches!(convert("1 mi to kg"), Some(Err(_))));
        assert!(convert("100 USD to INR").is_none());
    }
}
