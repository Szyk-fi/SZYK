//! Deterministic reference-image palette analysis, independent of AI or GUI.
//! Input pixels are sampled by the caller; no image files or metadata leave the host.
#[derive(Clone, Debug)]
pub struct Palette {
    pub colors: Vec<[u8; 3]>,
    pub accent: [u8; 3],
}

fn luminance(rgb: [u8; 3]) -> f64 {
    let c = rgb.map(|v| {
        let v = f64::from(v) / 255.;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    0.2126*c[0] + 0.7152*c[1] + 0.0722*c[2]
}
fn distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    a.iter().zip(b).map(|(&a,b)| { let d=i32::from(a)-i32::from(b); (d*d) as u32 }).sum()
}
fn saturation(c: [u8;3])->u8 { *c.iter().max().unwrap() - *c.iter().min().unwrap() }
fn readable(c:[u8;3])->bool { (luminance(c)+0.05)/0.05 >= 4.5 && *c.iter().max().unwrap()>=100 }

pub fn analyze(pixels: impl IntoIterator<Item=[u8;4]>) -> Result<Palette,String> {
    // 12-bit RGB histogram, exact mean of sampled RGBs in each bin.
    // Ignore nearly transparent pixels rather than treating transparent black
    // as a design color. Remaining pixels are composited onto AMOLED black.
    let mut bins=vec![[0u64;4];4096];
    for [r,g,b,a] in pixels.into_iter().take(16384) {
        if a<32 {continue;}
        let rgb=[r,g,b].map(|v| ((u32::from(v)*u32::from(a)+127)/255) as u8);
        let id=((rgb[0] as usize>>4)<<8)|((rgb[1] as usize>>4)<<4)|(rgb[2] as usize>>4);
        let bin=&mut bins[id];
        bin[0]+=1;
        for i in 0..3{bin[i+1]+=u64::from(rgb[i]);}
    }
    let mut ranked:Vec<_>=bins.into_iter().enumerate().filter(|(_,b)|b[0]>0).map(|(i,b)| {
        (i,b[0],[(b[1]/b[0]) as u8,(b[2]/b[0]) as u8,(b[3]/b[0]) as u8])
    }).collect();
    ranked.sort_by(|a,b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    if ranked.is_empty(){return Err("Reference contains no visible pixels".into());}
    let mut colors=Vec::new();
    for &(_,_,rgb) in &ranked {
        if colors.iter().all(|&c|distance(c,rgb)>=36*36) {colors.push(rgb);}
        if colors.len()==6{break;}
    }
    // Preserve a visibly saturated source color where possible. If the
    // source contains only dark colors, lift the dominant color toward white
    // until it is legible on black, while retaining the raw palette above.
    let mut accent=colors.iter().copied().filter(|&c|readable(c)).max_by_key(|&c|saturation(c))
        .unwrap_or(colors[0]);
    let original=accent;
    for step in 1..=255u16 {
        if readable(accent){break;}
        accent=original.map(|v| (u16::from(v)+(255-u16::from(v))*step/255) as u8);
    }
    Ok(Palette{colors,accent})
}
pub fn hex(rgb:[u8;3])->String {format!("#{:02X}{:02X}{:02X}",rgb[0],rgb[1],rgb[2])}
impl Palette {
    pub fn report(&self)->String{
        format!("Reference palette: {} | AMOLED accent: {}",self.colors.iter().copied().map(hex).collect::<Vec<_>>().join("  "),hex(self.accent))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn exact_colors_are_ranked_by_population(){
        let p=analyze(std::iter::repeat_n([240,200,30,255],100).chain(std::iter::repeat_n([10,30,80,255],20))).unwrap();
        assert_eq!(p.colors,vec![[240,200,30],[10,30,80]]);
        assert_eq!(p.accent,[240,200,30]);
    }
    #[test]fn transparent_pixels_do_not_dominate(){
        let p=analyze(std::iter::repeat_n([0,0,0,0],1000).chain([[200,120,40,255]])).unwrap();
        assert_eq!(p.colors,vec![[200,120,40]]);
        assert!(analyze([[255,255,255,0]]).is_err());
    }
    #[test]fn dark_reference_retains_original_and_lifts_accent(){
        let p=analyze([[10,20,40,255];12]).unwrap();
        assert_eq!(p.colors,vec![[10,20,40]]);
        assert!(readable(p.accent));
        assert_ne!(p.accent,p.colors[0]);
    }
    #[test]fn output_is_bounded_and_deterministic(){
        let pixels=(0..10000).map(|i|[(i%256)as u8,((i*37)%256)as u8,((i*71)%256)as u8,255]);
        let a=analyze(pixels.clone()).unwrap();let b=analyze(pixels).unwrap();
        assert!(a.colors.len()<=6);assert_eq!(a.colors,b.colors);assert_eq!(a.accent,b.accent);
        assert!(readable(a.accent));
    }
}
