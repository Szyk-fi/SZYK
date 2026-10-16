pub trait AudioProcessor: Send { fn is_active(&self)->bool {true} fn process(&mut self, buffer:&mut [f32],channels:usize,sample_rate:f32); }
