//! 本文を読み、文書ツリーを JSON で出す。解釈の結果を目で確かめるための道具。
//!
//! ```sh
//! pulse body.md      # ファイルから
//! pulse < body.md    # 標準入力から
//! ```

use std::io::Read;

use koyori_pulse_core::{parse, to_json, Options};

fn main() -> std::io::Result<()> {
    let source = match std::env::args().nth(1) {
        Some(path) => std::fs::read_to_string(path)?,
        None => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            text
        }
    };
    println!("{}", to_json(&parse(&source, &Options::default()), true));
    Ok(())
}
