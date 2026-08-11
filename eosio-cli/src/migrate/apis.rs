use super::ApiUse;

pub fn detect(source: &str) -> Vec<ApiUse> {
    const APIS: &[(&str, &str, &str, bool)] = &[
        ("require_auth", "require_auth", "require_auth_name", true),
        ("has_auth", "has_auth", "has_auth_name", true),
        ("is_account", "is_account", "is_account_name", true),
        (
            "require_recipient",
            "require_recipient",
            "require_recipient",
            true,
        ),
        ("get_self", "get_self", "receiver", true),
        (
            "get_first_receiver",
            "get_first_receiver",
            "current_receiver_name",
            true,
        ),
        (
            "current_time_point",
            "current_time_point",
            "current_time_point",
            true,
        ),
        (
            "current_block_time",
            "current_block_time",
            "current_block_time",
            true,
        ),
        (
            "multi_index",
            "multi_index",
            "PrimaryTable/SecondaryIndex",
            true,
        ),
        ("singleton", "singleton", "Singleton", true),
        ("action(", "action", "ActionWrapper/Action", true),
        ("transaction", "transaction", "Transaction", true),
        ("sha256", "sha256", "sha256", true),
        ("sha3", "sha3", "sha3", true),
        ("keccak", "keccak", "keccak", true),
        ("alt_bn128_", "alt_bn128_*", "alt_bn128_*", true),
        ("mod_exp", "mod_exp", "mod_exp", true),
        ("blake2_f", "blake2_f", "blake2_f", true),
        ("k1_recover", "k1_recover", "k1_recover", true),
        ("bls_", "bls_*", "bls_*", true),
        (
            "get_resource_limits",
            "get_resource_limits",
            "resource_limits",
            true,
        ),
        (
            "set_resource_limits",
            "set_resource_limits",
            "set_resource_limits",
            true,
        ),
        ("set_privileged", "set_privileged", "set_privileged", true),
        (
            "preactivate_feature",
            "preactivate_feature",
            "preactivate_feature",
            true,
        ),
        (
            "set_blockchain_parameters",
            "set_blockchain_parameters",
            "set_blockchain_parameters_packed",
            true,
        ),
        (
            "get_blockchain_parameters",
            "get_blockchain_parameters",
            "blockchain_parameters_packed",
            true,
        ),
        (
            "set_proposed_producers",
            "set_proposed_producers",
            "set_proposed_producers_*_packed",
            true,
        ),
        ("eosio::print", "eosio::print", "print/print_*", true),
        ("db_", "db_*", "raw database intrinsics", false),
    ];
    APIS.iter()
        .filter(|(needle, _, _, _)| source.contains(needle))
        .map(|(_, cpp, rust, supported)| ApiUse {
            cpp,
            rust,
            supported: *supported,
        })
        .collect()
}
