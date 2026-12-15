use super::{asset, parse, publish, read, write};
use rove_runtime::terrain_editor::{Editor, SIZE};

const USAGE: &str = "asset terrain <import PGM OUTPUT | image ASSET OUTPUT.pgm | read ASSET | brush ASSET X Y RADIUS DELTA OUTPUT | smooth ASSET OUTPUT>";

fn load(path: &str) -> Result<Editor, String> {
    Editor::from_asset(&asset(path)?).ok_or("invalid terrain".into())
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, input, output] if cmd == "import" => {
            let data = read(input, 2048 * 2048 + 4096)?;
            let editor = Editor::from_pgm(&data).ok_or("invalid PGM image")?;
            publish(output, editor.asset())
        }
        [cmd, input, output] if cmd == "image" => write(output, &load(input)?.to_pgm()),
        [cmd, input] if cmd == "read" => {
            let editor = load(input)?;
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let h = editor.height(x, y).ok_or("invalid point")?;
                    println!("height\t{x}\t{y}\t{h}");
                }
            }
            Ok(())
        }
        [cmd, input, x, y, radius, delta, output] if cmd == "brush" => {
            let mut editor = load(input)?;
            editor
                .brush(parse(x)?, parse(y)?, parse(radius)?, parse(delta)?)
                .ok_or("invalid brush")?;
            publish(output, editor.asset())
        }
        [cmd, input, output] if cmd == "smooth" => {
            let mut editor = load(input)?;
            editor.smooth();
            publish(output, editor.asset())
        }
        _ => Err(USAGE.into()),
    }
}
