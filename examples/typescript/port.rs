#![forbid(unsafe_code)]

pub fn score(value: f64, bump: Option<f64>) -> Result<f64, String> {
    Ok(value + bump.unwrap_or(2.0))
}
