#![forbid(unsafe_code)]

mod address;

pub use address::{Address, AddressError, from_url};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unusable_urls_name_their_problem() {
        let problem = from_url("nas/home").expect_err("a refused address");
        assert_eq!(problem.to_string(), "not a URL");
    }
}
