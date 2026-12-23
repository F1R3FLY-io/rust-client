use crate::error::{Error, Result};
use f1r3fly_crypto::rust::hash::{blake2b256::Blake2b256, keccak256::Keccak256};
use f1r3fly_models::rust::validator;
use hex;
use secp256k1::rand;
use secp256k1::{PublicKey as Secp256k1PublicKey, Secp256k1, SecretKey};
use std::fs;
use std::path::Path;

pub struct CryptoUtils;

impl CryptoUtils {
    /// Decode a hex-encoded private key
    pub fn decode_private_key(private_key_hex: &str) -> Result<SecretKey> {
        let private_key_bytes =
            hex::decode(private_key_hex).map_err(|e| Error::invalid("private key", e))?;
        let key_array: [u8; 32] = private_key_bytes
            .try_into()
            .map_err(|_| Error::invalid("private key", "must be 32 bytes"))?;

        SecretKey::from_byte_array(key_array).map_err(|e| Error::invalid("private key", e))
    }

    /// Generate a new random key pair
    pub fn generate_key_pair() -> (SecretKey, Secp256k1PublicKey) {
        let secp = Secp256k1::new();
        let secret_key = SecretKey::new(&mut rand::rng());
        let public_key = secret_key.public_key(&secp);
        (secret_key, public_key)
    }

    /// Derive public key from private key
    pub fn derive_public_key(private_key: &SecretKey) -> Secp256k1PublicKey {
        let secp = Secp256k1::new();
        private_key.public_key(&secp)
    }

    /// Serialize public key to hex (compressed or uncompressed)
    pub fn serialize_public_key(public_key: &Secp256k1PublicKey, compressed: bool) -> String {
        if compressed {
            hex::encode(public_key.serialize())
        } else {
            hex::encode(public_key.serialize_uncompressed())
        }
    }

    /// Serialize private key to hex
    pub fn serialize_private_key(private_key: &SecretKey) -> String {
        hex::encode(private_key.secret_bytes())
    }

    /// Derive the Base58 vault address from a hex-encoded uncompressed public key.
    pub fn generate_vault_address(public_key_hex: &str) -> Result<String> {
        let public_key_bytes =
            hex::decode(public_key_hex).map_err(|e| Error::invalid("public key", e))?;

        // Match the node's AddressTools::from_public_key length check and
        // exclude the SEC1 tag before deriving the 20-byte Ethereum address.
        if public_key_bytes.len() != validator::LENGTH {
            return Err(Error::invalid(
                "public key",
                "no vault address derives from it",
            ));
        }
        let digest = Keccak256::hash(public_key_bytes[1..].to_vec());
        let eth_address = &digest[digest.len() - 20..];

        // VaultAddress uses a three-byte coin ID and a one-byte version, all zero.
        let mut address = vec![0; 4];
        address.extend(Keccak256::hash(eth_address.to_vec()));
        let checksum = Blake2b256::hash(address.clone());
        address.extend_from_slice(&checksum[..4]);
        Ok(bs58::encode(address).into_string())
    }

    /// Write key pair to files. An existing private key file is never
    /// overwritten, since it may be the only copy of a funded key. On Unix the
    /// new file is readable by its owner only, as `SigningKey::from_file`
    /// requires.
    pub fn write_key_pair_to_files(
        private_key: &SecretKey,
        public_key: &Secp256k1PublicKey,
        private_key_file: &Path,
        public_key_file: &Path,
        compressed: bool,
    ) -> Result<()> {
        let io_error = |path: &Path| {
            let path = path.to_path_buf();
            move |cause| Error::Io { path, cause }
        };

        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(private_key_file).map_err(|cause| {
            if cause.kind() == std::io::ErrorKind::AlreadyExists {
                Error::invalid(
                    "private key file",
                    format!(
                        "{} already exists; move it or choose another --output-dir",
                        private_key_file.display()
                    ),
                )
            } else {
                io_error(private_key_file)(cause)
            }
        })?;
        std::io::Write::write_all(
            &mut &file,
            Self::serialize_private_key(private_key).as_bytes(),
        )
        .map_err(io_error(private_key_file))?;

        fs::write(
            public_key_file,
            Self::serialize_public_key(public_key, compressed),
        )
        .map_err(io_error(public_key_file))
    }

    /// Create secp256k1 context
    pub fn create_secp256k1_context() -> Secp256k1<secp256k1::All> {
        Secp256k1::new()
    }

    /// Validate hex string
    pub fn is_valid_hex(hex_str: &str) -> bool {
        hex::decode(hex_str).is_ok()
    }

    /// Validate private key format
    pub fn is_valid_private_key(private_key_hex: &str) -> bool {
        if let Ok(bytes) = hex::decode(private_key_hex) {
            let Ok(arr): std::result::Result<[u8; 32], _> = bytes.try_into() else {
                return false;
            };
            SecretKey::from_byte_array(arr).is_ok()
        } else {
            false
        }
    }

    /// Validate public key format
    pub fn is_valid_public_key(public_key_hex: &str) -> bool {
        if let Ok(bytes) = hex::decode(public_key_hex) {
            // This format check accepts both compressed and uncompressed keys.
            bytes.len() == 65 || bytes.len() == 33 // uncompressed or compressed
        } else {
            false
        }
    }
}
