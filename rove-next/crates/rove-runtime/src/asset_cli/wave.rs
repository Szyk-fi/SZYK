use super::{asset, parse, publish, read};
use rove_runtime::wave_editor::{Channel, Editor};

const USAGE: &str = "asset wave <import WAV CYCLE_FRAMES left|right|mix OUTPUT | read ASSET CYCLE | draw ASSET CYCLE START END FROM TO OUTPUT | normalize ASSET CYCLE OUTPUT | morph ASSET FIRST LAST OUTPUT>";

fn load(path: &str) -> Result<Editor, String> {
    Editor::from_asset(&asset(path)?).ok_or("invalid wavetable".into())
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, input, frames, channel, output] if cmd == "import" => {
            let channel = match channel.as_str() {
                "left" => Channel::Left,
                "right" => Channel::Right,
                "mix" => Channel::Mix,
                _ => return Err(USAGE.into()),
            };
            let data = read(input, rove_audio::sample::MAX_WAV_BYTES)?;
            let editor = Editor::from_wav(&data, parse(frames)?, channel)
                .ok_or("invalid WAV or cycle layout")?;
            publish(output, editor.asset())
        }
        [cmd, input, cycle] if cmd == "read" => {
            let points = load(input)?.cycle(parse(cycle)?).ok_or("invalid cycle")?;
            for (index, point) in points.iter().enumerate() {
                println!("point\t{index}\t{point}");
            }
            Ok(())
        }
        [cmd, input, cycle, start, end, from, to, output] if cmd == "draw" => {
            let mut editor = load(input)?;
            editor
                .draw(
                    parse(cycle)?,
                    parse(start)?,
                    parse(end)?,
                    parse(from)?,
                    parse(to)?,
                )
                .ok_or("invalid stroke")?;
            publish(output, editor.asset())
        }
        [cmd, input, cycle, output] if cmd == "normalize" => {
            let mut editor = load(input)?;
            editor.normalize(parse(cycle)?).ok_or("invalid cycle")?;
            publish(output, editor.asset())
        }
        [cmd, input, first, last, output] if cmd == "morph" => {
            let mut editor = load(input)?;
            editor
                .interpolate(parse(first)?, parse(last)?)
                .ok_or("invalid range")?;
            publish(output, editor.asset())
        }
        _ => Err(USAGE.into()),
    }
}
