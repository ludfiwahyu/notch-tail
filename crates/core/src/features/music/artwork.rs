//! Sampul album: diunduh dari alamatnya, dan warnanya dijadikan warna aksen notch.

use std::time::Duration;

/// Kecerahan minimum warna aksen, supaya terbaca di latar hitam.
const MIN_BRIGHTNESS: f64 = 0.6;

#[derive(Debug)]
pub struct Artwork {
    pub url: String,
    pub data: Vec<u8>,
}

pub fn fetch(url: &str) -> Result<Artwork, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let data = agent.get(url).call()?.body_mut().read_to_vec()?;
    Ok(Artwork {
        url: url.to_string(),
        data,
    })
}

/// Dicampur putih seperlunya. Mengalikan warnanya saja tidak cukup untuk biru atau merah tua.
pub fn readable(color: [f64; 3]) -> [f64; 3] {
    let brightness = brightness(color);
    if brightness >= MIN_BRIGHTNESS {
        return color;
    }
    let white = (MIN_BRIGHTNESS - brightness) / (1.0 - brightness);
    color.map(|value| value + (1.0 - value) * white)
}

fn brightness([red, green, blue]: [f64; 3]) -> f64 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_colors_become_readable_and_keep_their_hue() {
        for color in [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.4, 0.05, 0.05]] {
            let result = readable(color);
            assert!(
                (brightness(result) - MIN_BRIGHTNESS).abs() < 1e-9,
                "{color:?}"
            );
        }
        let [red, green, blue] = readable([0.4, 0.05, 0.05]);
        assert!(red > green && green == blue);
        assert_eq!(readable([0.9, 0.8, 0.7]), [0.9, 0.8, 0.7]);
    }
}
