use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(300);

pub(crate) type Conversion = Result<(String, String), CurrencyError>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CurrencyError {
    InvalidCode(String),
    Connection,
    Timeout,
    Unavailable,
}

#[derive(Default)]
pub(crate) struct CurrencyLookup {
    query: Option<CurrencyQuery>,
    ready_at: Option<Instant>,
    result: Option<Conversion>,
    generation: u64,
    in_flight: bool,
}

impl CurrencyLookup {
    pub(crate) fn update(&mut self, query: Option<CurrencyQuery>, now: Instant) {
        if self.query != query {
            self.ready_at = query.as_ref().map(|_| now + DEBOUNCE);
            self.query = query;
            self.result = None;
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.ready_at.filter(|_| !self.in_flight)
    }

    pub(crate) fn start(&mut self, now: Instant) -> Option<(u64, CurrencyQuery)> {
        self.deadline().filter(|&deadline| deadline <= now)?;
        self.ready_at = None;
        self.in_flight = true;
        Some((self.generation, self.query.clone()?))
    }

    pub(crate) fn finish(&mut self, generation: u64, result: Conversion) {
        self.in_flight = false;
        if generation == self.generation {
            self.result = Some(result);
        }
    }

    pub(super) fn result(&self, query: &CurrencyQuery) -> Option<&Conversion> {
        self.result
            .as_ref()
            .filter(|_| self.query.as_ref() == Some(query))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CurrencyQuery {
    amount: f64,
    base: String,
    quote: String,
}

impl CurrencyQuery {
    pub(super) fn parse(input: &str) -> Option<Result<Self, CurrencyError>> {
        fn code(word: &str) -> Result<String, CurrencyError> {
            (word.len() == 3 && word.bytes().all(|byte| byte.is_ascii_alphabetic()))
                .then(|| word.to_ascii_uppercase())
                .ok_or_else(|| CurrencyError::InvalidCode(word.into()))
        }
        let mut words = input.split_whitespace();
        let amount = words.next()?.parse::<f64>().ok()?;
        let base = words.next()?;
        if !amount.is_finite() || !words.next()?.eq_ignore_ascii_case("to") {
            return None;
        }
        let quote = words.next()?;
        words.next().is_none().then(|| {
            Ok(Self {
                amount,
                base: code(base)?,
                quote: code(quote)?,
            })
        })
    }

    pub(crate) fn fetch(&self) -> Conversion {
        use crate::net::HttpError;
        let url = format!(
            "https://api.frankfurter.dev/v2/rate/{}/{}",
            self.base, self.quote
        );
        let (status, body) = crate::net::fetch_http(&url, 5, 4096).map_err(|err| match err {
            HttpError::Connection => CurrencyError::Connection,
            HttpError::Timeout => CurrencyError::Timeout,
            HttpError::Other => CurrencyError::Unavailable,
        })?;
        self.response(status, &body)
    }

    fn response(&self, status: u16, body: &[u8]) -> Conversion {
        if status == 200 {
            return self.convert(body).ok_or(CurrencyError::Unavailable);
        }
        #[derive(serde::Deserialize)]
        struct ErrorBody {
            message: String,
        }
        if status == 422 {
            if let Ok(error) = serde_json::from_slice::<ErrorBody>(body) {
                if let Some(code) = error.message.strip_prefix("invalid currency: ") {
                    if code == self.base || code == self.quote {
                        return Err(CurrencyError::InvalidCode(code.to_owned()));
                    }
                }
            }
        }
        Err(CurrencyError::Unavailable)
    }

    fn convert(&self, bytes: &[u8]) -> Option<(String, String)> {
        #[derive(serde::Deserialize)]
        struct Rate {
            date: String,
            base: String,
            quote: String,
            rate: f64,
        }
        let rate: Rate = serde_json::from_slice(bytes).ok()?;
        let answer = self.amount * rate.rate;
        if rate.base != self.base
            || rate.quote != self.quote
            || rate.rate <= 0.0
            || !answer.is_finite()
        {
            return None;
        }
        Some((
            format!("{answer:.2} {}", self.quote),
            format!("Frankfurter · {}", rate.date),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_explicit_pairs_and_validates_the_response() {
        let query = CurrencyQuery::parse("100 usd to inr").unwrap().unwrap();
        assert_eq!(
            query.convert(br#"{"date":"2026-01-02","base":"USD","quote":"INR","rate":86.5}"#),
            Some(("8650.00 INR".into(), "Frankfurter · 2026-01-02".into()))
        );
        assert!(query
            .convert(br#"{"date":"2026-01-02","base":"USD","quote":"EUR","rate":1}"#)
            .is_none());
        assert!(query.convert(b"offline").is_none());
        assert!(matches!(
            CurrencyQuery::parse("100 USD to ../"),
            Some(Err(CurrencyError::InvalidCode(_)))
        ));
        let invalid = CurrencyQuery::parse("1 ZZZ to INR").unwrap().unwrap();
        assert_eq!(
            invalid.response(422, br#"{"status":422,"message":"invalid currency: ZZZ"}"#),
            Err(CurrencyError::InvalidCode("ZZZ".into()))
        );
        assert_eq!(query.response(404, b"{}"), Err(CurrencyError::Unavailable));
    }
}
