use node_cli::utils::CryptoUtils;

// Recorded with the node's VaultAddress::from_public_key at the pinned revision.
const VECTORS: [(&str, &str); 2] = [
    (
        concat!(
            "041b84c5567b126440995d3ed5aaba0565d71e1834604819ff9c17f5e9d5dd078f",
            "70beaf8f588b541507fed6a642c5ab42dfdf8120a7f639de5122d47a69a8e8d1"
        ),
        "1111pjC8LgoBQApxaJeuGBJWhC4rAQDbVbkSMLaXjGdfiUynCXef9",
    ),
    (
        concat!(
            "044d4b6cd1361032ca9bd2aeb9d900aa4d45d9ead80ac9423374c451a7254d0766",
            "2a3eada2d0fe208b6d257ceb0f064284662e857f57b66b54c198bd310ded36d0"
        ),
        "11112FJGZC3y931p4dMn7xfJbxC7JHmq6vQMGRPVej9HEuBTvBLkHd",
    ),
];

#[test]
fn sdk_matches_node_vault_addresses() {
    for (public, expected) in VECTORS {
        assert_eq!(
            CryptoUtils::generate_vault_address(public).unwrap(),
            expected
        );
    }
}

#[test]
fn invalid_hex_and_wrong_key_lengths_are_rejected() {
    for invalid in [
        "zz".repeat(65),
        "02".repeat(33),
        "04".repeat(64),
        "04".repeat(66),
    ] {
        assert!(CryptoUtils::generate_vault_address(&invalid).is_err());
    }
}

#[cfg(feature = "cli")]
#[test]
fn cli_matches_node_vault_addresses() {
    for (public, expected) in VECTORS {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_node_cli"))
            .args(["generate-vault-address", "--public-key", public])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(
            stdout.split_whitespace().any(|word| word == expected),
            "{stdout}"
        );
    }
}
