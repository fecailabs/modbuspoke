use std::sync::atomic::{AtomicUsize, Ordering};

mod flows;

mod nettools;

pub(crate) fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

pub(crate) fn temp_file(name: &str) -> std::path::PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("modbuspoke-e2e-{}-{n}-{name}", std::process::id()))
}

pub(crate) fn read_out(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).expect("read output file")
}
