//! Text formatting.

/// Formats a file size with binary units and one decimal, for example `4.1 MB`.
pub fn file_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    // Compare the rounded value, so 1023.96 KB reads 1.0 MB rather than 1024.0 KB.
    while (value * 10.0).round() / 10.0 >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", units[unit])
}

#[cfg(test)]
mod tests {
    use super::file_size;

    #[test]
    fn uses_binary_units_with_one_decimal() {
        for (bytes, text) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KB"),
            (1536, "1.5 KB"),
            (4_299_162, "4.1 MB"),
            (1_048_535, "1.0 MB"),
            (1_073_741_824, "1.0 GB"),
            (1_099_511_627_776, "1.0 TB"),
        ] {
            assert_eq!(file_size(bytes), text);
        }
    }
}
