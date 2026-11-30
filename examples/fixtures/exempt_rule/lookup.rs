//@ rules: swallowed-error, result-to-default
struct Registry<T>(T);
struct Cache;

fn system(registry: Registry<u8>, key: u8) {
    let Ok(entry) = registry.lookup(key) else { return };
}

fn by_reference(registry: &Registry<u8>, key: u8) {
    let Ok(entry) = registry.lookup(key) else { return };
}

fn other_type(registry: Cache, key: u8) {
    let Ok(entry) = registry.lookup(key) else { return }; //~ swallowed-error
}

fn untyped(registry: Foo, key: u8) {
    let registry = build();
    let Ok(entry) = registry.lookup(key) else { return }; //~ swallowed-error
}

fn core_rule_is_not_exempted(registry: Registry<u8>, key: u8, path: &Path) {
    let Ok(entry) = registry.lookup(key) else { return }; let bytes = std::fs::read(path).unwrap_or_default(); //~ result-to-default
}
