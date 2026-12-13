use rove_audio::reference_render::render_reference;
use std::{fs::OpenOptions, io::BufWriter, process::ExitCode};

fn main() -> ExitCode {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("Usage: reference_render OUTPUT.wav");
        return ExitCode::FAILURE;
    };
    let render = match render_reference(48000, 128) {
        Ok(render) => render,
        Err(error) => {
            eprintln!("Render failed: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|file| {
            use std::io::Write;
            let mut writer = BufWriter::new(file);
            render.write_wav(&mut writer)?;
            writer.flush()
        });
    if let Err(error) = result {
        eprintln!("WAV export failed: {error}");
        return ExitCode::FAILURE;
    }
    println!("Reference render: {:?}; {:?}", path, render.metrics());
    ExitCode::SUCCESS
}
