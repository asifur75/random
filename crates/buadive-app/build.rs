use std::path::PathBuf;

fn main() {
    let source = "../../assets/logo.png";
    println!("cargo:rerun-if-changed={source}");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let logo = image::open(source).unwrap().thumbnail(256, 256).into_rgba8();
    std::fs::write(out.join("logo.rgba"), logo.as_raw()).unwrap();
    #[cfg(windows)]
    windows_resources(&logo, &out);
}

#[cfg(windows)]
fn windows_resources(logo: &image::RgbaImage, out: &std::path::Path) {
    let ico = out.join("buadive.ico");
    logo.save(&ico).unwrap();
    // A separate high-contrast tray resource survives Explorer restarts.
    let muted = out.join("mic-muted.ico");
    let icon = image::RgbaImage::from_fn(64, 64, |x, y| {
        let x = x as f32 - 31.5;
        let y = y as f32 - 31.5;
        let radius = x.hypot(y);
        let body = x.hypot(y - y.clamp(-13., -2.)) < 6.;
        let stand = (y >= -2. && y <= 13. && (10.5..=14.).contains(&radius))
            || (x.abs() <= 2. && (12. ..=19.).contains(&y))
            || (x.abs() <= 8. && (17. ..=20.).contains(&y));
        let slash = (x - y).abs();
        if radius > 31.5 {
            image::Rgba([0, 0, 0, 0])
        } else if (slash < 3.5 && x.abs() < 17.) || (slash > 7. && (body || stand)) {
            image::Rgba([255, 255, 255, 255])
        } else {
            image::Rgba([210, 32, 58, 255])
        }
    });
    icon.save(&muted).unwrap();
    winresource::WindowsResource::new()
        .set_icon(ico.to_str().unwrap())
        .set_icon_with_id(muted.to_str().unwrap(), "2")
        .set("ProductName", "BUA Dive")
        .set("FileDescription", "BUA Dive")
        .compile().unwrap();
}
