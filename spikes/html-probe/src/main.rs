use std::{env, fs, process};

fn main() {
    let mut args = env::args().skip(1);
    match (args.next(), args.next(), args.next()) {
        (Some(input), Some(output), None) => {
            let result = fs::read_to_string(&input)
                .map_err(|e| e.to_string())
                .and_then(|html| htmd::convert(&html).map_err(|e| e.to_string()))
                .and_then(|md| fs::write(&output, md).map_err(|e| e.to_string()));
            if let Err(error) = result { eprintln!("{error}"); process::exit(1); }
            println!("Converted {input} -> {output}");
        }
        _ => { eprintln!("Usage: reservoir-html-probe INPUT.html OUTPUT.md"); process::exit(2); }
    }
}
