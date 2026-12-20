#![forbid(unsafe_code)]

mod address;
mod table;

pub use address::{Address, AddressError};
pub use table::{Mount, from_fields};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_fields_end_at_the_first_nul_or_at_their_end() {
        let read = from_fields(*b"smbfs\0junk", *b"//nas/home", *b"\0/hidden");
        assert_eq!(
            format!("{read:?}"),
            r#"Mount { kind: "smbfs", source: "//nas/home", point: "" }"#
        );
    }
}
