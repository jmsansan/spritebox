//! Prints what the critique measures: `cargo run --release --example measure FILE...`
use spritebox::{Document, Error, ErrorCode, Limits};

fn main() -> spritebox::Result<()> {
    for file in std::env::args().skip(1) {
        let base = std::path::Path::new(&file).parent().unwrap().to_owned();
        let text = std::fs::read_to_string(&file)?;
        let mut load = |name: &str| {
            std::fs::read_to_string(base.join(name))
                .map_err(|e| Error::new(ErrorCode::Io, format!("{name}: {e}")))
        };
        let doc = Document::parse_with_loader(&text, &Limits::default(), &mut load)?;
        let critique = doc.critique();
        println!("== {file}");
        for (name, m) in &critique.measures {
            println!(
                "{name:22} flat {:3} noise {:3} filled {:3} values {:3} light {:?} against {}",
                m.flat, m.noise, m.filled, m.values, m.light, m.against
            );
        }
        for n in &critique.notes {
            println!("   {} {}: {}", n.code.weight().as_str(), n.code, n.message);
        }
    }
    Ok(())
}
