//! Model-specific prepared engine storage and dispatch.
use super::Model;
use rove_dsp::plaits::{
    additive::Additive,
    bass_drum::BassDrum,
    chiptune::Chiptune,
    chord::Chord,
    fm::Fm,
    grain::Grain,
    hi_hat::HiHat,
    modal::Modal,
    noise::Noise,
    particle::Particles,
    phase_distortion::PhaseDistortion,
    six_op::banks::{Bank, BankVoice},
    snare_drum::SnareDrum,
    speech::{word::Word, Speech},
    string_engine::StringEngine,
    string_machine::StringMachine,
    swarm::Swarm,
    virtual_analog::{Parameters, VirtualAnalog},
    virtual_analog_vcf::VirtualAnalogVcf,
    wave_terrain::{WaveTerrain, USER_TERRAIN_SIZE},
    waveshaping::Waveshaping,
    wavetable::Wavetable,
    wavetable_user::Bank as WaveBank,
};
use std::sync::Arc;

// Engines are allocated exclusively during prepare, then moved between active
// and parked slots. Note handling and audio callbacks do not allocate or free.
pub(super) enum Engine {
    Analog(Box<VirtualAnalog>),
    FeedbackFm(Box<Fm>),
    PhaseDistortion(Box<PhaseDistortion>),
    Waveshaping(Box<Waveshaping>),
    Additive(Box<Additive>),
    Grain(Box<Grain>),
    Wavetable(Box<Wavetable>, Option<Arc<WaveBank>>),
    Chord(Box<Chord>),
    StringMachine(Box<StringMachine>),
    Chiptune(Box<Chiptune>),
    Particles(Box<Particles>),
    Noise(Box<Noise>),
    Swarm(Box<Swarm>),
    Modal(Box<Modal>),
    PhysicalString(Box<StringEngine>),
    BassDrum(Box<BassDrum>),
    WaveTerrain(Box<WaveTerrain>, Option<Arc<[i8; USER_TERRAIN_SIZE]>>),
    AnalogVcf(Box<VirtualAnalogVcf>),
    HiHat(Box<HiHat>),
    SnareDrum(Box<SnareDrum>),
    Speech(Box<Speech>),
    SixOp(Box<BankVoice>),
}

impl Engine {
    pub(super) fn new(model: Model, rate: u32) -> Option<Self> {
        match model {
            Model::Analog => VirtualAnalog::new(rate).map(Box::new).map(Self::Analog),
            Model::FeedbackFm => Fm::new(rate).map(Box::new).map(Self::FeedbackFm),
            Model::PhaseDistortion => PhaseDistortion::new(rate)
                .map(Box::new)
                .map(Self::PhaseDistortion),
            Model::Waveshaping => Waveshaping::new(rate).map(Box::new).map(Self::Waveshaping),
            Model::Additive => Additive::new(rate).map(Box::new).map(Self::Additive),
            Model::Grain => Grain::new(rate).map(Box::new).map(Self::Grain),
            Model::Wavetable => {
                Wavetable::new(rate).map(|engine| Self::Wavetable(Box::new(engine), None))
            }
            Model::Chord => Chord::new(rate).map(Box::new).map(Self::Chord),
            Model::StringMachine => StringMachine::new(rate)
                .map(Box::new)
                .map(Self::StringMachine),
            Model::Chiptune => Chiptune::new(rate).map(Box::new).map(Self::Chiptune),
            Model::Particles => Particles::new(rate).map(Box::new).map(Self::Particles),
            Model::Noise => Noise::new(rate).map(Box::new).map(Self::Noise),
            Model::Swarm => Swarm::new(rate).map(Box::new).map(Self::Swarm),
            Model::Modal => Modal::new(rate).map(Box::new).map(Self::Modal),
            Model::PhysicalString => StringEngine::new(rate)
                .map(Box::new)
                .map(Self::PhysicalString),
            Model::BassDrum => BassDrum::new(rate).map(Box::new).map(Self::BassDrum),
            Model::WaveTerrain => {
                WaveTerrain::new(rate).map(|engine| Self::WaveTerrain(Box::new(engine), None))
            }
            Model::AnalogVcf => VirtualAnalogVcf::new(rate)
                .map(Box::new)
                .map(Self::AnalogVcf),
            Model::HiHat => HiHat::new(rate).map(Box::new).map(Self::HiHat),
            Model::SnareDrum => SnareDrum::new(rate).map(Box::new).map(Self::SnareDrum),
            Model::Speech => Speech::new(rate).map(Box::new).map(Self::Speech),
            Model::SixOpBass => BankVoice::new(Bank::Bass, rate)
                .map(Box::new)
                .map(Self::SixOp),
            Model::SixOpKeys => BankVoice::new(Bank::Keys, rate)
                .map(Box::new)
                .map(Self::SixOp),
            Model::SixOpTexture => BankVoice::new(Bank::Texture, rate)
                .map(Box::new)
                .map(Self::SixOp),
        }
    }

    pub(super) fn reset(&mut self, rate: u32) -> Option<()> {
        match self {
            Self::Analog(engine) => **engine = VirtualAnalog::new(rate)?,
            Self::FeedbackFm(engine) => **engine = Fm::new(rate)?,
            Self::PhaseDistortion(engine) => **engine = PhaseDistortion::new(rate)?,
            Self::Waveshaping(engine) => **engine = Waveshaping::new(rate)?,
            Self::Additive(engine) => **engine = Additive::new(rate)?,
            Self::Grain(engine) => **engine = Grain::new(rate)?,
            Self::Wavetable(engine, _) => **engine = Wavetable::new(rate)?,
            Self::Chord(engine) => **engine = Chord::new(rate)?,
            Self::StringMachine(engine) => **engine = StringMachine::new(rate)?,
            Self::Chiptune(engine) => **engine = Chiptune::new(rate)?,
            Self::Particles(engine) => **engine = Particles::new(rate)?,
            Self::Noise(engine) => **engine = Noise::new(rate)?,
            Self::Swarm(engine) => **engine = Swarm::new(rate)?,
            Self::Modal(engine) => **engine = Modal::new(rate)?,
            Self::PhysicalString(engine) => **engine = StringEngine::new(rate)?,
            Self::BassDrum(engine) => **engine = BassDrum::new(rate)?,
            Self::WaveTerrain(engine, _) => **engine = WaveTerrain::new(rate)?,
            Self::AnalogVcf(engine) => **engine = VirtualAnalogVcf::new(rate)?,
            Self::HiHat(engine) => **engine = HiHat::new(rate)?,
            Self::SnareDrum(engine) => **engine = SnareDrum::new(rate)?,
            Self::Speech(engine) => engine.reset(rate)?,
            Self::SixOp(engine) => engine.reset(rate)?,
        }
        Some(())
    }

    pub(super) fn import_wavetable(&mut self, bank: &Arc<WaveBank>) -> Option<()> {
        match self {
            Self::Wavetable(_, asset) => {
                *asset = Some(Arc::clone(bank));
                Some(())
            }
            _ => None,
        }
    }

    pub(super) fn import_terrain(&mut self, terrain: &Arc<[i8; USER_TERRAIN_SIZE]>) -> Option<()> {
        match self {
            Self::WaveTerrain(_, asset) => {
                *asset = Some(Arc::clone(terrain));
                Some(())
            }
            _ => None,
        }
    }

    pub(super) fn import_speech_word(&mut self, word: Word) -> Option<()> {
        match self {
            Self::Speech(engine) => engine.set_word(word),
            _ => None,
        }
    }

    pub(super) fn import_fm_bank(&mut self, packet: &[u8]) -> Option<()> {
        match self {
            Self::SixOp(engine) => engine.import_bank(packet).ok(),
            _ => None,
        }
    }

    pub(super) fn word_complete(&self) -> bool {
        matches!(self, Self::Speech(engine) if engine.word_complete())
    }

    pub(super) fn native_release_complete(&self) -> bool {
        matches!(self, Self::SixOp(engine) if engine.release_complete())
    }

    pub(super) fn render(
        &mut self,
        p: Parameters,
        strike: bool,
        gate: bool,
        accent: f32,
        main: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        match self {
            Self::Analog(engine) => engine.render(p, main, aux),
            Self::FeedbackFm(engine) => engine.render(p, main, aux),
            Self::PhaseDistortion(engine) => engine.render(p, main, aux),
            Self::Waveshaping(engine) => engine.render(p, main, aux),
            Self::Additive(engine) => engine.render(p, main, aux),
            Self::Grain(engine) => engine.render(p, main, aux),
            Self::Wavetable(engine, asset) => {
                engine.render_with_bank(p, asset.as_deref(), main, aux)
            }
            Self::Chord(engine) => engine.render(p, main, aux),
            Self::StringMachine(engine) => engine.render(p, main, aux),
            Self::Chiptune(engine) => engine.render(p, main, aux),
            Self::Particles(engine) => engine.render(p, main, aux),
            Self::Noise(engine) => engine.render(p, main, aux),
            Self::Swarm(engine) => engine.render(p, main, aux),
            Self::Modal(engine) => engine.render_triggered(p, false, strike, accent, main, aux),
            Self::PhysicalString(engine) => {
                engine.render_triggered(p, false, strike, accent, main, aux)
            }
            Self::BassDrum(engine) => engine.render_triggered(p, false, strike, accent, main, aux),
            Self::WaveTerrain(engine, asset) => {
                engine.render_with_terrain(p, asset.as_deref(), main, aux)
            }
            Self::AnalogVcf(engine) => engine.render(p, main, aux),
            Self::HiHat(engine) => engine.render_triggered(p, false, strike, accent, main, aux),
            Self::SnareDrum(engine) => engine.render_triggered(p, false, strike, accent, main, aux),
            Self::Speech(engine) => engine.render_triggered(p, strike, main, aux),
            Self::SixOp(engine) => engine.render(p, gate, strike, accent, main, aux),
        }
    }
}

impl Model {
    pub(super) fn engine_bytes(self) -> usize {
        match self {
            Self::Analog => core::mem::size_of::<VirtualAnalog>(),
            Self::FeedbackFm => core::mem::size_of::<Fm>(),
            Self::PhaseDistortion => core::mem::size_of::<PhaseDistortion>(),
            Self::Waveshaping => core::mem::size_of::<Waveshaping>(),
            Self::Additive => core::mem::size_of::<Additive>(),
            Self::Grain => core::mem::size_of::<Grain>(),
            Self::Wavetable => core::mem::size_of::<Wavetable>(),
            Self::Chord => core::mem::size_of::<Chord>(),
            Self::StringMachine => core::mem::size_of::<StringMachine>(),
            Self::Chiptune => core::mem::size_of::<Chiptune>(),
            Self::Particles => core::mem::size_of::<Particles>(),
            Self::Noise => core::mem::size_of::<Noise>(),
            Self::Swarm => core::mem::size_of::<Swarm>(),
            Self::Modal => core::mem::size_of::<Modal>(),
            Self::PhysicalString => core::mem::size_of::<StringEngine>(),
            Self::BassDrum => core::mem::size_of::<BassDrum>(),
            Self::WaveTerrain => core::mem::size_of::<WaveTerrain>(),
            Self::AnalogVcf => core::mem::size_of::<VirtualAnalogVcf>(),
            Self::HiHat => core::mem::size_of::<HiHat>(),
            Self::SnareDrum => core::mem::size_of::<SnareDrum>(),
            Self::Speech => core::mem::size_of::<Speech>(),
            Self::SixOpBass | Self::SixOpKeys | Self::SixOpTexture => {
                core::mem::size_of::<BankVoice>()
            }
        }
    }
}
