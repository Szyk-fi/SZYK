//! Trusted session rhythm controls; no cartridge-provided paths.
use super::{error, number};
use rove_audio::foundry::texture::Settings;
use rove_runtime::app_host::{rhythm, Host};
use rove_transport::rhythm::Gen;
use std::fmt::Write as _;

pub(super) fn command(host: &mut Host, line: &str) -> Result<String, String> {
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    match fields.as_slice() {
        ["rhythm-bind", id] => host
            .rhythm_bind(number(id)?, rhythm::starter_scene())
            .map_err(error)?,
        ["rhythm-load", id, hex] => host
            .rhythm_bind(number(id)?, rhythm::parse_scene(hex).map_err(error)?)
            .map_err(error)?,
        ["rhythm-clear"] => host.rhythm_clear(),
        ["rhythm-start"] => host.rhythm_start().map_err(error)?,
        ["rhythm-stop"] => host.rhythm_stop(),
        ["rhythm-tempo", bpm] => host.rhythm_bpm(number(bpm)?).map_err(error)?,
        ["rhythm-context", morph, density, chaos, tension] => {
            let mut context = host
                .rhythm_status()
                .ok_or("no rhythm binding")?
                .scene
                .pattern
                .context;
            context.morph = number(morph)?;
            context.conductor.density = number(density)?;
            context.conductor.chaos = number(chaos)?;
            context.conductor.tension = number(tension)?;
            host.rhythm_context(context).map_err(error)?;
        }
        ["rhythm-texture", lane, rate, scatter, swell] => host
            .rhythm_texture(
                number(lane)?,
                Settings {
                    rate: number(rate)?,
                    scatter: number(scatter)?,
                    swell: number(swell)?,
                },
            )
            .map_err(error)?,
        ["rhythm-lane", lane, side, mode, steps, hits, rot, chance, accent, ratchet, nudge, human] =>
        {
            let mut pattern = host
                .rhythm_status()
                .ok_or("no rhythm binding")?
                .scene
                .pattern;
            let index: usize = number(lane)?;
            let target = pattern.lanes.get_mut(index).ok_or("invalid lane")?;
            target.mode = number(mode)?;
            let generator = Gen {
                steps: number(steps)?,
                hits: number(hits)?,
                rot: number(rot)?,
                chance: number(chance)?,
                accent: number(accent)?,
                ratchet: number(ratchet)?,
                nudge: number(nudge)?,
                human: number(human)?,
            };
            match *side {
                "a" => target.a = generator,
                "b" => target.b = generator,
                _ => return Err("invalid generator side".into()),
            }
            host.rhythm_pattern(pattern).map_err(error)?;
        }
        ["rhythm-swing", swing] => {
            let mut pattern = host
                .rhythm_status()
                .ok_or("no rhythm binding")?
                .scene
                .pattern;
            pattern.swing = number(swing)?;
            host.rhythm_pattern(pattern).map_err(error)?;
        }
        ["rhythm-scene"] => {
            let status = host.rhythm_status().ok_or("no rhythm binding")?;
            return Ok(format!(
                "rhythm-scene {}",
                rhythm::scene_hex(status.scene).map_err(error)?
            ));
        }
        ["rhythm-status"] => {
            let mut reply = if let Some(status) = host.rhythm_status() {
                let ctx = status.scene.pattern.context;
                format!(
                    "rhythm-status {} {} {} {} {} {} {} {} {} {}",
                    status.id,
                    u8::from(status.running),
                    status.frame,
                    status.beat,
                    status.scene.bpm,
                    ctx.morph,
                    ctx.conductor.density,
                    ctx.conductor.chaos,
                    ctx.conductor.tension,
                    u8::from(status.overflow),
                )
            } else {
                "rhythm-status -".into()
            };
            reply.push_str(" |");
            for id in host.rhythm_targets() {
                let _ = write!(reply, " {id}");
            }
            reply.push_str(" |");
            if let Some((scene, textures)) = host.rhythm_configuration().map_err(error)? {
                let _ = write!(reply, " {scene} {textures}");
            }
            return Ok(reply);
        }
        _ => return Err("invalid rhythm command".into()),
    }
    Ok("ok".into())
}
